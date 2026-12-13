"""R59. From the root, python3 -IB research/reverse_fills.py [revision | --worktree].

Count file-cache fills under the real reverse row walk. Compare a caller that
reads nothing, one that reads each returned row forward, and the production
order: the row's last byte, then the row from its start.
Build pages.rs and reverse.rs from one revision with rustc, without Cargo.
Only a fill counter is added. No terminal or wall-clock measurement.
"""
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
FILL = "file.read_exact_at(&mut self.buf[..size], lo)?;"
COUNT = """ FILLS[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        FILLS[1].fetch_add(size as u64, std::sync::atomic::Ordering::Relaxed);"""
FILLS = """
pub static FILLS: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];
"""
# One grant is in hand at the start. Every Yield spends it exactly.
MAIN = r'''extern crate self as qat_source;
pub mod pages;
mod reverse;
use pages::{FILLS, Pages};
use reverse::{Reverse, Step};
use std::fmt::Write as _;
use std::sync::atomic::Ordering::Relaxed;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (grant, mode) = (args[2].parse::<usize>().expect("grant"), args[3].as_str());
    let mut pages = Pages::file(std::fs::File::open(&args[1])?)?;
    let mut walk = Reverse::new(pages.end());
    let (mut budget, mut grants, mut rows) = (grant, 1_u64, String::new());
    loop {
        match walk.next(&mut pages, &mut budget)? {
            Step::Row(row) => {
                write!(rows, " {} {}", row.start, row.end).expect("memory");
                if mode == "production" {
                    pages.window(row.end - 1)?;
                }
                let mut at = if mode == "none" { row.end } else { row.start };
                while at < row.end {
                    at += pages.window(at)?.len() as u64;
                }
            }
            Step::Yield => {
                assert_eq!(budget, 0);
                budget = grant;
                grants += 1;
            }
            Step::End => break,
            Step::Expired => unreachable!("regular file"),
        }
    }
    println!("rows{rows}");
    println!(
        "grants {} charged {} fills {} bytes {}",
        grants,
        grants * grant as u64 - budget as u64,
        FILLS[0].load(Relaxed),
        FILLS[1].load(Relaxed)
    );
    Ok(())
}
'''


def replace(path, anchor, replacement):
    source = path.read_text()
    if source.count(anchor) != 1:
        raise ValueError(f"expected one {anchor!r} in {path}")
    path.write_text(source.replace(anchor, replacement))


def build(work, revision):
    rev = None if revision == "--worktree" else subprocess.check_output(
        ["git", "rev-parse", "--verify", revision + "^{commit}"], cwd=ROOT, text=True).strip()
    print(rev or "worktree")
    for name, source in [("pages.rs", "crates/qat-source/src/pages.rs"),
                         ("reverse.rs", "src/pager/records/reverse.rs")]:
        data = (subprocess.check_output(["git", "show", f"{rev}:{source}"], cwd=ROOT)
                if rev else (ROOT / source).read_bytes())
        print(source, hashlib.sha256(data).hexdigest())
        (work / name).write_bytes(data)
    replace(work / "pages.rs", FILL, FILL + COUNT)
    with (work / "pages.rs").open("a") as out:
        out.write(FILLS)
    (work / "main.rs").write_text(MAIN)
    # The repository root selects the pinned toolchain.
    subprocess.run(["rustc", "--edition", "2024", "-o", work / "reverse_fills", work / "main.rs"],
                   cwd=ROOT, check=True)
    return work / "reverse_fills"


def fixtures():
    """At most 128 KiB each, two file caches. Rows of 1 to 41 bytes with no
    final LF, then rows longer than one 16 KiB window."""
    short, i = bytearray(), 0
    while len(short) + 45 <= 128 << 10:
        short += b"r" * (i * 37 % 41) + b"\n"
        i += 1
    short += b"last"
    sizes = [16385, 20000, 40000, 3, 17000, 30000]
    long = b"".join(bytes([65 + n]) * size + b"\n" for n, size in enumerate(sizes))
    assert max(len(short), len(long)) <= 128 << 10
    return [("short rows", bytes(short)), ("long rows", long)]


def spans(data):
    """Rows last first. LF ends a row and stays with it."""
    out, start = [], 0
    while start < len(data):
        end = data.find(b"\n", start) + 1 or len(data)
        out.append((start, end))
        start = end
    return out[::-1]


def observe(binary, path, name, data, grant, mode):
    rows, stats = subprocess.check_output([binary, path, str(grant), mode],
                                          text=True, timeout=60).splitlines()
    numbers = list(map(int, rows.split()[1:]))
    expected = spans(data)
    assert list(zip(numbers[::2], numbers[1::2], strict=True)) == expected, (name, grant, mode)
    words = stats.split()
    got = dict(zip(words[::2], map(int, words[1::2]), strict=True))
    # Every byte below the last is examined and charged once. Grants
    # follow from the charge alone, whatever the caller reads.
    charged = len(data) - 1
    assert got["charged"] == charged, (name, grant, mode, got)
    assert got["grants"] == max(1, -(-charged // grant)), (name, grant, mode, got)
    # A fill moves at most one 64 KiB cache. Every examined byte arrived in one.
    assert got["bytes"] >= charged and got["fills"] << 16 >= got["bytes"], (name, grant, mode, got)
    count = len(expected)
    print(f"{name:10} {len(data)} bytes {count:5} rows  grant {grant:5}  {mode:10} "
          f"grants {got['grants']:3}  fills {got['fills']:6}  fill bytes {got['bytes']:10}  "
          f"per row {got['fills'] / count:.2f}  per source byte {got['bytes'] / len(data):.1f}")


def main(work, revision):
    binary = build(work, revision)
    for name, data in fixtures():
        path = work / "fixture"
        path.write_bytes(data)
        for grant in (4096, 16384):
            for mode in ("none", "forward", "production"):
                observe(binary, path, name, data, grant, mode)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable assertions")
    with tempfile.TemporaryDirectory() as scratch:
        main(Path(scratch), sys.argv[1] if len(sys.argv) > 1 else "3a32ee7")
