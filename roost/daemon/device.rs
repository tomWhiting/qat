//! One admission socket per user, no runtime until a client explicitly asks
//! for one. Project listeners keep the old wire protocol and lifetime.
use crate::{
    host::{Launch, serve_with},
    wire,
};
use std::{
    env,
    fs::{self, File},
    io,
    os::unix::{
        fs::{FileTypeExt, OpenOptionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::sync_channel,
    thread,
    time::Duration,
};

const ADDRESS: &str = "daemon.sock";
enum Event {
    Client(UnixStream),
    Done,
}

#[expect(
    clippy::disallowed_types,
    reason = "one validated project path per runtime"
)]
type Project = fn(&Path) -> io::Result<PathBuf>;

#[expect(
    clippy::disallowed_types,
    reason = "one bounded launch frame, dropped before serving"
)]
fn prepare(s: &mut UnixStream, validate: Project) -> io::Result<(PathBuf, PathBuf, Launch)> {
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    s.set_write_timeout(Some(Duration::from_secs(2)))?;
    wire::write(s, "roost-device/1")?;
    let frame = wire::read(s)?;
    let mut fields = frame.split_terminator('\0');
    let invalid = || io::Error::other("invalid runtime request");
    let provider = fields.next().ok_or_else(invalid)?;
    let identity = fields
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(invalid)?;
    let address = Path::new(fields.next().ok_or_else(invalid)?);
    let path = validate(address)?;
    let cwd = address
        .parent()
        .and_then(Path::parent)
        .ok_or_else(invalid)?;
    let external = match provider {
        "codex" => false,
        "claude" | "touchstone" => true,
        _ => return Err(invalid()),
    };
    let mut cmd = if provider == "touchstone" {
        let path = fields
            .clone()
            .find_map(|s| s.strip_prefix("ROOST_TOUCHSTONE="))
            .filter(|p| Path::new(p).is_absolute())
            .ok_or_else(invalid)?;
        let mut c = Command::new(path);
        c.env_clear().env("ROOST_PROVIDER", path).arg("--stdio");
        c
    } else if external {
        let adapter = env::current_exe()?
            .canonicalize()?
            .with_file_name("roost-claude");
        if !adapter.is_file() {
            return Err(io::Error::other(
                "build roost-plugins alongside roost for Claude",
            ));
        }
        let mut c = Command::new(&adapter);
        c.env_clear().env("ROOST_PROVIDER", adapter);
        c
    } else {
        let exe = fields
            .clone()
            .find_map(|s| s.strip_prefix("ROOST_CODEX="))
            .unwrap_or(crate::model::DEFAULT_CODEX);
        let mut c = Command::new(exe);
        c.env_clear().arg("app-server");
        c
    };
    cmd.current_dir(cwd);
    for field in fields {
        let (key, value) = field.split_once('=').ok_or_else(invalid)?;
        if key.is_empty() || key == "ROOST_PROVIDER" {
            return Err(invalid());
        }
        cmd.env(key, value);
    }
    Ok((
        address.to_path_buf(),
        path,
        Launch {
            cmd,
            external,
            identity,
        },
    ))
}

#[expect(clippy::disallowed_methods, reason = "one startup diagnostic")]
fn run<R>(mut stream: UnixStream, validate: Project, register: fn(&Path, &str) -> R) {
    let (address, path, spec) = match prepare(&mut stream, validate) {
        Ok(spec) => spec,
        Err(e) => {
            let _ = wire::write(&stream, &e.to_string());
            return;
        }
    };
    let mut reply = Some(stream);
    let result = serve_with(&path, 0, Some(spec), |provider| {
        let record = register(&address, provider);
        if let Some(stream) = reply.take() {
            let _ = wire::write(&stream, "ready");
        }
        record
    });
    if let Err(e) = result
        && let Some(stream) = reply
    {
        let _ = wire::write(&stream, &e.to_string());
    }
}

fn lock_file(name: &str) -> io::Result<File> {
    let mut options = File::options();
    // O_NOFOLLOW | O_NONBLOCK. Never wait on a substituted FIFO.
    #[cfg(target_os = "macos")]
    options.custom_flags(0x100 | 0x4);
    #[cfg(target_os = "linux")]
    options.custom_flags(0o400000 | 0o4000);
    let file = options
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(name)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("invalid daemon lock"));
    }
    Ok(file)
}

/// Keep the admission loop independent of handshakes, streaming and shutdown.
/// The final runtime releases this daemon unless a new launch is waiting.
pub fn supervise<R>(validate: Project, register: fn(&Path, &str) -> R) -> io::Result<()>
where
    R: 'static,
{
    let lock = lock_file("daemon.lock")?;
    lock.try_lock()?;
    if let Ok(m) = fs::symlink_metadata(ADDRESS) {
        if !m.file_type().is_socket() {
            return Err(io::Error::other("unsafe device socket"));
        }
        fs::remove_file(ADDRESS)?;
    }
    let listener = UnixListener::bind(ADDRESS)?;
    let (tx, rx) = sync_channel(32);
    let incoming = tx.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            if incoming.send(Event::Client(stream)).is_err() {
                break;
            }
        }
    });
    let mut active = 0_usize;
    loop {
        let event = if active == 0 {
            rx.recv_timeout(Duration::from_secs(10)).ok()
        } else {
            rx.recv().ok()
        };
        match event {
            Some(Event::Client(s)) if active < 128 => {
                let done = tx.clone();
                if thread::Builder::new()
                    .spawn(move || {
                        run(s, validate, register);
                        let _ = done.send(Event::Done);
                    })
                    .is_ok()
                {
                    active += 1;
                }
            }
            Some(Event::Client(s)) => {
                let _ = wire::write(&s, "device runtime limit reached");
            }
            Some(Event::Done) => active -= 1,
            None => {}
        }
        if active == 0 {
            let startup = lock_file("daemon.start")?;
            if startup.try_lock().is_ok() {
                fs::remove_file(ADDRESS)?;
                drop(lock);
                return Ok(());
            }
        }
    }
}
