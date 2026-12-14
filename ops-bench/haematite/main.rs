//! B3 storage trial. Only synthetic inputs. The caller supplies current
//! visibility on every read. The private basis grants no access.
#![forbid(unsafe_code)]

mod store;

use haematite::{Database, EventStore, Hash, ReadOnlyDatabase};
use std::{
    fmt::Write as _,
    fs::{File, OpenOptions},
    io::{Read, Write},
    num::NonZeroUsize,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    process::ExitCode,
};
use store::Result;

// The caller compares this public locator with the cell resolved from Git.
const CELL: &str = include_str!("cell.tsv");
const ATTEMPTS: &[u8] = b"SIMULATED attempts";
const REVIEWS: &[u8] = b"SIMULATED reviews";
const FAILED: &[u8] = b"1 failed";
const CORRECTION: &[u8] = b"private\tSIMULATED correction 26.91 ms";
const OTHER_FAILED: &[u8] = b"2 failed";
const EDITED: &[u8] = b"private\tSIMULATED correction 26.95 ms";
const LATER: &[u8] = b"public\tlater public review";
const CAPTURED: usize = 2;
const MAX: usize = CAPTURED + 1;

#[derive(Clone, Copy)]
enum Cut {
    Saved,
    Head,
}

// Per-origin BLAKE3 commitment to the logical prefix in append order.
// Storage timestamps can change on a rebuild and are not source evidence.
fn digest(origin: &[u8], records: &[Vec<u8>]) -> Hash {
    let mut input = b"B3/1\0".to_vec();
    for part in CELL.trim_end().split('\t') {
        input.extend_from_slice(part.as_bytes());
        input.push(0);
    }
    input.extend_from_slice(origin);
    input.push(0);
    for record in records {
        input.extend_from_slice(&(record.len() as u64).to_be_bytes());
        input.extend_from_slice(record);
    }
    Hash::of(&input)
}

struct History {
    attempts: Vec<Vec<u8>>,
    reviews: Vec<Vec<u8>>,
}

impl History {
    // Both heads belong to a single committed root. Never advance one
    // origin to fill a gap, or infer a prefix from a maximum position.
    fn read(dir: &Path, cut: Cut) -> Result<Self> {
        let db = ReadOnlyDatabase::open(dir.join("store"))?;
        if db.shard_count() != 1 {
            return Err("unexpected shards".into());
        }
        let pass = db.snapshot()?;
        let root = pass
            .first()
            .ok_or("missing shard")?
            .committed_root()
            .ok_or("missing root")?;
        let stream = |origin: &[u8]| -> Result<Vec<Vec<u8>>> {
            let head = pass
                .stream_head_at(0, root, origin)?
                .ok_or("missing origin")?;
            // Bound the read itself. A saved view never decodes newer
            // private payloads to replace records its reader cannot see.
            let count = match cut {
                Cut::Saved => CAPTURED,
                Cut::Head => usize::try_from(head)?,
            };
            if !(CAPTURED..=MAX).contains(&count) || head < count as u64 {
                return Err("incomplete or over budget".into());
            }
            let limit = NonZeroUsize::new(count).ok_or("empty budget")?;
            let page = pass.read_page_at(0, root, origin, 0, limit)?;
            if page.events.len() != count {
                return Err("missing event".into());
            }
            page.events
                .into_iter()
                .enumerate()
                .map(|(i, event)| {
                    if event.seq != i as u64 || event.payload.len() > 128 {
                        return Err("invalid record".into());
                    }
                    Ok(event.payload)
                })
                .collect()
        };
        Ok(Self {
            attempts: stream(ATTEMPTS)?,
            reviews: stream(REVIEWS)?,
        })
    }

    fn basis(&self) -> [u8; 64] {
        let mut bytes = [0; 64];
        bytes[..32].copy_from_slice(digest(ATTEMPTS, &self.attempts[..CAPTURED]).as_bytes());
        bytes[32..].copy_from_slice(digest(REVIEWS, &self.reviews[..CAPTURED]).as_bytes());
        bytes
    }

