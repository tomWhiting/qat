//! The terminal host. Runs entirely inside qat-terminal's renderer: the
//! owner process has already taken the terminal, and stays single-threaded.
//! Worker threads and child processes start here, after the fork.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use kks_reader::clock::PlaybackClock;
use kks_reader::document::Document;
use kks_reader::native;
use kks_reader::reader::{Command, Effect, Reader, View};
use kks_reader::render;
use kks_reader::rendition::{PromptMode, Rendition};
use kks_reader::speech::SpeechEngine;
use kks_reader::store::{self, DirStore, Saved, SessionStore};
use kks_reader::transform::{Produced, Transformer, produce};
use qat_session::{Action, Bindings, Keys};
use qat_terminal::{Control, Event};
use qat_view::screen::Screen;

/// Worker threads started by this process image. Read before the terminal
/// owner forks, to show it is still zero.
pub static WORKERS: AtomicUsize = AtomicUsize::new(0);

pub const MOUSE_ON: &[u8] = b"\x1b[?1000h\x1b[?1006h";
pub const MOUSE_OFF: &[u8] = b"\x1b[?1006l\x1b[?1000l";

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

/// qat-session decodes the bytes. Its actions are named for the pager, so
/// this table gives them their reader meaning.
const fn bindings() -> Bindings {
    Bindings {
        toggle: b'n',
        forward: b'/',
        backward: b'?',
        next: b']',
        previous: b'[',
        table: b't',
        pretty: b'p',
        wrap: b'w',
        decode: b'r',
        header_row: b'a',
        header_column: b'i',
        filter: b'f',
    }
}

const fn command(action: Action) -> Option<Command> {
    Some(match action {
        Action::Quit => Command::Quit,
        Action::ToggleTable => Command::ToggleView,
        Action::TogglePretty => Command::TogglePause,
        Action::Filter => Command::Follow,
        Action::Up => Command::LineUp,
        Action::Down => Command::LineDown,
        Action::PageUp => Command::PageUp,
        Action::PageDown => Command::PageDown,
        Action::Start => Command::Top,
        Action::End => Command::Bottom,
        Action::Left => Command::PreviousSentence,
        Action::Right => Command::NextSentence,
        Action::PreviousMatch => Command::ScrubBack,
        Action::NextMatch => Command::ScrubForward,
        Action::ToggleDecode => Command::ReplaySentence,
        Action::ToggleHeaderRow => Command::Restart,
        Action::ToggleHeaderColumn => Command::ToggleWord,
        Action::ToggleNumbers => Command::NextRendition,
        Action::ToggleWrap => Command::Save,
        Action::SearchBackward => Command::Help,
        _ => return None,
    })
}

/// SGR mouse reports: `ESC [ < button ; column ; row M`. qat-session
/// discards these bytes as an unknown sequence, so this reads them too.
#[derive(Default)]
struct Mouse {
    stage: u8,
    fields: [usize; 3],
    field: usize,
}

impl Mouse {
    fn feed(&mut self, byte: u8) -> Option<Command> {
        match (self.stage, byte) {
            (_, 0x1b) => self.stage = 1,
            (1, b'[') => self.stage = 2,
            (2, b'<') => {
                self.stage = 3;
                self.fields = [0; 3];
                self.field = 0;
            }
            (3, b'0'..=b'9') => {
                self.fields[self.field] = self.fields[self.field]
                    .saturating_mul(10)
                    .saturating_add(usize::from(byte - b'0'));
            }
            (3, b';') if self.field < 2 => self.field += 1,
            (3, b'M') => {
                self.stage = 0;
                // Bit 6 marks the wheel. Bits 2 to 4 are held modifiers.
                return match self.fields[0] & !0b1_1100 {
                    0 => Some(Command::Click {
                        row: self.fields[2],
                        col: self.fields[1],
                    }),
                    64 => Some(Command::WheelUp),
                    65 => Some(Command::WheelDown),
                    _ => None,
                };
            }
            _ => self.stage = 0,
        }
        None
    }
}

fn trace(file: &mut Option<File>, line: &str) {
    if let Some(f) = file {
        drop(writeln!(f, "{line}"));
    }
}

/// # Errors
/// Terminal, pipe or trace failures. The owner restores the terminal.
pub fn interact(control: &mut Control, plan: Plan, report: &mut impl Write) -> io::Result<bool> {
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
    {
        let mut out = io::stdout().lock();
        out.write_all(MOUSE_ON)?;
        out.flush()?;
    }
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
    {
        let mut out = io::stdout().lock();
        out.write_all(MOUSE_OFF)?;
        out.flush()?;
    }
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
    control: &mut Control,
    reader: &mut Reader,
    events: &mut Events,
    log: &mut Option<File>,
) -> io::Result<()> {
    let mut screen = Screen::default();
    let mut keys = Keys::new(bindings());
    let mut mouse = Mouse::default();
    let mut frames = 0_u64;
    loop {
        reader.tick();
        {
            let mut out = io::stdout().lock();
            let mut frame = screen.begin(&mut out, reader.rows);
            render::frame(reader, &mut frame)?;
            frame.finish()?;
        }
        frames += 1;
        trace(
            log,
            &format!("frame n={frames} {}", render::describe(reader)),
        );
        // Block while nothing moves. While playing, wake at the next word.
        let timeout = reader
            .next_deadline_ms()
            .map_or(-1, |ms| i32::try_from(ms).unwrap_or(i32::MAX));
        match control.poll(Some(events.wake.as_raw_fd()), timeout)? {
            Event::Key(byte) => {
                let pointed = mouse.feed(byte);
                let pressed = if byte == b' ' {
                    Some(Command::TogglePause)
                } else {
                    pointed.or_else(|| keys.feed(byte).and_then(command))
                };
                if pointed.is_some() {
                    // Keep the decoder in step with the bytes it did not act on.
                    let _ = keys.feed(byte);
                }
                let Some(pressed) = pressed else { continue };
                // Read the player first, so the trace compares like with like.
                reader.tick();
                let before = reader.pos_ms;
                let effect = reader.apply(pressed);
                trace(
                    log,
                    &format!("cmd {pressed:?} before={before} after={}", reader.pos_ms),
                );
                match effect {
                    Effect::Quit => return Ok(()),
                    Effect::Save => {
                        reader.message = save(reader, &mut events.session)
                            .unwrap_or_else(|error| format!("not saved: {error}"));
                        trace(log, &format!("save {}", reader.message));
                    }
                    Effect::None => {}
                }
            }
            Event::Resize(size) => {
                screen.invalidate();
                reader.apply(Command::Resize {
                    rows: size.rows,
                    cols: size.cols,
                });
            }
            Event::Document => {
                let mut buf = [0; 64];
                let _ = events.wake.read(&mut buf)?;
                while let Ok(produced) = events.rx.try_recv() {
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
            Event::Timeout => {}
        }
    }
}
