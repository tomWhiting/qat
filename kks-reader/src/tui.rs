//! The terminal host. Runs entirely inside qat-terminal's renderer: the
//! owner process has already taken the terminal, and stays single-threaded.
//! Worker threads and child processes start here, after the fork.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use kks_reader::clock::PlaybackClock;
use kks_reader::document::Document;
use kks_reader::native;
use kks_reader::reader::{Command, Effect, Reader, View};
use kks_reader::render;
use kks_reader::rendition::{PromptMode, Rendition};
use kks_reader::speech::SpeechEngine;
use kks_reader::store::{self, DirStore, Saved, SessionStore};
use kks_reader::transform::{Produced, Transformer, produce};
use qat_terminal::input::{Button, Decoder, Input, Key, Mouse, MouseKind};
use qat_terminal::{Control, Event, Profile, Size, Watch};
use qat_view::screen::Screen;

/// Worker threads started by this process image. Read before the terminal
/// owner forks, to show it is still zero.
pub static WORKERS: AtomicUsize = AtomicUsize::new(0);

/// The reader's terminal: alternate screen, hidden cursor and SGR mouse
/// reports, so the owner turns the mouse off on every exit and suspend, and
/// on again on resume. Ctrl-C and Ctrl-\ end the session, Ctrl-Z suspends
/// it, and the reader needs two rows. Written out here, so a change to
/// another application's profile never changes the reader.
pub struct Host;

impl Profile for Host {
    const ENTER: &'static [u8] = b"\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?1006h";
    const LEAVE: &'static [u8] = b"\x1b[?1006l\x1b[?1000l\x1b[0m\x1b[?25h\x1b[?1049l";
    const END: &'static [u8] = &[3, 28];
    const SUSPEND: Option<u8> = Some(26);
    const MIN: Size = Size { rows: 2, cols: 1 };
    const DEADLINE_MS: u32 = 2000;
}

pub struct Job {
    pub mode: PromptMode,
    pub transformer: Box<dyn Transformer>,
    pub engine: Box<dyn SpeechEngine>,
}

pub struct Plan {
    pub doc: Document,
    pub saved: Option<Saved>,
    pub job: Option<Job>,
    pub clock: Box<dyn PlaybackClock>,
    pub session: Option<PathBuf>,
    pub trace: Option<PathBuf>,
    pub note: String,
    pub owner_pid: u32,
    /// Worker threads counted by the owner just before it forked.
    pub workers_before_fork: usize,
}

/// The reader's own meaning for each decoded input. Arrows and paging
/// keys count only without modifiers. Pasted bytes and unrecognised
/// sequences do nothing. Escape alone means nothing here, so the decoder
/// is never expired: a held Escape resolves with the next byte.
fn command(input: Input) -> Option<Command> {
    Some(match input {
        Input::Byte(byte) => match byte {
            b' ' | b'p' => Command::TogglePause,
            b'q' | b'Q' => Command::Quit,
            b'j' | b'\n' | b'\r' => Command::LineDown,
            b'k' => Command::LineUp,
            // Ctrl-F, Ctrl-B.
            6 => Command::PageDown,
            b'b' | 2 => Command::PageUp,
            b'g' => Command::Top,
            b'G' => Command::Bottom,
            b'h' => Command::PreviousSentence,
            b'l' => Command::NextSentence,
            b'[' => Command::ScrubBack,
            b']' => Command::ScrubForward,
            b'r' => Command::ReplaySentence,
            b'a' => Command::Restart,
            b'i' => Command::ToggleWord,
            b't' => Command::ToggleView,
            b'f' => Command::Follow,
            b'n' => Command::NextRendition,
            b'w' => Command::Save,
            b'?' => Command::Help,
            _ => return None,
        },
        Input::Key(key, mods) if mods.is_empty() => match key {
            Key::Up => Command::LineUp,
            Key::Down => Command::LineDown,
            Key::Left => Command::PreviousSentence,
            Key::Right => Command::NextSentence,
            Key::PageUp => Command::PageUp,
            Key::PageDown => Command::PageDown,
            Key::Home => Command::Top,
            Key::End => Command::Bottom,
            _ => return None,
        },
        // Held modifiers do not change a press.
        Input::Mouse(Mouse {
            kind: MouseKind::Press,
            button,
            col,
            row,
            ..
        }) => match button {
            Button::Left => Command::Click {
                row: usize::from(row),
                col: usize::from(col),
            },
            Button::WheelUp => Command::WheelUp,
            Button::WheelDown => Command::WheelDown,
            _ => return None,
        },
        _ => return None,
    })
}

/// Typed input with the reader's meaning, one byte at a time.
#[derive(Default)]
struct Keys {
    decoder: Decoder,
    /// Digits were typed. A count before `g` runs nothing, as it did under
    /// qat-session. Any other input ends the count.
    counted: bool,
}

