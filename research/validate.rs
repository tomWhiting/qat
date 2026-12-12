//! Full sequential JSONL validation, separate from the viewport timings.
//! Read-only input on stdin. Never emit sample records or file names.
use lodestone_json::{Error, Scanner};
use std::io::{self, Read};

#[derive(Default)]
struct Record {
    parser: Scanner,
    result: Option<Error>,
    bytes: u64,
}

#[derive(Default)]
struct Stats {
    records: u64,
    syntax: u64,
    depth: u64,
    bytes: u64,
    longest: u64,
    newlines: u64,
}

impl Record {
    fn feed(&mut self, part: &[u8]) {
        self.bytes += part.len() as u64;
        if self.result.is_none() {
            self.result = self.parser.feed(part, |_| {}).err();
        }
    }

    fn finish(&mut self, stats: &mut Stats) {
        let parser = std::mem::take(&mut self.parser);
        match self.result.take().or_else(|| parser.finish(|_| {}).err()) {
            Some(Error::Syntax(_)) => stats.syntax += 1,
            Some(Error::Depth(_)) => stats.depth += 1,
            None => (),
        }
        stats.records += 1;
        stats.longest = stats.longest.max(self.bytes);
        self.bytes = 0;
    }
}

fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut buf = [0; 65536];
    let mut row = Record::default();
    let mut stats = Stats::default();
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        stats.bytes += n as u64;
        for line in buf[..n].split_inclusive(|&b| b == b'\n') {
            if let Some(data) = line.strip_suffix(b"\n") {
                row.feed(data);
                row.finish(&mut stats);
                stats.newlines += 1;
            } else {
                row.feed(line);
            }
        }
    }
    if row.bytes > 0 {
        row.finish(&mut stats);
    }
    println!(
        "bytes={} records={} LF={} longest={} syntax={} depth={}",
        stats.bytes, stats.records, stats.newlines, stats.longest, stats.syntax, stats.depth
    );
    Ok(())
}
