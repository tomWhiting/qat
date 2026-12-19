//! Local KKS side pane and the native app's private dictation worker.
mod audio;
mod desktop;
mod keep;
mod messages;
mod pane;
mod realtime;
mod signals;
mod timeline;

use std::io;
use std::path::PathBuf;

use qat_terminal::{Profile, Size};

struct Host;

impl Profile for Host {
    const ENTER: &'static [u8] = b"\x1b[?1049h\x1b[?25l\x1b[?1002h\x1b[?1006h\x1b[?2004h";
    const LEAVE: &'static [u8] = b"\x1b[?2004l\x1b[?1006l\x1b[?1002l\x1b[0m\x1b[?25h\x1b[?1049l";
    // No suspended or hidden recorder.
    const END: &'static [u8] = &[3, 26, 28];
    const SUSPEND: Option<u8> = None;
    const MIN: Size = Size { rows: 4, cols: 18 };
    const DEADLINE_MS: u32 = 2000;
}

struct Options {
    file: Option<PathBuf>,
    messages: bool,
    minutes: u64,
    model: Option<PathBuf>,
    backend: realtime::Backend,
}

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    if std::env::args().nth(1).as_deref() == Some("--voice-capabilities") {
        return realtime::probe(match std::env::args().nth(2).as_deref() {
            Some("remote") => true,
            Some("local") => false,
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        });
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--desktop-worker")) {
        return desktop::run();
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--desktop-recover")) {
        return desktop::recover();
    }
    let mut options = Options {
        file: None,
        messages: false,
        minutes: 15,
        backend: realtime::Backend::configured()?,
        model: std::env::var_os("KKS_EARS_MODEL").map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".models/whisper/ggml-base.en.bin"))),
    };
    let mut list = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--minutes") => {
                options.minutes = args.next().and_then(|s| s.to_str()?.parse().ok())
                    .filter(|n| (1..=60).contains(n))
                    .ok_or_else(|| io::Error::other("--minutes needs 1 to 60"))?;
            }
            Some("--model") => {
                options.backend = realtime::Backend::Offline;
                options.model = Some(args.next()
                    .ok_or_else(|| io::Error::other("--model needs a Voicecore GGML file"))?.into());
            }
            Some("--list") => list = true,
            Some("--messages") => options.messages = true,
            Some(s) if s.starts_with('-') => return Err(io::Error::other("unknown recent option")),
            _ if options.file.is_none() => options.file = Some(arg.into()),
            _ => return Err(io::Error::other("choose one document to link")),
        }
    }
    if list {
        return keep::list(options.file.as_deref());
    }
    let terminal = qat_terminal::probe_with::<Host>()?
        .ok_or_else(|| io::Error::other("recent needs a foreground terminal"))?;
    // SAFETY: parsing options and probing the terminal above are single-threaded.
    // All workers, models and devices are created inside the renderer.
    match unsafe { terminal.run(|control| pane::run(control, options)) }? {
        Some(false) => Ok(()),
        _ => Err(io::Error::other("recent could not run in this terminal")),
    }
}
