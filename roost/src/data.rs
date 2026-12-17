//! History is a stream of independent records. Only an RPC page, a single
//! record and the selected search excerpts need to fit in memory.
use crate::{
    json::{Json, quote},
    wire,
};
use lodestone_json::Value;
use lodestone_search::{Direction, Pattern, Scan};
use std::{
    fmt::Write as _,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    process::{Command, Stdio},
    sync::mpsc::SyncSender,
};

#[expect(clippy::disallowed_types, reason = "hold one decoded provider page")]
pub struct Page {
    pub rows: String,
    pub next: String,
}
#[expect(
    clippy::disallowed_types,
    reason = "one page or error per outstanding request"
)]
pub type PageSender = SyncSender<Result<Page, String>>;

#[expect(
    clippy::disallowed_types,
    reason = "append one item to its provider page"
)]
pub fn row(out: &mut String, thread: &str, turn: &str, id: &str, kind: &str, text: &str) {
    let _ = writeln!(
        out,
        r#"{{"thread":{},"turn":{},"id":{},"kind":{},"text":{}}}"#,
        quote(thread),
        quote(turn),
        quote(id),
        quote(kind),
        quote(text)
    );
}
pub mod catalog;
mod search;

#[derive(Clone, Copy)]
enum Source<'a> {
    Host,
    Plugin(&'a str),
    Stdin,
}
impl Source<'_> {
    fn check(self, thread: &str) -> io::Result<()> {
        if let Self::Plugin(expected) = self
            && !thread.is_empty()
            && thread != expected
        {
            return Err(io::Error::other("history returned a different thread"));
        }
        Ok(())
    }
}
#[expect(
    clippy::disallowed_types,
    reason = "one record up to 16 MiB, reused between input lines"
)]
fn consume(
    mut reader: impl BufRead,
    op: &str,
    query: &str,
    source: Source<'_>,
    out: &mut impl Write,
) -> io::Result<bool> {
    const MAX: u64 = 16 << 20;
    if op != "export" {
        return search::run(reader, op, query, source, out);
    }
    let internal = matches!(source, Source::Host);
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.by_ref().take(MAX + 1).read_line(&mut line)?;
        if n == 0 {
            if internal {
                return Err(io::Error::other("incomplete history stream"));
            }
            break;
        }
        if n > MAX as usize {
            return Err(io::Error::other("history record exceeds 16 MiB"));
        }
        if internal {
            if line == "\0\n" {
                break;
            }
            if let Some(error) = line.strip_prefix('!') {
                return Err(io::Error::other(wire::safe(error.trim())));
            }
        }
        let value =
            Value::parse(line.as_bytes()).map_err(|_| io::Error::other("invalid history JSONL"))?;
        if value.text("event") == "state" {
            continue;
        }
        source.check(&value.text("thread"))?;
        if value.get("text").is_none() {
            return Err(io::Error::other("expected history text"));
        }
        writeln!(out, "{}", line.trim_end())?;
    }
    Ok(false)
}

#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "one slot argument per history stream"
)]
pub fn run(mut conn: Option<UnixStream>, slot: usize, op: &str, query: &str) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    if let Some(s) = conn.as_mut() {
        if let Some(exe) = std::env::var_os("ROOST_HISTORY") {
            let thread = wire::request(s, "thread", slot, "")?;
            let (id, turn) = if op == "get" {
                query.split_once('\0').unwrap_or((query, ""))
            } else {
                ("", "")
            };
            let mut child = Command::new(exe)
                .env("ROOST_THREAD", &thread)
                .env("ROOST_SLOT", slot.to_string())
                .env("ROOST_OPERATION", if op == "hits" { "search" } else { op })
                .env("ROOST_ITEM", id)
                .env("ROOST_TURN", turn)
                .env(
                    "ROOST_QUERY",
                    if matches!(op, "search" | "hits") {
                        query
                    } else {
                        ""
                    },
                )
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .spawn()?;
            let result = consume(
                BufReader::new(child.stdout.take().unwrap()),
                op,
                query,
                Source::Plugin(&thread),
                &mut out,
            );
            if !matches!(result, Ok(false)) {
                let _ = child.kill();
            }
            let status = child.wait()?;
            let full = result?;
            if !full && !status.success() {
                return Err(io::Error::other("history helper failed"));
            }
        } else {
            wire::write(s, &format!("export\t{slot}\t"))?;
            consume(BufReader::new(s), op, query, Source::Host, &mut out)?;
        }
    } else {
        consume(io::stdin().lock(), op, query, Source::Stdin, &mut out)?;
    }
    out.flush()
}