    fn verified(dir: &Path, cut: Cut) -> Result<Self> {
        let mut receipt = [0; 64];
        let mut file = File::open(dir.join("basis"))?;
        file.read_exact(&mut receipt)?;
        if file.read(&mut [0])? != 0 {
            return Err("trailing bytes".into());
        }
        let history = Self::read(dir, cut)?;
        if receipt != history.basis() {
            return Err("changed history".into());
        }
        Ok(history)
    }

    fn view(&self, granted: bool) -> Result<String> {
        let mut links = String::new();
        let mut visible = 0;
        for raw in &self.attempts {
            let attempt = str::from_utf8(raw)?;
            if attempt.chars().any(char::is_control) {
                return Err("invalid attempt".into());
            }
            writeln!(links, "link attempt {attempt}")?;
        }
        for raw in &self.reviews {
            let (scope, text) = str::from_utf8(raw)?
                .split_once('\t')
                .ok_or("missing scope")?;
            if text.is_empty() || text.chars().any(char::is_control) {
                return Err("invalid review".into());
            }
            match scope {
                "private" if !granted => continue,
                "private" | "public" => {}
                _ => return Err("invalid scope".into()),
            }
            visible += 1;
            writeln!(links, "link review {text}")?;
        }
        Ok(format!(
            "attempts {}\nreviews {visible}\n{links}",
            self.attempts.len()
        ))
    }
}

fn seed(dir: &Path, failed: &[u8], correction: &[u8]) -> Result<()> {
    let store = EventStore::new(store::create(dir, "store")?);
    let written = store
        .append_batch(ATTEMPTS, &[failed, b"8 succeeded"], 0)
        .and_then(|_| store.append_batch(REVIEWS, &[correction, b"public\tpublic tail"], 0));
    store.into_database().close()?;
    written?;
    let basis = History::read(dir, Cut::Saved)?.basis();
    let mut file = OpenOptions::new()
        .mode(0o600)
        .create_new(true)
        .write(true)
        .open(dir.join("basis"))?;
    file.write_all(&basis)?;
    file.sync_all()?;
    File::open(dir)?.sync_all()?;
    Ok(())
}

fn append(dir: &Path, origin: &[u8]) -> Result<()> {
    let history = History::verified(dir, Cut::Saved)?;
    let payload: &[u8] = match origin {
        REVIEWS => LATER,
        ATTEMPTS => match history.attempts[0].as_slice() {
            FAILED => b"9 succeeded retry-of 1",
            OTHER_FAILED => b"9 succeeded retry-of 2",
            _ => return Err("missing predecessor".into()),
        },
        _ => return Err("unknown source".into()),
    };
    let store = EventStore::new(Database::open(dir.join("store"), store::runtime())?);
    let appended = store.append(origin, payload, CAPTURED as u64);
    store.into_database().close()?;
    appended?;
    Ok(())
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("missing directory")?;
    let dir = Path::new(&path);
    let action = args.next().ok_or("missing action")?;
    match (action.to_str(), args.len()) {
        (Some("seed"), 0) => seed(dir, FAILED, CORRECTION),
        (Some("seed"), 1) => match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
            Some("changed-attempt") => seed(dir, OTHER_FAILED, CORRECTION),
            Some("changed-review") => seed(dir, FAILED, EDITED),
            _ => Err("unknown fixture".into()),
        },
        (Some("append-attempt"), 0) => append(dir, ATTEMPTS),
        (Some("append-review"), 0) => append(dir, REVIEWS),
        (Some("open" | "head"), 1) => {
            let granted = match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
                Some("granted") => true,
                Some("revoked") => false,
                _ => return Err("missing access".into()),
            };
            let cut = if action == "head" {
                Cut::Head
            } else {
                Cut::Saved
            };
            let output = History::verified(dir, cut)?.view(granted)?;
            std::io::stdout().lock().write_all(output.as_bytes())?;
            Ok(())
        }
        _ => Err("invalid command".into()),
    }
}

fn main() -> ExitCode {
    if run().is_ok() {
        ExitCode::SUCCESS
    } else {
        eprintln!("history unavailable");
        ExitCode::FAILURE
    }
}
