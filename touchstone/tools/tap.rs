//! Explicit capture *inside* a Bash pipeline. Only bytes go to stdout.
use super::{History, Result, bad, records};
use std::fs::{self, File};
use std::io::{self, BufRead, IsTerminal, Write};

// A reader such as `head` may leave an endless producer behind. Even an
// explicit drain must not turn that into an unbounded background recording.
const DRAIN: u64 = 64 << 20;

fn forward(
    mut input: impl BufRead,
    mut out: impl Write,
    mut file: impl Write,
    drain: u64,
) -> Result<bool> {
    loop {
        let chunk = match input.fill_buf() {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            other => other?,
        };
        if chunk.is_empty() {
            return Ok(true);
        }
        let n = chunk.len();
        file.write_all(chunk)?;
        let sent = out.write_all(chunk);
        input.consume(n);
        if let Err(error) = sent {
            if error.kind() != io::ErrorKind::BrokenPipe {
                return Err(error);
            }
            if drain == 0 {
                return Ok(false);
            }
            let count = touchstone_history::copy(&mut input, drain, &mut file)?;
            return Ok(count < drain || input.fill_buf()?.is_empty());
        }
    }
}

pub fn capture(h: &History, mut args: impl Iterator<Item = String>) -> Result<String> {
    let drain = match (args.next().as_deref(), args.next()) {
        (None, None) => 0,
        (Some("--drain"), None) => DRAIN,
        _ => return Err(bad("usage: longhand tap [--drain]")),
    };
    if io::stdin().is_terminal() {
        return Err(bad("pipe a stream into longhand tap [--drain]"));
    }
    #[cfg(unix)]
    let out = {
        use std::os::fd::AsFd;
        File::from(io::stdout().as_fd().try_clone_to_owned()?)
    };
    #[cfg(not(unix))]
    let out = io::stdout().lock();
    let id = records::save(h, "Action: Capture pipeline stream\nTool: tap")?;
    let spool = h.spool(&id)?;
    let kept: Result<_> = (|| {
        File::create(spool.join("stderr"))?;
        let path = spool.join("stdout");
        let eof = forward(io::stdin().lock(), out, File::create(&path)?, drain)?;
        let bytes = fs::metadata(path)?.len();
        let output = h.keep_output(&spool, &id)?;
        let status = if eof { "done" } else { "incomplete" };
        let notice = format!("tap {status}: {bytes} bytes {output}:stdout");
        let meta = format!(
            "Observation: tool-{id}\nResult: {id}\nTap: {output}:stdout\nName: {notice}\nOutput: {{\"status\":\"{status}\",\"filtered\":false,\"output\":\"{output}\",\"bytes\":{bytes},\"stderr_bytes\":0}}"
        );
        records::save_output(h, &meta, &output)?;
        Ok((eof, notice))
    })();
    if kept.is_err() {
        let _ = fs::remove_dir_all(spool);
    }
    let (eof, notice) = kept?;
    if !eof {
        return Err(io::Error::new(io::ErrorKind::BrokenPipe, notice));
    }
    eprintln!("{notice}");
    Ok(String::new())
}

#[test]
fn drain_distinguishes_exact_eof_from_an_over_limit_prefix() {
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> Result<()> {
            Ok(())
        }
    }
    for input in ["abcde", "abcdef"] {
        let mut kept = Vec::new();
        let bytes = io::BufReader::with_capacity(2, input.as_bytes());
        let done = forward(bytes, Closed, &mut kept, 3).expect("drain");
        assert_eq!(kept, b"abcde");
        assert_eq!(done, input.len() == 5);
    }
}
