//! Summarise the renderer's private JSONL without launching the host.
use crate::json::Json;
use lodestone_json::Value;
use std::{
    fs,
    io::{self, BufRead, Read},
    path::PathBuf,
};

pub const LIMIT: u64 = 16 * 1024 * 1024;

#[expect(clippy::disallowed_types, reason = "one directory entry at a time")]
fn latest() -> io::Result<PathBuf> {
    let mut newest = None;
    for entry in fs::read_dir(".roost")? {
        let entry = entry?;
        let name = entry.file_name();
        if entry.file_type()?.is_file()
            && name
                .to_str()
                .is_some_and(|n| n.starts_with("perf-") && n.ends_with(".jsonl"))
            && newest.as_ref().is_none_or(|p| entry.path() > *p)
        {
            newest = Some(entry.path());
        }
    }
    newest.ok_or_else(|| {
        io::Error::other("No recordings here. Press Ctrl-K in Roost to capture one.")
    })
}

fn number(row: Value<'_>, key: &str) -> Option<u64> {
    std::str::from_utf8(row.get(key)?.raw()).ok()?.parse().ok()
}

#[expect(
    clippy::disallowed_types,
    reason = "a single bounded record and one timing per frame in a 16 MiB trace"
)]
pub fn run(path: Option<String>) -> io::Result<()> {
    let path = path.map_or_else(latest, |p| Ok(PathBuf::from(p)))?;
    let file = fs::File::open(&path)?;
    if !file.metadata()?.is_file() || file.metadata()?.len() > LIMIT {
        return Err(io::Error::other("Expected a recording up to 16 MiB"));
    }
    let mut reader = io::BufReader::new(file.take(LIMIT));
    let mut line = String::new();
    let mut samples = Vec::new();
    let mut frames = 0;
    let mut dropped = 0;
    let mut worst = (0, 0, 0, 0, 0, 0, 0);
    let mut max_draw = 0;
    let mut max_fetch = 0;
    let mut ended = false;
    loop {
        line.clear();
        if reader.by_ref().take(8192).read_line(&mut line)? == 0 {
            break;
        }
        if !line.ends_with('\n') {
            return Err(io::Error::other("Partial or oversized recording row"));
        }
        let row =
            Value::parse(line.as_bytes()).map_err(|_| io::Error::other("Invalid timing record"))?;
        let n = |key| number(row, key).unwrap_or(0);
        match row.text("event").as_str() {
            "start" if n("v") == 1 => {}
            "item" => {}
            "end" => {
                ended = true;
                dropped = n("dropped");
            }
            "frame" => {
                frames += 1;
                dropped = n("dropped");
                max_draw = max_draw.max(n("draw_us"));
                max_fetch = max_fetch.max(n("fetch_us"));
                if let Some(us) = number(row, "input_us") {
                    samples.push(us);
                    if us >= worst.0 {
                        worst = (
                            us,
                            n("slot"),
                            n("first"),
                            n("last"),
                            n("fetch_us"),
                            n("draw_us"),
                            n("wrapped"),
                        );
                    }
                }
            }
            _ => return Err(io::Error::other("Unsupported timing record")),
        }
    }
    println!(
        "{frames} frames · {dropped} dropped records · {}",
        if ended {
            "complete"
        } else {
            "open or incomplete"
        }
    );
    println!("Peak fetch {max_fetch} µs · peak draw and flush {max_draw} µs");
    if !samples.is_empty() {
        samples.sort_unstable();
        let len = samples.len();
        let (us, slot, first, last, fetch, draw, wrapped) = worst;
        println!(
            "{len} input frames · median {} µs · p95 {} µs · worst {us} µs",
            samples[(len - 1) / 2],
            samples[(len * 95).div_ceil(100) - 1]
        );
        println!(
            "Worst input frame · slot {slot} · items {first}–{last} · fetch {fetch} µs · draw and flush {draw} µs · {wrapped} newly laid out"
        );
    }
    Ok(())
}
