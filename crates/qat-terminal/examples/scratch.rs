//! A one-line ASCII scratch editor with an independent stdin byte counter.
//! Left/right, Home/End, Backspace, click, paste, Ctrl-D to discard and exit.
//! Paints immediately after idle and limits subsequent paints to one per 4 ms.
//! The application chooses those policies. No document, pager or async runtime.

use std::io::{self, IsTerminal, Read, Write};
use std::time::{Duration, Instant};

use qat_terminal::input::{Button, Decoder, Input, Key, MouseKind};
use qat_terminal::{Control, Event, Profile, Size, Watch};
use qat_view::screen::CachedScreen;

struct Host;

impl Profile for Host {
    const ENTER: &'static [u8] = b"\x1b[?1049h\x1b[?1000h\x1b[?1006h\x1b[?2004h";
    const LEAVE: &'static [u8] = b"\x1b[?2004l\x1b[?1006l\x1b[?1000l\x1b[?25h\x1b[?1049l";
    const END: &'static [u8] = &[3, 28];
    const SUSPEND: Option<u8> = Some(26);
    const MIN: Size = Size { rows: 2, cols: 1 };
    const DEADLINE_MS: u32 = 2000;
}

struct Draft {
    bytes: [u8; 2048],
    len: usize,
    caret: usize,
    left: usize,
}

impl Draft {
    fn edit(&mut self, input: Input) -> bool {
        match input {
            Input::Byte(b @ b' '..=b'~') | Input::Pasted(b @ b' '..=b'~')
                if self.len < self.bytes.len() =>
            {
                self.bytes.copy_within(self.caret..self.len, self.caret + 1);
                self.bytes[self.caret] = b;
                self.caret += 1;
                self.len += 1;
            }
            Input::Byte(8 | 127) if self.caret != 0 => {
                self.bytes.copy_within(self.caret..self.len, self.caret - 1);
                self.caret -= 1;
                self.len -= 1;
            }
            Input::Key(Key::Left, _) => self.caret = self.caret.saturating_sub(1),
            Input::Key(Key::Right, _) => self.caret = (self.caret + 1).min(self.len),
            Input::Key(Key::Home, _) => self.caret = 0,
            Input::Key(Key::End, _) => self.caret = self.len,
            Input::Mouse(m)
                if m.button == Button::Left
                    && m.kind == MouseKind::Press
                    && m.row == 1
                    && m.col > 0 =>
            {
                self.caret = (self.left + usize::from(m.col - 1)).min(self.len);
            }
            _ => return false,
        }
        true
    }

    fn paint(
        &mut self,
        screen: &mut CachedScreen<2304, 2>,
        cols: usize,
        received: u64,
    ) -> io::Result<()> {
        self.left = self
            .left
            .clamp((self.caret + 1).saturating_sub(cols), self.caret);
        let right = (self.left + cols).min(self.len);
        let mut frame = screen.defer(2, 0..0)?;
        frame.row(0, &self.bytes[self.left..right])?;
        let mut info = [0; 80];
        let mut rest = &mut info[..];
        write!(
            rest,
            "{}/{}   stdin {received}   Ctrl-D exit",
            self.caret, self.len
        )?;
        let used = 80 - rest.len();
        frame.row(1, &info[..used.min(cols)])?;
        let mut out = io::stdout().lock();
        frame.present(&mut out)?;
        write!(out, "\x1b[1;{}H\x1b[?25h", self.caret - self.left + 1)?;
        out.flush()
    }
}

fn run(control: &mut Control<Host>) -> io::Result<bool> {
    let mut draft = Draft {
        bytes: [0; 2048],
        len: 0,
        caret: 0,
        left: 0,
    };
    let mut screen = CachedScreen::default();
    let mut decoder = Decoder::new();
    let stdin = io::stdin();
    let mut watch = [
        Watch::CONTROL,
        Watch::read(if stdin.is_terminal() { -1 } else { 0 }),
    ];
    let mut received = 0_u64;
    let mut dirty = true;
    let mut next = Instant::now();
    loop {
        if dirty && Instant::now() >= next {
            draft.paint(&mut screen, control.size().cols, received)?;
            next = Instant::now() + Duration::from_millis(4);
            dirty = false;
        }
        let timeout = if dirty {
            let left = next.saturating_duration_since(Instant::now());
            i32::try_from(left.as_nanos().div_ceil(1_000_000)).unwrap_or(4)
        } else {
            -1
        };
        match control.poll_many(&mut watch, timeout)? {
            Event::Key(b) => {
                for event in decoder.feed(b) {
                    if event == Input::Byte(4) {
                        return Ok(false);
                    }
                    dirty |= draft.edit(event);
                }
            }
            Event::Resize(_) => {
                screen.invalidate();
                dirty = true;
            }
            Event::Document | Event::Timeout => {}
        }
        if watch[1].ready() {
            let n = stdin.lock().read(&mut [0; 8192])?;
            if n == 0 {
                watch[1] = Watch::read(-1);
            } else {
                received = received.saturating_add(n as u64);
                dirty = true;
            }
        }
    }
}

fn main() -> io::Result<()> {
    let terminal = qat_terminal::probe_with::<Host>()?
        .ok_or_else(|| io::Error::other("scratch requires a foreground terminal"))?;
    // SAFETY: single-threaded CLI, default signals, no reaper or stdout borrow.
    unsafe { terminal.run(run) }?.ok_or_else(|| io::Error::other("terminal unavailable"))?;
    Ok(())
}
