//! Store one explicitly curated catalogue. Only a trusted local importer
//! may choose its bytes. A service gets a fixed directory and root.
#![forbid(unsafe_code)]

mod store;

use haematite::ReadOnlyDatabase;
use std::{
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};
use store::Result;

const KEY: &[u8] = b"ops-bench/public-catalogue/1";
const MAX: usize = 256 * 1024;

fn line<'a>(rest: &mut &'a str) -> Option<&'a str> {
    let (header, body) = rest.split_once('\n')?;
    *rest = body;
    (header.len() <= 512).then_some(header)
}

fn number(field: &str) -> Option<usize> {
    if !field.as_bytes().iter().all(u8::is_ascii_digit) {
        return None;
    }
    field.parse().ok().filter(|&n| n <= 65_536)
}

// The service refuses a revision that is not forty lowercase hex digits.
// Refuse it here too, before it is stored under a root.
fn revision(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

// As the service: something other than white space and byte order marks,
// no control character, no parent step and no absolute path.
fn passage(path: &str) -> bool {
    let blank = |c: char| c.is_whitespace() || c == '\u{feff}';
    !path.trim_matches(blank).is_empty()
        && !path.chars().any(char::is_control)
        && !path.contains("..")
        && !path.starts_with('/')
}

// Validate the bounded envelope before creating a directory. A source
// excerpt can itself contain "end" or "complete". Only a declared byte
// length locates the next header. The service validates role semantics.
fn framed(bytes: &[u8]) -> Option<()> {
    if bytes.len() > MAX {
        return None;
    }
    let mut rest = str::from_utf8(bytes).ok()?.strip_prefix("ops-bench 1\n")?;
    for case in ["membership", "comment-plan", "comments"] {
        let id = line(&mut rest)?
            .strip_prefix("case ")?
            .strip_prefix(case)?
            .strip_prefix(' ')?;
        if !revision(id) {
            return None;
        }
        let mut count = 0;
        loop {
            let header = line(&mut rest)?;
            if header == "end" {
                break;
            }
            let mut fields = header.split(' ');
            let role = fields.next()?;
            let path = fields.next()?;
            if count >= 64
                || role.is_empty()
                || (count == 0 && role != "goal")
                || (count == 1 && role != "gap")
                || !passage(path)
            {
                return None;
            }
            let first = number(fields.next()?)?;
            let last = number(fields.next()?)?;
            let start = number(fields.next()?)?;
            let size = number(fields.next()?)?;
            if fields.next().is_some()
                || first == 0
                || last < first
                || !(1..=16 * 1024).contains(&size)
                || start + size > 65_536
            {
                return None;
            }
            let (excerpt, tail) = rest.split_at_checked(size)?;
            if excerpt.split_terminator('\n').count() != last - first + 1 {
                return None;
            }
            rest = tail.strip_prefix('\n')?;
            count += 1;
        }
        if count < 2 {
            return None;
        }
    }
    (rest == "complete\n").then_some(())
}

fn export(dir: &Path, pin: &str) -> Result<Vec<u8>> {
    let db = ReadOnlyDatabase::open(dir.join("public"))?;
    if db.shard_count() != 1 {
        return Err("unexpected shards".into());
    }
    let snapshot = db.snapshot()?;
    let root = snapshot
        .first()
        .ok_or("absent shard")?
        .committed_root()
        .ok_or("absent root")?;
    if root.to_string() != pin {
        return Err("changed root".into());
    }
    let bytes = snapshot.get_at(0, root, KEY)?.ok_or("missing catalogue")?;
    framed(&bytes).ok_or("invalid catalogue")?;
    Ok(bytes)
}

fn import(dir: &Path) -> Result<String> {
    let mut input = Vec::with_capacity(MAX + 1);
    io::stdin()
        .lock()
        .take(MAX as u64 + 1)
        .read_to_end(&mut input)?;
    framed(&input).ok_or("invalid input")?;
    let db = store::create(dir, "public")?;
    let committed = db
        .put(KEY.to_vec(), input.clone())
        .and_then(|()| db.commit());
    db.close()?;
    let pin = committed?.get(&0).ok_or("missing commit")?.to_string();
    if export(dir, &pin)? != input {
        return Err("readback mismatch".into());
    }
    Ok(pin)
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("missing directory")?;
    let dir = Path::new(&path);
    let action = args.next().ok_or("missing action")?;
    match (action.to_str(), args.len()) {
        (Some("import"), 0) => writeln!(io::stdout().lock(), "{}", import(dir)?)?,
        (Some("export"), 1) => {
            let pin = args
                .next()
                .and_then(|p| p.into_string().ok())
                .ok_or("missing pin")?;
            let bytes = export(dir, &pin)?;
            io::stdout().lock().write_all(&bytes)?;
        }
        _ => return Err("unknown command".into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    if run().is_ok() {
        ExitCode::SUCCESS
    } else {
        eprintln!("catalogue unavailable");
        ExitCode::FAILURE
    }
}