/// Follow the same coalesced revisions that drive a view. A changed message
/// replaces its previous value. Consumers can join at any point in a turn.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one bounded incremental view frame and one short state record"
)]
pub fn events(mut conn: UnixStream, slot: usize, once: bool) -> io::Result<()> {
    let mut rev = String::from("0/2");
    let mut previous = String::new();
    let mut out = io::BufWriter::new(io::stdout().lock());
    loop {
        let snapshot = wire::request(&mut conn, "view", slot, &rev)?;
        let mut parts = snapshot.split('\0');
        let mut header = parts.next().unwrap_or("").split('\t');
        rev = header.next().unwrap_or("0").into();
        let first = header.next().unwrap_or("0");
        let evicted = header.next().unwrap_or("false");
        let request = header.next().unwrap_or("0");
        let offline = header.next().unwrap_or("");
        let timed = header.next() == Some("2");
        let row = parts
            .by_ref()
            .take_while(|r| !r.is_empty())
            .enumerate()
            .find_map(|(i, row)| (i + 1 == slot).then_some(row))
            .ok_or_else(|| io::Error::other("missing slot"))?;
        let mut meta = row.split('\t');
        let status = quote(meta.next().unwrap_or(""));
        let thread = quote(meta.next().unwrap_or(""));
        let model = quote(meta.next().unwrap_or(""));
        let title = quote(meta.next().unwrap_or(""));
        let usage = quote(meta.next().unwrap_or(""));
        let agent = quote(meta.next().unwrap_or(""));
        let queued = meta.nth(1).unwrap_or("0");
        let state = format!(
            r#"{{"event":"state","slot":{slot},"thread":{thread},"state":{status},"model":{model},"title":{title},"agent":{agent},"usage":{usage},"request":{request},"queued":{queued},"offline":{},"first":{first},"evicted":{evicted}}}"#,
            quote(offline)
        );
        if previous != state {
            writeln!(out, "{state}")?;
            previous = state;
        }
        for _ in parts.by_ref().take_while(|r| !r.is_empty()) {}
        for entry in parts.filter(|r| !r.is_empty()) {
            let mut f = entry.splitn(if timed { 6 } else { 5 }, '\t');
            let observed = if timed { f.next().unwrap_or("0") } else { "0" };
            let local = f.next().unwrap_or("0");
            let kind = quote(f.next().unwrap_or(""));
            let turn = quote(f.next().unwrap_or(""));
            let id = quote(f.next().unwrap_or(""));
            let text = quote(f.next().unwrap_or(""));
            writeln!(
                out,
                r#"{{"event":"item","slot":{slot},"thread":{thread},"turn":{turn},"id":{id},"kind":{kind},"local":{local},"observed":{observed},"revision":{rev},"text":{text}}}"#
            )?;
        }
        out.flush()?;
        if once || !offline.is_empty() {
            return Ok(());
        }
        if timed {
            rev.push_str("/2");
        }
        conn.set_read_timeout(None)?;
        match wire::read(&mut conn) {
            Ok(msg) if msg.is_empty() => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(e) => return Err(e),
            _ => return Err(io::Error::other("invalid event notification")),
        }
        conn.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    }
}
