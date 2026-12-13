"""R57. From the repository root, python3 -IB research/key_replay.py [revision].

Count actual caller grants, validation offers and file-cache fills separately.
Build once in a temporary Git snapshot. No terminal or wall-clock measurement.
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def replace(path, anchor, replacement):
    source = path.read_text()
    if source.count(anchor) != 1:
        raise ValueError(f"expected one {anchor!r} in {path}")
    path.write_text(source.replace(anchor, replacement))


# Use the real command dispatcher but control precisely when the next key arrives.
# A tick can return a new selection or leave a previous selection on screen.
TRIAL = r'''
impl Pager {
    pub(super) fn replay(&mut self) -> io::Result<()> {
        let mode = std::env::var("REPLAY").unwrap();
        let edits: &[u8] = match mode.as_str() {
            "settle" => b"/\x0bid\x0e\x10",
            "invalid" => b"/\x0bid",
            "abandon" => b"/\x0bid\x7f",
            _ => unreachable!(),
        };
        let mut keys = Keys::new(self.search.keys);
        let mut work = Work::default();
        for &key in edits {
            assert!(!self.key(key, &mut keys, &mut work, None)?);
            for _ in 0..3 {
                if !self.search.active() { break }
                let answer = self.search.tick(&mut self.inputs.docs, None, &mut || false)?;
                if let Some((hit, row)) = answer {
                    self.select_hit(hit, row)?;
                    println!("hit {} {}", hit.start, hit.end);
                }
                println!("tick {} {}", key, self.search.message);
                if key == b'd' && mode == "abandon" { break }
            }
            assert_eq!(self.search.active(), key == b'd' && mode == "abandon");
        }
        Ok(())
    }
}
'''


def instrument(root):
    # Keep the normal Pager constructor, replacing terminal discovery and delivery.
    src = root / "src"
    replace(src / "main.rs", "if tty && !options.plain &&", "if !options.plain &&")
    pager = src / "pager.rs"
    text = pager.read_text()
    start = text.index("    let Some(inputs)")
    tail = text.index("    if options.settings.paging", start)
    setup = text[start:tail].replace("terminal.size()", "Size { rows: 24, cols: 80 }")
    hook = "pub fn run(options: &Options, depth: Depth) -> io::Result<Option<bool>> {"
    replace(pager, hook, hook + '\n    if std::env::var_os("REPLAY").is_some() {\n'
            + setup + "        pager.replay()?;\n        return Ok(Some(false));\n    }")
    with (src / "pager/interaction.rs").open("a") as out:
        out.write(TRIAL)
    keys = src / "pager/search/keys.rs"
    grant = "let mut budget = 4 * qat_source::pages::LIMIT;"
    replace(keys, grant, grant + ' println!("grant {}", budget);')
    feed = "if let Err(error) = scan.feed(key, &part[..n])"
    replace(keys, feed, 'println!("offer {} {}", self.at - n as u64, n); ' + feed)
    fill = "file.read_exact_at(&mut self.buf[..size], lo)?;"
    replace(root / "crates/qat-source/src/pages.rs", fill, fill + ' println!("fill {}", size);')


GRANT = 65536
DOC = br'{"id":"id","\u0069d":2}'
assert DOC[2:4] == b"id" and DOC[12:19] == br"\u0069d"
assert json.loads(DOC, object_pairs_hook=list) == [("id", "id"), ("id", 2)]


def observe(binary, mode, length, labels):
    path = binary.parent / "fixture.json"
    doc = DOC.ljust(length)
    path.write_bytes(doc[:-1] + b"!" if mode == "invalid" else doc)
    trace = subprocess.check_output([binary, "--no-config", "--paging=always", path],
                                    env=dict(os.environ, REPLAY=mode), text=True, timeout=10)
    events = trace.splitlines()
    fills = [int(e.split()[1]) for e in events if e.startswith("fill ")]
    actual = [e for e in events if not e.startswith("fill ")]
    expected = []
    for key, outcome in labels:
        for start in range(0, length, GRANT):
            expected.append(f"grant {GRANT}")
            for pos in range(start, min(length, start + GRANT), 16384):
                expected.append(f"offer {pos} {min(length - pos, 16384)}")
            result = "searching source" if start + GRANT < length else outcome
            if result.startswith("hit "):
                expected.append(result)
                result = "key match"
            expected.append(f"tick {ord(key)} {result}")
            if outcome == "abandon":
                break
    assert actual == expected, (actual, expected)
    offers = [int(e.split()[2]) for e in actual if e.startswith("offer ")]
    grants = sum(e.startswith("grant ") for e in actual)
    print(mode, length, "grants", grants, "offers", len(offers), sum(offers),
          "fill bytes", sum(fills), fills)


def main(root, revision):
    rev = subprocess.check_output(["git", "rev-parse", "--verify", revision + "^{commit}"], text=True).strip()
    archive = subprocess.check_output(["git", "archive", rev, "Cargo.toml", "Cargo.lock",
                                       ".cargo/config.toml", "rust-toolchain.toml", "src", "crates",
                                       "lodestone/crates", "ops-bench/Cargo.toml", "ops-bench/src/main.rs"])
    subprocess.run(["tar", "-xf", "-", "-C", root], input=archive, check=True)
    instrument(root)
    subprocess.run(["cargo", "build", "--offline", "--locked", "-j1", "--bin", "qat",
                    "--target-dir", root / "target"], cwd=root, check=True)
    binary = root / "target/debug/qat"
    print(rev, hashlib.sha256(binary.read_bytes()).hexdigest())
    for length in [GRANT - 1, GRANT, GRANT + 1]:
        observe(binary, "settle", length, [("i", "no match"), ("d", "hit 2 4"),
                                         ("\x0e", "hit 12 19"), ("\x10", "hit 2 4")])
    observe(binary, "invalid", GRANT + 1, [(key, "invalid JSON") for key in "id"])
    observe(binary, "abandon", GRANT + 1, [("i", "no match"), ("d", "abandon"), ("\x7f", "no match")])


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        main(Path(work), sys.argv[1] if len(sys.argv) > 1 else "HEAD")
