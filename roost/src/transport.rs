//! One bounded stdio connection shared by all conversations in a host.
use crate::{bridge, codex, model::Provider};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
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
    let mut cmd = if let Some(path) = &external {
        Command::new(path)
    } else {
        let mut cmd = Command::new(
            std::env::var_os("ROOST_CODEX").unwrap_or_else(|| "codex-channels".into()),
        );
        cmd.arg("app-server");
        cmd
    };
    let mut child = Process(cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?);
    let mut input = child.0.stdin.take().unwrap();
    let mut reader = BufReader::new(child.0.stdout.take().unwrap());
    let (tx, rx) = sync_channel::<String>(128);
    let (ready, reply) = sync_channel(1);
    std::thread::spawn(move || {
        let result = (|| -> io::Result<_> {
            let provider: Box<dyn Provider> = if external.is_some() {
                Box::new(bridge::hello(tx, &mut reader)?)
            } else {
                codex::handshake(&mut input, &mut reader)?;
                Box::new(codex::new(tx))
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
    reason = "reuse one line, capped at 16 MiB, releasing large buffers"
)]
pub fn read(
    mut output: BufReader<ChildStdout>,
    mut dispatch: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut buf = String::new();
    loop {
        buf.clear();
        let n = output
            .by_ref()
            .take(MAX_LINE as u64)
            .read_line(&mut buf)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        if !buf.ends_with('\n') {
            return Err("Oversized or incomplete provider event (16 MiB limit)".into());
        }
        dispatch(&buf)?;
        if buf.capacity() > 512 * 1024 {
            buf = String::new()
        }
    }
}
