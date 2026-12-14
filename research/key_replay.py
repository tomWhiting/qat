"""R57–58. python3 -IB research/key_replay.py [revision] [--columns] [--rewrite] [--publication].

Count actual caller grants, validation offers and file-cache fills separately.
Build once in a temporary Git snapshot. No terminal or wall-clock measurement.
With --objects NEW_DIR retain the instrumented release build for replay_frames.py.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import select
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
// Synchronise the external writer at a specific point in a grant.
pub(super) fn revise() -> io::Result<()> {
    eprintln!("rewrite");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    assert_eq!(line, "resume\n");
    Ok(())
}

impl Pager {
    pub(super) fn replay(&mut self) -> io::Result<()> {
        let mode = std::env::var("REPLAY").unwrap();
        let edits: &[u8] = match mode.as_str() {
            "settle" => b"/\x0bid\x0e\x10",
            "invalid" | "rewrite" | "publication" => b"/\x0bid",
            "abandon" => b"/\x0bid\x7f",
            _ => unreachable!(),
        };
        let mut keys = Keys::new(self.search.keys);
        let mut work = Work::default();
        for &key in edits {
            assert!(!self.key(key, &mut keys, &mut work, None)?);
            for turn in 0..32 {
                if !self.search.active() { break }
                println!("scan");
                let answer = self.search.tick(&mut self.inputs.docs, None, &mut || false)?;
                if let Some((hit, row)) = answer {
                    println!("select");
                    self.select_hit(hit, row)?;
                    println!("hit {} {}", hit.start, hit.end);
                }
                println!("tick {} {}", key, self.search.message);
                if key == b'd' && mode == "abandon" { break }
                if key == b'd' && mode == "rewrite" && turn == 0 {
                    assert!(self.search.active());
                    revise()?;
                }
            }
            assert_eq!(self.search.active(), key == b'd' && mode == "abandon");
        }
        Ok(())
    }
}
'''


def instrument(root, columns, publication=None, *, frames=False):
    # Keep the normal Pager constructor, replacing terminal discovery and delivery.
    src = root / "src"
    pages = root / "crates/qat-source/src/pages.rs"
    # One build for the counters and the PTY. The PTY child has no REPLAY
    # variable. Keep terminal discovery intact and silence probes in that case.
    enabled = "*qat_source::pages::REPLAY"
    if frames:
        with pages.open("a") as out:
            out.write('\npub static REPLAY: std::sync::LazyLock<bool> = '
                      'std::sync::LazyLock::new(|| std::env::var_os("REPLAY").is_some());\n')

    def probe(statement, condition=enabled):
        return f"if {condition} {{ {statement} }}" if frames else statement

    replace(src / "main.rs", "if tty && !options.plain &&",
            f"if (tty || {enabled}) && !options.plain &&" if frames else "if !options.plain &&")
    pager = src / "pager.rs"
    text = pager.read_text()
    start = text.index("    let Some(inputs)")
    tail = text.index("    if options.settings.paging", start)
    setup = text[start:tail].replace("terminal.size()", "Size { rows: 24, cols: 80 }")
    hook = "pub fn run(options: &Options, depth: Depth) -> io::Result<Option<bool>> {"
    replace(pager, hook, hook + '\n    if std::env::var_os("REPLAY").is_some() {\n'
            + setup + "        pager.replay()?;\n        return Ok(Some(false));\n    }")
    with (src / "pager/interaction.rs").open("a") as out:
        trial = TRIAL
        if columns:
            trial = trial.replace("let edits:", 'if mode.ends_with("column") { return self.column_replay(&mode); } let edits:')
        out.write(trial)
    keys = src / "pager/search/keys.rs"
    grant = "let mut budget = 4 * qat_source::pages::LIMIT;"
    replace(keys, grant, grant + " " + probe('println!("grant {}", budget);'))
    feed = "if let Err(error) = scan.feed(key, &part[..n])"
    replace(keys, feed, probe('println!("offer {} {}", self.at - n as u64, n);') + " " + feed)
    fill = "file.read_exact_at(&mut self.buf[..size], lo)?;"
    replace(pages, fill, fill + " " + probe('println!("fill {}", size);', "*REPLAY"))
    if columns:
        columns.instrument(root, replace)
    if publication:
        # Exclude reopening, fixture setup and the harness's own metadata calls.
        stamp = "            let stat = file.metadata()?;"
        replace(root / "crates/qat-source/src/pages.rs", stamp, stamp + ' println!("stamp");')
        publication.instrument(root, replace)


GRANT = 65536
DOC = br'{"id":"id","\u0069d":2}'
assert DOC[2:4] == b"id" and DOC[12:19] == br"\u0069d"
assert json.loads(DOC, object_pairs_hook=list) == [("id", "id"), ("id", 2)]


def fixture(length, late):
    shift = length - len(DOC) - 1 if late else 0
    return (b" " * shift + DOC).ljust(length), shift


def document(length, late, shape="padding", invalid=False):
    if shape == "padding":
        doc, shift = fixture(length, late)
        if invalid:
            return doc[:-1] + b"!", []
        return doc, [(shift + 2, shift + 4), (shift + 12, shift + 19)]

    import key_objects
    doc, spans = key_objects.fixture(late, invalid)
    assert len(doc) == length
    if shape == "empty":
        # Keep array cardinality, line starts, commas and target bytes fixed.
        lines = doc.split(b"\n")
        for i, line in enumerate(lines):
            if line.startswith(b"{") and not line.startswith(DOC):
                comma = b"," if line.endswith(b",") else b""
                lines[i] = b"{}".ljust(len(line) - len(comma)) + comma
        doc = b"\n".join(lines)
        assert not invalid and len(doc) == length
        assert [item for item in json.loads(doc, object_pairs_hook=list) if item] == [[("id", "id"), ("id", 2)]]
        assert [doc[a:b] for a, b in spans] == [b"id", DOC[12:19]]
    else:
        assert shape == "nested"
    return doc, spans


def observe(binary, mode, length, late=False, shape="padding"):
    path = binary.parent / "fixture.json"
    doc, spans = document(length, late, shape, mode == "invalid")
    if mode == "invalid":
        assert not spans
        labels = [(key, "invalid JSON") for key in "id"]
    elif mode == "abandon":
        labels = [("i", "no match"), ("d", "abandon"), ("\x7f", "no match")]
    else:
        first, second = (f"hit {a} {b}" for a, b in spans)
        labels = [("i", "no match"), ("d", first), ("\x0e", second), ("\x10", first)]
    path.write_bytes(doc)
    trace = subprocess.check_output([binary, "--no-config", "--paging=always", path],
                                    env=dict(os.environ, REPLAY=mode), text=True, timeout=10)
    actual = []
    phase = None
    fills = {"scan": [], "select": []}
    stamps = {"scan": 0, "select": 0}
    for event in trace.splitlines():
        if event in fills:
            phase = event
        elif event == "stamp":
            if phase:
                stamps[phase] += 1
        elif event.startswith("fill "):
            fills[phase].append(int(event.split()[1]))
        else:
            actual.append(event)
            if event.startswith("tick "):
                phase = None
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
    label = mode if shape == "padding" else f"{mode} {shape}"
    print(label, "late" if late else "early", length, "grants", grants,
          "offers", len(offers), sum(offers), "fill bytes",
          {name: sum(sizes) for name, sizes in fills.items()})
    if any(stamps.values()):
        print("metadata", stamps, "scan excluding fills", stamps["scan"] - 2 * len(fills["scan"]))


def rewrite_after_grant(binary, mode, path, at, byte):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
    import pager
    os.utime(path, (1_600_000_000, 1_600_000_000))
    with subprocess.Popen([binary, "--no-config", "--paging=always", path],
                          env=dict(os.environ, REPLAY=mode), text=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        try:
            assert select.select([child.stderr], [], [], 10)[0], "no grant"
            assert child.stderr.readline() == "rewrite\n", "missing grant boundary"
            pager.rewrite(path, at, byte)
            output, errors = child.communicate("resume\n", timeout=10)
        finally:
            if child.poll() is None:
                child.kill()
        assert child.returncode == 0 and not errors, (output, errors)
    lines = output.splitlines()
    if "stamp" in lines and "scan" in lines:
        scan = lines[lines.index("scan"):]
        scan = scan[:scan.index("select")] if "select" in scan else scan
        print(mode, "metadata before selection", scan.count("stamp"),
              "excluding fills", scan.count("stamp") - 2 * sum(s.startswith("fill ") for s in scan))
    return lines


def revisions(binary):
    # Replace a key in a prefix already offered to validation. The second
    # spelling becomes the first hit even though only padding remains unread.
    path = binary.parent / "fixture.json"
    path.write_bytes(fixture(GRANT + 1, False)[0])
    trace = rewrite_after_grant(binary, "rewrite", path, 3, b"x")
    assert [line for line in trace if line.startswith("hit ")] == ["hit 12 19"], trace
    assert trace.count("offer 0 16384") == 3, trace  # i, id, id again
    print("changed JSON prefix: id moved to 12..19")

    # A reverse search misses in the suffix and schedules the prefix.
    # Replacing the very last selected field must reopen the suffix.
    path = binary.parent / "fixture.csv"
    row = b"a,y,c".ljust(63, b".") + b"\n"
    path.write_bytes(row.replace(b"y", b"z") + row * 2047)
    last = 2047 * len(row)
    trace = rewrite_after_grant(binary, "rewrite-column", path, last + 2, b"z")
    expected = f"hit {last + 2} {last + 3} row {last}"
    assert [line for line in trace if line.startswith("hit ")] == [expected], trace
    print("changed CSV suffix:", expected)


def build(root, revision, patch, *args, release=False):
    rev = subprocess.check_output(["git", "rev-parse", "--verify", revision + "^{commit}"], text=True).strip()
    archive = subprocess.check_output(["git", "archive", rev, "Cargo.toml", "Cargo.lock",
                                       ".cargo/config.toml", "rust-toolchain.toml", "src", "crates",
                                       "lodestone/crates", "ops-bench/Cargo.toml", "ops-bench/src/main.rs"])
    subprocess.run(["tar", "-xf", "-", "-C", root], input=archive, check=True)
    patch(root, *args)
    profile = ["--release"] if release else []
    subprocess.run(["cargo", "build", *profile, "--offline", "--locked", "-j1", "--bin", "qat",
                    "--target-dir", root / "target"], cwd=root, check=True)
    binary = root / "target" / ("release" if release else "debug") / "qat"
    print(rev, hashlib.sha256(binary.read_bytes()).hexdigest(), flush=True)
    return binary


def main(root, revision, columns, rewrite, publication):
    binary = build(root, revision, instrument, columns, publication)
    for late in (False, True):
        for length in [GRANT - 1, GRANT, GRANT + 1, 2 * GRANT + 1, 16 * GRANT + 1]:
            observe(binary, "settle", length, late)
        observe(binary, "invalid", GRANT + 1, late)
        observe(binary, "abandon", GRANT + 1, late)
    if columns:
        columns.observe(binary)
    if rewrite:
        revisions(binary)
    if publication:
        publication.observe(binary, rewrite_after_grant)


def objects(root, revision):
    root.mkdir()
    binary = build(root, revision, lambda path: instrument(path, None, frames=True), release=True)
    for late in (False, True):
        for shape in ("padding", "empty", "nested"):
            observe(binary, "settle", 16 * GRANT + 1, late, shape)
        observe(binary, "invalid", 16 * GRANT + 1, late, "nested")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("revision", nargs="?", default="HEAD")
    parser.add_argument("--columns", action="store_true")
    parser.add_argument("--rewrite", action="store_true", help="include both mid-search rewrites and column counters")
    parser.add_argument("--publication", action="store_true", help="pause inside the final grant and count file checks")
    parser.add_argument("--objects", type=Path, metavar="NEW_DIR", help="run only the populated JSON comparison")
    args = parser.parse_args()
    if args.objects:
        if args.columns or args.rewrite or args.publication:
            parser.error("--objects runs separately")
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        objects(args.objects.resolve(), args.revision)
        sys.exit(0)
    columns = publication = None
    if args.columns or args.rewrite or args.publication:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
    if args.columns or args.rewrite:
        import column_replay as columns
    if args.publication:
        import publication
    with tempfile.TemporaryDirectory() as work:
        main(Path(work), args.revision, columns, args.rewrite, publication)
