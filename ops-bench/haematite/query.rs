//! A local, single-shard JSONL trial. Only open directories made by load.
//! The root identifies data for comparison. It grants no access.
#![forbid(unsafe_code)]

mod store;

use haematite::ReadOnlyDatabase;
use lodestone_jq::{Limits, Output, Query};
use lodestone_json::Value;
use std::{
    io::{self, Read, Write},
    num::NonZeroUsize,
    path::Path,
    process::ExitCode,
};
use store::Result;

const BYTES: usize = 1 << 20;
const RECORDS: usize = 4096;
const START: &[u8] = b"row/";
const END: &[u8] = b"row0";

fn load(dir: &Path) -> Result<String> {
    let mut data = Vec::with_capacity(BYTES + 1);
    io::stdin()
        .lock()
        .take(BYTES as u64 + 1)
        .read_to_end(&mut data)?;
    if data.is_empty() || data.len() > BYTES {
        return Err("invalid input size".into());
    }
    let records = data
        .strip_suffix(b"\n")
        .unwrap_or(&data)
        .split(|&b| b == b'\n');
    for (i, row) in records.clone().enumerate() {
        if i >= RECORDS {
            return Err("too many records".into());
        }
        Value::parse(row).map_err(|_| "invalid record")?;
    }
    let db = store::create(dir, "rows")?;
    let commit = (|| -> Result<_> {
        for (i, row) in records.enumerate() {
            db.put(format!("row/{:04}", i + 1).into_bytes(), row.to_vec())?;
        }
        Ok(db.commit()?)
    })();
    db.close()?;
    Ok(commit?.get(&0).ok_or("missing root")?.to_string())
}

struct Batch {
    limits: Limits,
    rows: usize,
    output: Vec<u8>,
}

impl Batch {
    fn project(&mut self, query: &Query<'_>, key: &[u8], bytes: &[u8]) -> Result<()> {
        self.rows += 1;
        if self.rows > RECORDS || key != format!("row/{:04}", self.rows).as_bytes() {
            return Err("unexpected record key".into());
        }
        let value = Value::parse(bytes).map_err(|_| "invalid record")?;
        let mut run = query.run(value, self.limits);
        for item in &mut run {
            let item = item.map_err(|e| {
                if e.is_incomplete() {
                    "query budget exhausted"
                } else {
                    "query type error"
                }
            })?;
            let span = match item {
                Output::Source(v) => format!("{:?}", v.span()),
                Output::Null => String::from("-"),
            };
            let header = format!("{}\t{span}\t", self.rows);
            if header.len() + item.raw().len() + 1 > BYTES - self.output.len() {
                return Err("output too large".into());
            }
            self.output.extend_from_slice(header.as_bytes());
            self.output.extend_from_slice(item.raw());
            self.output.push(b'\n');
            self.limits.outputs -= 1;
        }
        self.limits.work = run.remaining_work();
        Ok(())
    }
}

fn select(
    dir: &Path,
    pin: &str,
    size: &str,
    expression: &str,
    work: Option<&String>,
) -> Result<Vec<u8>> {
    let limit = size
        .parse::<NonZeroUsize>()
        .ok()
        .filter(|n| n.get() <= 64)
        .ok_or("invalid page size")?;
    let query = Query::compile(expression).map_err(|_| "invalid query")?;
    let mut limits = Limits::default();
    if let Some(work) = work {
        limits.work = work.parse::<usize>()?.min(limits.work);
    }
    let db = ReadOnlyDatabase::open(dir.join("rows"))?;
    if db.shard_count() != 1 {
        return Err("unexpected shards".into());
    }
    let snapshot = db.snapshot()?;
    let root = snapshot
        .first()
        .ok_or("missing shard")?
        .committed_root()
        .ok_or("missing root")?;
    if root.to_string() != pin {
        return Err("root mismatch".into());
    }
    let mut batch = Batch {
        limits,
        rows: 0,
        output: Vec::with_capacity(BYTES),
    };
    let mut from = START.to_vec();
    loop {
        let page = snapshot.range_page_at(0, root, &from, END, limit)?;
        for (key, bytes) in &page.entries {
            batch.project(&query, key, bytes)?;
        }
        match page.next_from {
            None => return Ok(batch.output),
            Some(next) if next > from && next.as_slice() < END => from = next,
            Some(_) => return Err("invalid cursor".into()),
        }
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("missing directory")?;
    let dir = Path::new(&path);
    let params = args
        .map(|s| s.into_string().map_err(|_| "invalid argument"))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut stdout = io::stdout().lock();
    match params.as_slice() {
        [action] if action == "load" => writeln!(stdout, "{}", load(dir)?)?,
        [action, pin, size, expression, rest @ ..] if action == "query" && rest.len() <= 1 => {
            stdout.write_all(&select(dir, pin, size, expression, rest.first())?)?;
        }
        _ => return Err("expected load or query ROOT PAGE_SIZE QUERY [WORK]".into()),
    }
    stdout.flush()?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
