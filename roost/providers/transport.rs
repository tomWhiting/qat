//! One bounded stdio connection shared by all conversations in a host.
//! At most one line is buffered, and never past [`MAX_LINE`]: a longer line
//! is held up to the limit, refused, and the rest of it is not read.
use crate::{bridge, codex, model::Provider};
use std::{
    io::{self, BufRead, BufReader, Write},
    process::{Child, ChildStdout, Command, Stdio},
    sync::mpsc::sync_channel,
    time::Duration,
};
/// The longest line a provider may send, its line feed included.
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
                codex::handshake(&mut input, &mut reader)?;
                Box::new(codex::new(tx).in_project(cwd, context))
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
    reason = "reuse one line of at most 16 MiB, releasing large buffers"
)]
pub fn read(
    mut output: impl BufRead,
    mut dispatch: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        // Stop at the limit. A longer line is held up to the limit, then
        // refused, and the rest of it is never read.
        let n = io::Read::take(&mut output, MAX_LINE as u64)
            .read_until(b'\n', &mut buf)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        // Size and ending first. The limit can fall inside a character,
        // which is a line too long and not a malformed one.
        if !buf.ends_with(b"\n") {
            return Err(if n < MAX_LINE {
                "Incomplete provider event"
            } else {
                "Provider line exceeds 16 MiB"
            }
            .into());
        }
        let line = str::from_utf8(&buf).map_err(|_| "stream did not contain valid UTF-8")?;
        dispatch(line)?;
        if buf.capacity() > 512 * 1024 {
            buf = Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Counts what a reader was asked for, to show a refused line was not
    /// read to its end.
    struct Counted<R>(R, std::rc::Rc<std::cell::Cell<u64>>);
    impl<R: Read> Read for Counted<R> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.0.read(buf)?;
            self.1.set(self.1.get() + n as u64);
            Ok(n)
        }
    }

    fn lines(input: impl Read) -> (Result<(), String>, Vec<usize>, usize) {
        let mut seen = Vec::new();
        let mut largest = 0;
        let result = read(BufReader::new(input), |line| {
            seen.push(line.len());
            largest = largest.max(line.len());
            Ok(())
        });
        (result, seen, largest)
    }

    /// A line of exactly the limit, its line feed included, is an event
    /// like any other. Short lines before and after it are untouched.
    #[test]
    fn a_line_at_the_limit_is_dispatched_whole() {
        let full = io::repeat(b'x').take(MAX_LINE as u64 - 1);
        let input = (&b"{}\n"[..]).chain(full).chain(&b"\n{}\n"[..]);
        let (result, seen, _) = lines(input);
        assert_eq!(result, Ok(()));
        assert_eq!(seen, [3, MAX_LINE, 3]);
    }

    /// One byte more is refused. The line is held up to the limit and the
    /// rest of it is never read, so a line of any length costs the limit.
    #[test]
    fn a_line_over_the_limit_is_refused_without_reading_the_rest() {
        let pulled = std::rc::Rc::new(std::cell::Cell::new(0));
        // 64 MiB with no line feed, then an event that must not be reached.
        let long = io::repeat(b'x').take(4 * MAX_LINE as u64);
        let input = (&b"{}\n"[..]).chain(long).chain(&b"\n{}\n"[..]);
        let (result, seen, largest) = lines(Counted(input, pulled.clone()));
        assert_eq!(result, Err("Provider line exceeds 16 MiB".into()));
        assert_eq!(seen, [3], "the long line or what follows it was dispatched");
        assert!(largest <= MAX_LINE);
        // The reader's own buffer may hold a little past the limit.
        assert!(
            pulled.get() <= MAX_LINE as u64 + 64 * 1024,
            "{}",
            pulled.get()
        );
        // A character that straddles the limit is the size refusal too, not
        // a complaint about its first byte.
        let ascii = io::repeat(b'x').take(MAX_LINE as u64 - 1);
        let (result, seen, _) = lines(ascii.chain("\u{e9}\n{}\n".as_bytes()));
        assert_eq!(result, Err("Provider line exceeds 16 MiB".into()));
        assert!(seen.is_empty());
        // Bytes that are not UTF-8 in a line within the limit are still refused as such.
        let (result, seen, _) = lines(&b"{}\n\xff\n"[..]);
        assert_eq!(result, Err("stream did not contain valid UTF-8".into()));
        assert_eq!(seen, [3]);
        // A line that ends early is still an incomplete event.
        let (result, seen, _) = lines(&b"{}\n{\"event\""[..]);
        assert_eq!(result, Err("Incomplete provider event".into()));
        assert_eq!(seen, [3]);
    }
}
