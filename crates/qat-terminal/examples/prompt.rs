//! Ask a yes/no question on the controlling terminal with a countdown.
//!
//! ```text
//! prompt [--timeout SECONDS] QUESTION...
//! ```
//!
//! Exits 0 for yes (`y`, `Y`, Enter), 1 for no (`n`, `N`, Escape, Ctrl-C,
//! expiry, Ctrl-\ or a terminating signal) and 2 without a usable terminal
//! or on failure. A definite answer is printed as `yes` or `no` after the
//! terminal is restored.
//!
//! Its choices differ from qat's pager: the prompt stays inline with a
//! visible cursor, bracketed paste is declared so pasted text never answers,
//! Ctrl-C is delivered as a key, Ctrl-Z is an ordinary byte (`SIGTSTP` still
//! suspends), one cell is enough and a countdown runs on poll timeouts.
//! Limit: one character is taken to occupy one cell.

use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use qat_terminal::input::{Decoder, Input, Key};
use qat_terminal::{Control, Event, Profile, Size};

struct Confirm;

impl Profile for Confirm {
    const ENTER: &'static [u8] = b"\x1b[?2004h";
    const LEAVE: &'static [u8] = b"\x1b[?2004l";
    const END: &'static [u8] = &[28];
    const SUSPEND: Option<u8> = None;
    const MIN: Size = Size { rows: 1, cols: 1 };
    const DEADLINE_MS: u32 = 2000;
}

/// How long a lone Escape may wait for the rest of a sequence.
const ESCAPE: Duration = Duration::from_millis(50);
const USAGE: &str = "usage: prompt [--timeout SECONDS] QUESTION...";

/// The question, joined from arguments and truncated to a fixed buffer.
struct Question {
    bytes: [u8; 512],
    len: usize,
}

impl Question {
    fn text(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

fn arguments() -> Option<(Question, u64)> {
    let mut args = std::env::args_os().skip(1).peekable();
    let seconds = if args.next_if(|arg| arg == "--timeout").is_some() {
        args.next()?
            .to_str()?
            .parse()
            .ok()
            .filter(|s| (1..=86_400).contains(s))?
    } else {
        30
    };
    let mut question = Question {
        bytes: [0; 512],
        len: 0,
    };
    for (i, arg) in args.enumerate() {
        let space: &[u8] = if i == 0 { b"" } else { b" " };
        for &byte in space.iter().chain(arg.as_bytes()) {
            if question.len < question.bytes.len() {
                question.bytes[question.len] = byte;
                question.len += 1;
            }
        }
    }
    (question.len > 0).then_some((question, seconds))
}

/// Start of the longest prefix of `text` with at most `cells` characters.
fn fit(text: &[u8], cells: usize) -> usize {
    let mut seen = 0;
    for (i, &byte) in text.iter().enumerate() {
        if byte & 0xc0 != 0x80 {
            if seen == cells {
                return i;
            }
            seen += 1;
        }
    }
    text.len()
}

/// Repaint the line, keeping the countdown and leaving a cell for the cursor.
fn paint(question: &[u8], size: Size, seconds: u64) -> io::Result<()> {
    let mut suffix = [0_u8; 32];
    let mut free = &mut suffix[..];
    write!(free, " [y/n {seconds}s] ")?;
    let written = 32 - free.len();
    let suffix = &suffix[..written];
    let room = size.cols.saturating_sub(1);
    let suffix = &suffix[..fit(suffix, room)];
    let question = &question[..fit(question, room - suffix.len())];
    let mut out = io::stdout().lock();
    out.write_all(b"\r\x1b[2K")?;
    out.write_all(question)?;
    out.write_all(suffix)?;
    out.flush()
}

const fn answer(input: Input) -> Option<bool> {
    match input {
        Input::Byte(b'y' | b'Y' | b'\r' | b'\n') => Some(true),
        Input::Byte(b'n' | b'N' | 3) | Input::Key(Key::Escape, _) => Some(false),
        _ => None,
    }
}

fn ask(control: &mut Control<Confirm>, question: &[u8], seconds: u64) -> io::Result<bool> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut decoder = Decoder::new();
    let mut escape = None;
    let mut size = control.size();
    let mut shown = None;
    loop {
        let now = Instant::now();
        let left = deadline.saturating_duration_since(now);
        if left.is_zero() {
            return Ok(false);
        }
        // Whole seconds remaining, rounded up. Wake when the count changes.
        let count = left.as_secs() + u64::from(left.subsec_nanos() > 0);
        if shown != Some(count) {
            paint(question, size, count)?;
            shown = Some(count);
        }
        let mut wait = left.saturating_sub(Duration::from_secs(count - 1));
        if let Some(since) = escape {
            let held = ESCAPE.saturating_sub(now.duration_since(since));
            if held.is_zero() {
                escape = None;
                if let Some(result) = decoder.expire().find_map(answer) {
                    return Ok(result);
                }
                continue;
            }
            wait = wait.min(held);
        }
        let ms = i32::try_from(wait.as_millis().max(1)).unwrap_or(i32::MAX);
        match control.poll(None, ms)? {
            Event::Key(byte) => {
                if let Some(result) = decoder.feed(byte).find_map(answer) {
                    return Ok(result);
                }
                escape = decoder.pending().then(|| escape.unwrap_or(now));
            }
            Event::Resize(current) => {
                size = current;
                shown = None;
            }
            Event::Document | Event::Timeout => {}
        }
    }
}

fn main() -> ExitCode {
    let Some((question, seconds)) = arguments() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let unavailable = || {
        let mut err = io::stderr().lock();
        drop(err.write_all(question.text()));
        drop(err.write_all(b"\nprompt: no foreground terminal\n"));
        ExitCode::from(2)
    };
    if std::env::var_os("TERM").is_none_or(|v| v.is_empty() || v == "dumb") {
        return unavailable();
    }
    let terminal = match qat_terminal::probe_with::<Confirm>() {
        Ok(Some(terminal)) => terminal,
        Ok(None) => return unavailable(),
        Err(error) => {
            eprintln!("prompt: {error}");
            return ExitCode::from(2);
        }
    };
    // SAFETY: this process has one thread and holds no stdout lock across
    // the call. The renderer terminates with _exit.
    let result = unsafe { terminal.run(|control| ask(control, question.text(), seconds)) };
    match result {
        Ok(Some(true)) => {
            println!("yes");
            ExitCode::SUCCESS
        }
        Ok(Some(false)) => {
            println!("no");
            ExitCode::from(1)
        }
        Ok(None) => unavailable(),
        Err(error) if error.kind() == io::ErrorKind::Interrupted => {
            eprintln!("prompt: interrupted");
            ExitCode::from(1)
        }
        Err(error) => {
            eprintln!("prompt: {error}");
            ExitCode::from(2)
        }
    }
}