impl Keys {
    /// The reader never enables bracketed paste, so a paste start is a
    /// stray sequence. Forget it at once: the keys after it keep working.
    fn feed(&mut self, byte: u8) -> impl Iterator<Item = Command> + '_ {
        let inputs = self.decoder.feed(byte);
        if self.decoder.in_paste() {
            self.decoder.reset();
        }
        inputs.filter_map(move |input| self.command(input))
    }

    fn command(&mut self, input: Input) -> Option<Command> {
        let counted = std::mem::take(&mut self.counted);
        match input {
            Input::Byte(b'0'..=b'9') => {
                self.counted = true;
                None
            }
            Input::Byte(b'g') if counted => None,
            _ => command(input),
        }
    }
}

fn trace(file: &mut Option<File>, line: &str) {
    if let Some(f) = file {
        drop(writeln!(f, "{line}"));
    }
}

/// # Errors
/// Terminal, pipe or trace failures. The owner restores the terminal.
pub fn interact(
    control: &mut Control<Host>,
    plan: Plan,
    report: &mut impl Write,
) -> io::Result<bool> {
    let size = control.size();
    let mut log = match &plan.trace {
        Some(path) => Some(File::create(path)?),
        None => None,
    };
    trace(
        &mut log,
        &format!(
            "host owner_pid={} renderer_pid={} workers_before_fork={} workers_now={}",
            plan.owner_pid,
            std::process::id(),
            plan.workers_before_fork,
            WORKERS.load(Ordering::SeqCst)
        ),
    );
    let fresh = plan.saved.is_none();
    let mut reader = match plan.saved {
        Some(saved) => store::reopen(saved, plan.clock, size.rows, size.cols),
        None => Reader::new(plan.doc.clone(), plan.clock, size.rows, size.cols),
    };
    if fresh && reader.doc.available {
        // The whole original is there to read before any audio exists.
        reader.view = View::Original;
    }
    let (tx, rx) = mpsc::channel();
    let (mut wake, waker) = io::pipe()?;
    // Held so the pipe never reads as closed once the worker is done.
    let _open = waker.try_clone()?;
    let mut producing = None;
    let mut worker = None;
    if let Some(mut job) = plan.job {
        let index = reader.begin(Rendition::new(
            job.mode,
            job.transformer.describe(),
            job.engine.describe(),
        ));
        producing = Some(index);
        let doc = plan.doc;
        WORKERS.fetch_add(1, Ordering::SeqCst);
        worker = Some(std::thread::spawn(move || {
            let mut waker = waker;
            produce(
                &doc,
                job.mode,
                &mut *job.transformer,
                &mut *job.engine,
                &mut |produced: Produced| {
                    if tx.send(produced).is_ok() {
                        drop(waker.write_all(&[1]));
                    }
                },
            );
        }));
        trace(
            &mut log,
            &format!(
                "worker started in pid={} workers_now={}",
                std::process::id(),
                WORKERS.load(Ordering::SeqCst)
            ),
        );
    }
    reader.message = plan.note;
    let mut events = Events {
        wake: &mut wake,
        rx: &rx,
        producing,
        session: plan.session,
    };
    let ran = turn(control, &mut reader, &mut events, &mut log);
    // Silence first, then the programs still making audio, then the thread
    // that was waiting on them. Nothing this reader started is left behind,
    // whether it was playing, paused or still generating.
    let started = std::time::Instant::now();
    reader.close();
    native::cancel_jobs();
    let joined = worker.is_none_or(|thread| thread.join().is_ok());
    trace(
        &mut log,
        &format!(
            "closed player=closed jobs=cancelled worker_joined={} ms={}",
            u8::from(joined),
            started.elapsed().as_millis()
        ),
    );
    ran?;
    if let Some((stage, reason)) = &reader.failure {
        writeln!(report, "{stage} failed: {reason}")?;
    }
    trace(&mut log, "exit");
    Ok(reader.failure.is_some())
}

struct Events<'a> {
    wake: &'a mut io::PipeReader,
    rx: &'a mpsc::Receiver<Produced>,
    producing: Option<usize>,
    session: Option<PathBuf>,
}

/// Allocate once on the first explicit save. A fresh directory prevents
/// two readers launched together from sharing source, audio or timestamps.
fn save(reader: &Reader, session: &mut Option<PathBuf>) -> io::Result<String> {
    use std::os::unix::fs::DirBuilderExt;
    if session.is_none() {
        let absolute = |key| {
            std::env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let root = absolute("XDG_STATE_HOME")
            .or_else(|| absolute("HOME").map(|p| p.join(".local/state")))
            .ok_or_else(|| io::Error::other("choose a directory with --session DIR"))?
            .join("kks-reader");
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700).recursive(true).create(&root)?;
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?;
        let dir = root.join(format!("{}-{}", time.as_nanos(), std::process::id()));
        builder.recursive(false).create(&dir)?;
        *session = Some(dir);
    }
    let dir = session.as_ref().expect("save directory chosen above");
    DirStore { dir: dir.clone() }.save(&store::snapshot(reader))?;
    Ok(format!("saved to {}", dir.display()))
}

