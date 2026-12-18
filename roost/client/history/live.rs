//! A view owns just the receiving end of a bounded scan. Dropping it
//! disconnects the worker, including a blocked external history source.
use super::*;
use crate::endpoint::Endpoint;
use std::{
    os::fd::OwnedFd,
    sync::mpsc::{self, Receiver, SyncSender},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Speaker {
    #[default]
    All,
    User,
    Assistant,
    Tools,
}
impl Speaker {
    pub(super) fn accepts(self, kind: &str) -> bool {
        match self {
            Self::All => true,
            Self::User => matches!(kind, "you" | "user"),
            Self::Assistant => matches!(kind, "agent" | "assistant"),
            Self::Tools => matches!(
                kind,
                "tool" | "command" | "files" | "web" | "tool_use" | "tool_result"
            ),
        }
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "one validated excerpt and its bounded identifiers"
)]
pub struct Found {
    pub turn: String,
    pub item: String,
    pub kind: String,
    pub text: String,
}

pub struct LiveSearch {
    _lifetime: SyncSender<()>,
    pub results: Receiver<io::Result<Option<Found>>>,
}

pub(super) struct Collector {
    pub speaker: Speaker,
    tx: SyncSender<io::Result<Option<Found>>>,
}

impl Collector {
    pub fn publish(&self, hit: Found) -> io::Result<()> {
        self.tx
            .send(Ok(Some(hit)))
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}

struct Reader<'a> {
    stream: UnixStream,
    lifetime: &'a Receiver<()>,
    end: Instant,
}

impl Read for Reader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if self
                .lifetime
                .try_recv()
                .is_err_and(|e| e == mpsc::TryRecvError::Disconnected)
            {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            if Instant::now() >= self.end {
                return Err(io::ErrorKind::TimedOut.into());
            }
            match self.stream.read(buf) {
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) =>
                {
                    continue;
                }
                result => return result,
            }
        }
    }
}

impl LiveSearch {
    #[expect(
        clippy::disallowed_types,
        reason = "one query up to 4096 bytes and one thread identifier for this scan"
    )]
    pub fn start(
        endpoint: Endpoint,
        slot: usize,
        thread: String,
        query: String,
        speaker: Speaker,
    ) -> io::Result<Self> {
        if query.is_empty() || query.len() > 4096 {
            return Err(io::Error::other("Expected 1 to 4096 search bytes"));
        }
        let (tx, results) = mpsc::sync_channel(49); // 48 excerpts and terminal status
        let (_lifetime, lifetime) = mpsc::sync_channel(0);
        std::thread::Builder::new().spawn(move || {
            let target = Collector { speaker, tx };
            let result = target.scan(&endpoint, slot, &thread, &query, &lifetime);
            let _ = target.tx.send(result.map(|_| None));
        })?;
        Ok(Self { _lifetime, results })
    }
}

impl Collector {
    #[expect(
        clippy::disallowed_macros,
        reason = "slot arguments for one read-only history command"
    )]
    fn scan(
        &self,
        endpoint: &Endpoint,
        slot: usize,
        thread: &str,
        query: &str,
        lifetime: &Receiver<()>,
    ) -> io::Result<()> {
        let conn = endpoint.connect()?;
        if matches!(lifetime.try_recv(), Err(mpsc::TryRecvError::Disconnected)) {
            return Ok(());
        }
        let read = |stream: UnixStream, source: Source<'_>| {
            stream.set_read_timeout(Some(Duration::from_millis(64)))?;
            let input = Reader {
                stream,
                lifetime,
                end: Instant::now() + Duration::from_secs(300),
            };
            search::scan(
                BufReader::new(input),
                "hits",
                query,
                source,
                &mut io::sink(),
                Some(self),
            )
        };
        if let Some(exe) = std::env::var_os("ROOST_HISTORY") {
            drop(conn);
            let (reader, writer) = UnixStream::pair()?;
            let mut child = helper(exe, slot, thread, "hits", query)
                .current_dir(&endpoint.cwd)
                .stdout(OwnedFd::from(writer))
                .stderr(Stdio::null())
                .spawn()?;
            let result = read(reader, Source::Plugin(thread));
            if !matches!(result, Ok(false)) {
                let _ = child.kill();
            }
            // EOF can precede exit. Never wait indefinitely for a helper
            // that closed stdout and kept running.
            let deadline = Instant::now() + Duration::from_secs(1);
            while child.try_wait()?.is_none() {
                if lifetime.recv_timeout(Duration::from_millis(10))
                    != Err(mpsc::RecvTimeoutError::Timeout)
                    || Instant::now() >= deadline
                {
                    let _ = child.kill();
                    break;
                }
            }
            let status = child.wait()?;
            if !result? && !status.success() {
                return Err(io::Error::other("History helper failed"));
            }
        } else {
            wire::write(&conn, &format!("export\t{slot}\t"))?;
            read(conn, Source::Host)?;
        }
        Ok(())
    }
}
