//! One bounded stdio connection shared by all conversations in a host.
use crate::{bridge, codex, model::Provider};
use std::{
    io::{self, BufRead, BufReader, Write},
    process::{Child, ChildStdout, Command, Stdio},
    sync::mpsc::sync_channel,
    time::Duration,
};
pub const MAX_LINE: usize = 16 << 20;
pub struct Process(pub Child);
impl Drop for Process {
    fn drop(&mut self) {
        // Give the app server a chance to flush its thread store on stdin EOF.
        for _ in 0..50 {
            if let Ok(Some(_)) = self.0.try_wait() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "one provider, one bounded writer queue and one reader buffer per host"
)]
pub fn launch() -> io::Result<(Box<dyn Provider>, Process, BufReader<ChildStdout>)> {
    let external = std::env::var_os("ROOST_PROVIDER");
    let cmd = if let Some(path) = &external {
        let mut cmd = Command::new(path);
        if std::env::var_os("ROOST_TOUCHSTONE").as_ref() == Some(path) {
            cmd.arg("--stdio");
        }
        cmd
    } else {
        let mut cmd = Command::new(
            std::env::var_os("ROOST_CODEX").unwrap_or_else(|| crate::model::DEFAULT_CODEX.into()),
        );
        cmd.arg("app-server");
        codex::context::inherit(&mut cmd);
        cmd
    };
    launch_in(cmd, external.is_some())
}

#[expect(
    clippy::disallowed_types,
    reason = "one isolated provider process and bounded queue per project runtime"
)]
pub fn launch_in(
    mut cmd: Command,
    external: bool,
) -> io::Result<(Box<dyn Provider>, Process, BufReader<ChildStdout>)> {
    let (recording, allow_scoped) = if external {
        (None, false)
    } else {
        codex::context::touchstone(&cmd)?
    };
    let context = codex::context::take(&mut cmd, external)?;
    if !external {
        for key in [
            "ROOST_CLAUDE_CONTEXT",
            "ROOST_CLAUDE_SYSTEM_PROMPT",
            "ROOST_CLAUDE_TOOLS",
        ] {
            cmd.env_remove(key);
        }
    }
    let cwd = match cmd.get_current_dir() {
        Some(path) => path.to_path_buf(),
        None => std::env::current_dir()?,
    }
    .into_os_string()
    .into_string()
    .map_err(|_| io::Error::other("non-UTF8 provider directory"))?;
    let mut child = Process(cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?);
    drop(cmd);
    let mut input = child.0.stdin.take().unwrap();
    let mut reader = BufReader::new(child.0.stdout.take().unwrap());
    let (tx, rx) = sync_channel::<String>(128);
    let (ready, reply) = sync_channel(1);
    std::thread::spawn(move || {
        let result = (|| -> io::Result<_> {
            let provider: Box<dyn Provider> = if external {
                Box::new(bridge::hello(tx, &mut reader)?)
            } else {
                let scoped = codex::handshake(&mut input, &mut reader)?;
                let enabled = recording.unwrap_or(scoped);
                Box::new(
                    codex::new(tx)
                        .with_recording(enabled)
                        .with_scoped(scoped && allow_scoped)
                        .in_project(cwd, context),
                )
            };
            Ok((provider, reader))
        })();
        if ready.send(result).is_err() {
            return;
        }
        for line in rx {
            if line.is_empty() || writeln!(input, "{line}").is_err() {
                break;
            }
        }
    });
    let (provider, reader) = reply
        .recv_timeout(Duration::from_secs(6))
        .map_err(|_| io::Error::other("provider failed to initialize within six seconds"))??;
    Ok((provider, child, reader))
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "reuse one line, releasing large buffers"
)]
pub fn read(
    mut output: BufReader<ChildStdout>,
    mut dispatch: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut buf = String::new();
    loop {
        buf.clear();
        let n = output.read_line(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        if !buf.ends_with('\n') {
            return Err("Incomplete provider event".into());
        }
        dispatch(&buf)?;
        if buf.capacity() > 512 * 1024 {
            buf = String::new()
        }
    }
}