/// Paint, wait, act, until the listener quits.
fn turn(
    control: &mut Control<Host>,
    reader: &mut Reader,
    events: &mut Events,
    log: &mut Option<File>,
) -> io::Result<()> {
    let mut reader = render::Display::new(reader, 8 * 1024 * 1024);
    let mut screen = Screen::default();
    let mut keys = Keys::default();
    let mut frames = 0_u64;
    let mut watches = [Watch::CONTROL, Watch::read(events.wake.as_raw_fd())];
    let mut redraw = true;
    let mut deadline: Option<Instant> = None;
    loop {
        // One SGR report can take a dozen bytes. A partial input changes
        // neither the view nor the absolute deadline of the next word.
        if redraw || deadline.is_some_and(|due| due <= Instant::now()) {
            reader.tick();
            deadline = reader
                .next_deadline_ms()
                .map(|ms| Instant::now() + Duration::from_millis(ms.min(i32::MAX as u64)));
            reader.present(&mut screen, &mut io::stdout().lock())?;
            if log.is_some() {
                frames += 1;
                trace(log, &format!("frame n={frames} {}", reader.describe()));
            }
        }
        let timeout = deadline.map_or(-1, |due| {
            let left = due.saturating_duration_since(Instant::now());
            i32::try_from(left.as_nanos().div_ceil(1_000_000)).unwrap_or(i32::MAX)
        });
        redraw = true;
        match control.poll_many(&mut watches, timeout)? {
            Event::Key(byte) => {
                redraw = false;
                for pressed in keys.feed(byte) {
                    redraw = true;
                    // Read the player first, so the trace compares like with like.
                    let before = log.as_ref().map(|_| {
                        reader.tick();
                        reader.pos_ms
                    });
                    let effect = reader.apply(pressed);
                    if let Some(before) = before {
                        trace(
                            log,
                            &format!("cmd {pressed:?} before={before} after={}", reader.pos_ms),
                        );
                    }
                    match effect {
                        Effect::Quit => return Ok(()),
                        Effect::Save => {
                            reader.edit().message = save(&reader, &mut events.session)
                                .unwrap_or_else(|error| format!("not saved: {error}"));
                            trace(log, &format!("save {}", reader.message));
                        }
                        Effect::None => {}
                    }
                }
            }
            Event::Resize(size) => {
                screen.invalidate();
                reader.apply(Command::Resize {
                    rows: size.rows,
                    cols: size.cols,
                });
            }
            Event::Document | Event::Timeout => {}
        }
        if watches[1].ready() {
            redraw = true;
            let mut buf = [0; 64];
            // The producer writes one byte per message. Leave later work
            // and its wakeups together for the next turn.
            let count = events.wake.read(&mut buf)?;
            for produced in events.rx.try_iter().take(count) {
                if let Some(index) = events.producing {
                    reader.ingest(index, produced);
                }
            }
            trace(
                log,
                &format!(
                    "audio generated={} pos={}",
                    reader.generated_ms(),
                    reader.pos_ms
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, Keys};

    #[expect(
        clippy::disallowed_types,
        reason = "test only: a few commands, compared whole"
    )]
    fn typed(bytes: &[u8]) -> Vec<Command> {
        let mut keys = Keys::default();
        bytes
            .iter()
            .flat_map(|&b| keys.feed(b).collect::<Vec<_>>())
            .collect()
    }

    #[test]
    fn a_count_before_g_runs_nothing_and_ends_at_the_next_key() {
        assert_eq!(typed(b"g"), [Command::Top]);
        assert_eq!(typed(b"5g"), []);
        assert_eq!(typed(b"12gg"), [Command::Top]);
        assert_eq!(typed(b"5jg"), [Command::LineDown, Command::Top]);
        assert_eq!(typed(b"5\x1b[Bg"), [Command::LineDown, Command::Top]);
        assert_eq!(typed(b"5G"), [Command::Bottom]);
    }

    #[test]
    fn a_stray_paste_start_leaves_later_keys_working() {
        assert_eq!(typed(b"\x1b[200~jq"), [Command::LineDown, Command::Quit]);
        assert_eq!(typed(b"\x1b[200~\x1b[A"), [Command::LineUp]);
        assert_eq!(typed(b"\x1b[201~k"), [Command::LineUp]);
        assert_eq!(typed(b"\x1b[200~\x1b[201~q"), [Command::Quit]);
    }
}
