"""R63. Count reversal work in the command and grant paths without terminal I/O.

python3 -IB research/reversal.py [commit]
python3 -IB research/reversal.py --resident [commit]
python3 -IB research/reversal.py --build NEW_DIR [commit]
python3 -IB research/reversal.py --measure PAIR_DIR

Omitting the revision overlays working Rust sources in a disposable archive.
The separate release pair uses macOS and a foreground command PTY.
The default and paired arms are a historical reconstruction: both run with
the reader's cached-head comparison disabled. Only --resident runs it.
"""
import argparse
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import key_replay as base
from key_objects import LENGTH
from key_replay import replace


def before(path, anchor, patch):
    replace(path, anchor, patch + "\n" + anchor)


def after(path, anchor, patch):
    replace(path, anchor, anchor + "\n" + patch)


def original(path, name):
    text = path.read_text()
    start = text.index("struct " + name + " {")
    end = text.index("\n}", start) + 2
    with path.open("a") as out:
        out.write('\n#[expect(dead_code, reason = "only the control type size is observed")]\n')
        out.write(text[start:end].replace("struct ", "struct Old") + "\n")
        out.write(f"pub fn sizes() -> (usize,usize) {{ (size_of::<Old{name}>(), size_of::<{name}>()) }}\n")


def prototype(root):
    search = root / "src/pager/search.rs"
    job = search.with_suffix("") / "job.rs"
    keys = job.with_name("keys.rs")
    pages = root / "crates/qat-source/src/pages.rs"
    # The current key and original upper bound already exist. Keep only
    # the previous lower bound and whether this cursor owes a fallback.
    after(search, "pub(super) struct Search {", "    undo: Option<std::num::NonZeroU64>,")
    after(search, "            query: Vec::new(),", "            undo: None,")
    for anchor in ["pub const fn forget_selection(&mut self) {",
                   "pub fn prompt(&mut self, direction: Direction, saved: &Bookmark) {",
                   "        self.member = None;\n        self.repeats = fields::Repeats::default();"]:
        after(search, anchor, "        self.undo = None;")
    before(search, "        let wrapped = self.boundary.take() == Some(direction);",
           "        let undo = self.undo.take();")
    # Only a successful forward repeat can populate the hint. Never use
    # this path for JSONL, filtered views, live input or a wrap.
    after(search, "            Progress::Member { key, value } => {", """
                if job.direction == Direction::Forward && job.extent == Extent::Partial
                    && docs.len() == 1 && docs[0].json() && docs[0].pipe.is_none()
                    && job.row().is_none() && let Some(old) = self.member
                    && old.key.start < key.start && old.generation == docs[0].pages.replay_generation()
                {
                    self.undo = std::num::NonZeroU64::new(old.key.start);
                }""")
    before(search, "        job.extent = if wrapped {", """
        if !wrapped && repeat.is_some() && !forward && let Some(at) = undo {
            job.narrow(at.get());
        }""")
    after(keys, "pub(in crate::pager) struct Keys {", "    pub narrowed: bool,")
    after(keys, "            at: base,", "            narrowed: false,")
    after(job, "impl Job {", """
    pub(super) fn narrow(&mut self, lo: u64) {
        if let Cursor::Document(keys) = &mut self.cursor {
            keys.scan = KeyDomain::new(0, lo..keys.origin.end, Direction::Backward);
            keys.scan.narrowed = true;
        }
    }""")
    # Keep Replay.origin unchanged. An observed change restarts the
    # original full search. A restricted miss owes a separate full grant.
    before(job, "            if !matches!(result, Progress::Exhausted) {", """
            if matches!(result, Progress::Exhausted)
                && let Cursor::Document(keys) = &mut self.cursor && keys.scan.narrowed {
                keys.scan = KeyDomain::new(0, keys.origin.clone(), self.direction);
                return Ok(Progress::Pending);
            }""")
    after(pages, "impl Pages {", """
    pub fn forget_bytes(&mut self) {
        if let Source::Disk { base, .. } = &mut self.source { *base = None; }
    }""")
    # The descriptor still supplies length and modified time. Dropping
    # cached pages is independent of the lower bound for key comparisons.
    before(job, "            self.cursor.verify(doc, self.direction)?;", """
            if let Cursor::Document(keys) = &self.cursor
                && keys.scan.narrowed && keys.scan.keep() == 0 {
                doc.pages.forget_bytes();
            }""")


# REPLAY=variant:keys:change. Gates run in the harness only. Copy the
# reader's publication path verbatim, including generation invalidation.
TRIAL = r'''
impl Pager {
    pub(super) fn replay(&mut self) -> io::Result<()> {
        let mode = std::env::var("REPLAY").unwrap();
        let parts = mode.split(':').collect::<Vec<_>>();
        let mut keys = Keys::new(self.search.keys);
        let mut work = Work::default();
        let mut stop = || false;
        println!("sizes {:?} {:?}", super::search::sizes(), super::search::key_sizes());
        for action in format!("/Kid{}", parts[1]).bytes() {
            let key = match action { b'K'=>11, b'N'=>14, b'P'=>16, b'B'=>127, _=>action };
            println!("key {}", action as char);
            if key == 16 && matches!(parts[2], "equal" | "observed") { revise()?; }
            if key == 16 && parts[0] == "fresh" { self.inputs.docs[0].pages.forget_bytes(); }
            assert!(!self.key(key, &mut keys, &mut work, None)?);
            for turn in 0..80 {
                if !self.search.active() { break }
                println!("scan");
                BATCH
                if key == 16 && parts[2] == "cancel" && turn == 0 {
                    assert!(self.search.active());
                    assert!(!self.key(27, &mut keys, &mut work, None)?);
                    assert!(self.search.editing().is_none());
                    println!("abandoned");
                }
            }
            assert!(!self.search.active());
            let [starts, units] = lodestone_json::take_counts();
            println!("counts {starts} {units}");
            println!("status {}", self.search.message);
        }
        Ok(())
    }
}
'''


def mask_stamp(pages, condition):
    stamp = "(stat.ctime(), stat.ctime_nsec())"
    for anchor in ["changed: " + stamp, "Ok(Some(" + stamp + "))"]:
        replace(pages, anchor, anchor.replace(stamp, "if " + condition + " { (0,0) } else { " + stamp + " }"))


def historical(root):
    """Reconstruct the reader R63 measured, which trusted its cached page.

    A later reader compares a cached head when a whole-document key scan
    starts. Turn that off in the scratch copy for every arm, so the full
    and hint searches again differ only by the hint. Other later changes
    stay. Never apply this to the resident control.
    """
    keys = root / "src/pager/search/keys.rs"
    if "self.head = pages.resident_head();" in keys.read_text():
        replace(keys, "self.head = pages.resident_head();", "self.head = 0;")


def instrument(root):
    historical(root)
    search = root / "src/pager/search.rs"
    job = search.with_suffix("") / "job.rs"
    keys = job.with_name("keys.rs")
    ui = search.with_name("interaction.rs")
    pages = root / "crates/qat-source/src/pages.rs"
    names = root / "lodestone/crates/lodestone-json/src/keys.rs"
    original(search, "Search")
    original(keys, "Keys")
    after(search, "mod keys;", "pub use keys::sizes as key_sizes;")
    prototype(root)
    before(job, "            keys.scan = KeyDomain::new(0, lo..keys.origin.end, Direction::Backward);",
           '            if matches!(std::env::var("REPLAY").unwrap().split(\':\').next(), Some("full" | "fresh")) { return; }\n'
           '            println!("hint {lo}");')
    before(job, "                keys.scan = KeyDomain::new(0, keys.origin.clone(), self.direction);",
           '                println!("fallback");')
    replace(job, "                doc.pages.forget_bytes();",
            '                if !std::env::var("REPLAY").unwrap().starts_with("resident:")\n'
            '                { doc.pages.forget_bytes(); }')
    # Mask only the inode change time in the collision cases.
    mask_stamp(pages, 'std::env::var("REPLAY").unwrap().ends_with(":equal")')
    after(pages, "let Some(stamp) = self.checked_stamp()? else {\n            return Ok(0);\n        };",
          '        println!("check");')

    # Count admitted names and UTF-16 comparisons separately from bytes offered.
    with names.open("a") as out:
        out.write("""
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
static STARTS: AtomicU64 = AtomicU64::new(0);
static UNITS: AtomicU64 = AtomicU64::new(0);
pub fn take_counts() -> [u64;2] { [STARTS.swap(0, Relaxed), UNITS.swap(0, Relaxed)] }
""")
    after(names.with_name("lib.rs"), "pub use keys::{Key, KeyHit, KeyOrder, KeyScan};",
          "pub use keys::take_counts;")
    after(names, "        s.part = Part::default();",
          "        if s.matched.is_some() { STARTS.fetch_add(1, Relaxed); }")
    before(names, "                let unit = self.1.get(*index).copied();",
           "                UNITS.fetch_add(1, Relaxed);")
    before(keys, "        Ok(self.finish(file))", """
        if self.narrowed && std::env::var("REPLAY").unwrap().ends_with(":publication") {
            crate::pager::interaction::revise()?;
        }""")
    src = ui.read_text()
    batch = src[src.index("            let last = self.search.message;"):].split("\n        }\n", 1)[0]
    batch = batch.replace("self.select_hit(hit, row)?;",
                          'println!("hit {} {}", hit.start, hit.end); self.select_hit(hit, row)?;')
    base.instrument(root, None)
    replace(ui, base.TRIAL, base.TRIAL.split("impl Pager")[0] + TRIAL.replace("BATCH", batch))


def snapshot(root, patch, working):
    if working:
        paths = ("src", "crates", "lodestone/crates")
        changed = subprocess.check_output(["git", "diff", "--name-only", "HEAD", "--", *paths])
        new = subprocess.check_output(["git", "ls-files", "--others", "--exclude-standard", *paths])
        for name in sorted(set((changed + new).decode().splitlines())):
            path = Path(name)
            if path.suffix == ".rs" and path.is_file():
                (root / path).parent.mkdir(exist_ok=True, parents=True)
                shutil.copyfile(path, root / path)
    digest = hashlib.sha256()
    for name in sorted(root.rglob("*.rs")):
        digest.update(str(name.relative_to(root)).encode() + b"\0" + name.read_bytes() + b"\0")
    print("source", digest.hexdigest(), flush=True)
    patch(root)


def run(binary, doc, moves, variant="hint", change="stable", rewrite=None, ext="json"):
    path = binary.parent / ("probe." + ext)
    path.write_bytes(doc)
    mode = f"{variant}:{moves}:{change}"
    if rewrite:
        lines = base.rewrite_after_grant(binary, mode, path, *rewrite)
    else:
        result = subprocess.run([binary, "--no-config", "--paging=always", path],
                                env=dict(os.environ, REPLAY=mode), text=True, timeout=20,
                                capture_output=True, check=True)
        assert not result.stderr, result.stderr
        lines = result.stdout.splitlines()
    return lines


def numbers(lines, word):
    return [tuple(map(int, x.split()[1:])) for x in lines if x.startswith(word + " ")]


def action(trace):
    return trace[len(trace) - 1 - trace[::-1].index("key P"):]


def work(lines, size, passes=1):
    # Physical fills include selecting the hit. Check validation offers
    # separately and require a fresh grant after a restricted miss.
    offers = [(i, min(16384, size - i)) for i in range(0, size, 16384)]
    grants = (size + 65535) // 65536
    assert numbers(lines, "offer") == offers * passes
    assert lines.count("scan") == lines.count("grant 65536") == grants * passes
    assert lines.count("check") == (grants + 1) * passes
    assert lines.count("fallback") <= passes - 1
    if "fallback" in lines:
        assert lines[lines.index("fallback") + 1] == "scan"
    if numbers(lines, "hit"):
        at = next(i for i, x in enumerate(lines) if x.startswith("hit "))
        assert lines[at - 1] == "check" and "scan" not in lines[at:]
    return (numbers(lines, "counts")[0], sum(n for n, in numbers(lines, "fill")),
            grants * passes, lines.count("check"))


def controls(binary):
    three = br'{"id":1,"\u0069d":2,"id":3} '
    labels = [(2, 4), (9, 16), (21, 23), (9, 16), (2, 4)]
    trace = run(binary, three, "NNPP")
    assert numbers(trace, "hit") == labels and numbers(trace, "hint") == [(9,)]
    print(trace[0], "continuation", labels)
    assert not numbers(run(binary, three, "NBdP"), "hint")
    assert not numbers(run(binary, three, "NP", ext="jsonl"), "hint")
    wrap = run(binary, three, "NPPP")
    assert numbers(wrap, "hint") == [(2,)] and numbers(wrap, "hit") == labels[:2] + labels[:1] + labels[2:3]

    for shape in ("empty", "nested"):
        doc, spans = base.document(LENGTH, True, shape)
        for variant in ("full", "hint"):
            trace = run(binary, doc, "NPNP", variant)
            assert numbers(trace, "hit") == spans * 2 + spans[:1]
            assert numbers(trace, "hint") == ([(spans[0][0],)] * 2 if variant == "hint" else [])
            last = action(trace)
            print(shape, variant, work(last, LENGTH))
            assert numbers(last, "counts")[0][0] == (91460 if variant == "full" and shape == "nested" else 1)
        if shape == "nested":
            for variant, passes in (("fresh", 1), ("hint", 2)):
                missing = action(run(binary, doc, "NP", variant, "equal", (spans[0][0] + 1, b"x")))
                assert missing[-1] == "status start" and not numbers(missing, "hit")
                print("lost nested", variant, work(missing, LENGTH, passes))

    # Same-length, fixed-mtime edits. Equal mode additionally masks ctime.
    # At 65,537 bytes selection can leave the first or the last page in cache.
    raw = b'{"id":0,"id":1,"id":2} '
    for length, late in [(len(raw), False), (65537, False), (65537, True)]:
        shift = length - len(raw) if late else 0
        doc = raw.rjust(shift + len(raw)).ljust(length)
        for variant in ("full", "resident", "fresh", "hint"):
            trace = run(binary, doc, "NNP", variant, "equal", (shift + 10, b"x"))
            result = action(trace)
            stale = not late and variant in ("full", "resident")
            start = shift + (9 if stale else 2)
            assert numbers(result, "hit") == [(start, start + 2)], result
            double = not stale and variant in ("hint", "resident")
            assert result.count("fallback") == int(double)
            print("lost", length, shift, variant, start, work(result, length, 1 + double))
        inserted = doc.replace(b'"id":1', b'"ix":1')
        result = action(run(binary, inserted, "NP", "hint", "equal", (shift + 10, b"d")))
        assert numbers(result, "hit") == [(shift + 9, shift + 11)]
        work(result, length)
        invalid = action(run(binary, doc, "NNP", "hint", "equal", (length - 1, b"!")))
        assert not numbers(invalid, "hit") and invalid[-1] == "status invalid JSON"
        work(invalid, length)

    doc = raw.ljust(65537)
    for change, passes in [("observed", 1), ("publication", 2)]:
        result = action(run(binary, doc, "NNP", "hint", change, (10, b"x")))
        assert numbers(result, "hit") == [(2, 4)] and "fallback" not in result
        print(change, work(result, len(doc), passes))
    miss = action(run(binary, doc, "NP", "hint", "equal", (3, b"x")))
    assert not numbers(miss, "hit") and miss[-1] == "status start"
    print("miss", work(miss, len(doc), 2))
    cancelled = action(run(binary, doc, "NNP", "hint", "cancel"))
    assert "abandoned" in cancelled and not numbers(cancelled, "hit") and cancelled[-1] == "status "
    assert numbers(cancelled, "offer") == [(i, 16384) for i in range(0, 65536, 16384)]
    print("edit, JSONL, wrap, insertion, suffix, cancellation controls passed")


def resident_probe(root):
    """Normal command, validation and paint. Vary only cache policy and the observed ctime."""
    pages = root / "crates/qat-source/src/pages.rs"
    job = root / "src/pager/search/job.rs"
    mask_stamp(pages, 'std::env::var("CACHE_TRIAL").unwrap() != "observed"')
    if "fn window_compared" in pages.read_text():
        # The reader compares the head itself. "compare" is that reader with
        # only the collision injected. The other two break it on purpose:
        # trust the cached page, or drop it without comparing.
        after(pages, "impl Pages {", """
    pub fn discard_head(&mut self) {
        if let Source::Disk { base: base @ Some(0), .. } = &mut self.source { *base = None }
    }""")
        replace(root / "src/pager/search/keys.rs", "self.head = pages.resident_head();", """
            self.head = match std::env::var("CACHE_TRIAL").unwrap().as_str() {
                "cached" => 0,
                "discard" => { pages.discard_head(); 0 }
                "compare" | "observed" => pages.resident_head(),
                _ => unreachable!(),
            };""")
        return
    # Before the reader compared: the historical R63 probe.
    after(pages, "impl Pages {", """
    pub fn revisit_head(&mut self) -> io::Result<()> {
        let Source::Disk { file, base, generation, .. } = &mut self.source else { return Ok(()) };
        if *base != Some(0) { return Ok(()) }
        match std::env::var("CACHE_TRIAL").unwrap().as_str() {
            "discard" => *base = None,
            "compare" => {
                let mut buf = [0; LIMIT];
                let mut changed = false;
                let size = small(self.end.min(FILE_BYTES as u64));
                for (i, old) in self.buf[..size].chunks_mut(LIMIT).enumerate() {
                    let new = &mut buf[..old.len()];
                    file.read_exact_at(new, (i * LIMIT) as u64)?;
                    if old != new {
                        changed = true;
                        old.copy_from_slice(new);
                    }
                }
                *generation += u64::from(changed);
            }
            "cached" | "observed" => {}
            _ => unreachable!(),
        }
        Ok(())
    }""")
    before(job, "                keys.verify(doc, |_, _, starts| KeyDomain::new(0, starts, direction))",
           "                if keys.scan.keep() == 0 { doc.pages.revisit_head()?; }")


def resident(binary):
    from interactive import pager
    # A later reader releases a validated key when its document proves invalid.
    refutes = "prompt.saved.refuted" in (binary.parents[2] / "src/pager/search.rs").read_text()

    def exercise():
        path = Path("resident.json")
        doc = b'{"id":0,"id":1,"id":2} '
        inverse = b"\x1b[7m"
        for mode in ("observed", "cached", "discard", "compare"):
            # A changed key, an invalid suffix and a rewrite of the same byte.
            for offset, byte in ((10, b"x"), (22, b"!"), (10, b"d")):
                path.write_bytes(doc)
                os.utime(path, (1_600_000_000, 1_600_000_000))
                with pager.run("--no-config", "--paging=always", path, mono=True,
                               settings={"CACHE_TRIAL": mode}) as trial:
                    trial.frame()
                    for key, start in ((b"/\x0bid", 2), (b"\x0e", 9), (b"\x0e", 16)):
                        row = trial.frame(key, marker=b"/ key id  ^N next")[1]
                        assert row.startswith(inverse + b"id\x1b[27m", start), row
                    pager.rewrite(path, offset, byte)
                    invalid = offset == 22 and mode != "cached"
                    marker = b"invalid JSON" if invalid else b"^N next"
                    row = trial.frame(b"\x10", marker=marker)[1]
                    visible = pager.CSI.sub(b"", row)
                    assert visible == (doc if mode == "cached" else path.read_bytes()), row
                    start = row.find(inverse)
                    if mode == "cached" or doc[offset:offset + 1] == byte:
                        expected = 9
                    elif invalid:
                        expected = 16 if mode == "discard" and not refutes else -1
                    else:
                        expected = 2
                    assert start == expected and row.count(inverse) == int(start >= 0), row
                    if start >= 0:
                        assert row.startswith(inverse + b"id\x1b[27m", start), row
                    print(mode, offset, marker, start, visible, file=report, flush=True)
                    trial.finish(b"\rq")

    def late():
        """An invalid byte beyond the cached head, where no stamp and no compared byte reports it."""
        trio = b'{"id":0,"id":1,"id":2} '
        doc = trio.ljust(65542)
        path = Path("late.json")
        span = re.compile(rb"\x1b\[7m(.*?)\x1b\[27m")
        seen = {}

        def shown(body):
            return [(m.start(), m.group(1).decode()) for _, row in sorted(body.items())
                    for m in span.finditer(row)]

        def session(name, *files):
            path.write_bytes(doc if name[0] != "other" else trio)
            os.utime(path, (1_600_000_000, 1_600_000_000))
            return pager.run("--no-config", "--paging=always", *files, mono=True,
                             settings={"CACHE_TRIAL": name[1]})

        def select(trial, last=3):
            trial.frame()
            for key, start in ((b"/\x0bid", 2), (b"\x0e", 9), (b"\x0e", 16))[:last]:
                assert shown(trial.frame(key, marker=b"/ key id  ^N next")) == [(start, "id")]

        def note(name, step, body, trial):
            status = pager.CSI.sub(b"", trial.screen.pending).decode().strip()
            seen[name + (step,)] = shown(body)
            print("late", *name, step, shown(body), repr(" ".join(status.split())), file=report, flush=True)

        def value(name, trial):
            # Ctrl-K acts only on a validated key. The prompt that follows
            # always draws, so an ignored Ctrl-K is observed without a wait.
            note(name, "value", trial.frame(b"\x0b/", marker=b"^K JSON key"), trial)

        for mode in ("observed", "compare"):
            for byte in (b"!", b" "):
                name = ("repeat", mode, byte.decode())
                with session(name, path) as trial:
                    select(trial)
                    pager.rewrite(path, len(doc) - 1, byte)
                    marker = b"invalid JSON" if byte == b"!" else b"^N next"
                    note(name, "ctrl-p", trial.frame(b"\x10", marker=marker), trial)
                    note(name, "enter", trial.frame(b"\r", marker=b"q quit"), trial)
                    value(name, trial)
                    if byte == b"!":
                        # Valid again. A later miss must keep the new selection,
                        # across the grant that yields before it.
                        pager.rewrite(path, len(doc) - 1, b" ")
                        note(name, "again", trial.frame(b"\x0bid", marker=b"/ key id  ^N next"), trial)
                        note(name, "miss", trial.frame(b"\x10", marker=b"^P wrap"), trial)
                    trial.finish(b"\x1bq")
                name = ("draft", mode, byte.decode())
                with session(name, path) as trial:
                    select(trial)
                    assert shown(trial.frame(b"\r", marker=b"byte 16 ")) == [(16, "id")]
                    pager.rewrite(path, len(doc) - 1, byte)
                    trial.frame(b"/", marker=b"^K JSON key")
                    marker = b"/ key id  " + (b"invalid JSON" if byte == b"!" else b"^N next")
                    note(name, "draft", trial.frame(b"\x0bid", marker=marker), trial)
                    note(name, "escape", trial.frame(b"\x1b", marker=b"q quit"), trial)
                    if byte == b"!":
                        # The earlier query survives. Repeat it outside the prompt.
                        note(name, "next", trial.frame(b"]", marker=b"invalid JSON"), trial)
                    trial.finish()
        # An ordinary miss keeps the selection.
        name = ("miss", "compare", "")
        with session(name, path) as trial:
            select(trial, 1)
            note(name, "ctrl-p", trial.frame(b"\x10", marker=b"^P wrap"), trial)
            note(name, "enter", trial.frame(b"\r", marker=b"q quit"), trial)
            value(name, trial)
            trial.finish(b"\x1bq")
        # So does invalid JSON found in another file.
        name = ("other", "compare", "")
        other = Path("other.json")
        other.write_bytes(b'{"id":0}!')
        with session(name, path, other) as trial:
            select(trial)
            note(name, "ctrl-n", trial.frame(b"\x0e", marker=b"invalid JSON"), trial)
            note(name, "enter", trial.frame(b"\r", marker=b"q quit"), trial)
            # Nor does a draft that meets it there refute the saved key here.
            trial.frame(b"/", marker=b"^K JSON key")
            note(name, "draft", trial.frame(b"\x0bx", marker=b"/ key x  invalid JSON"), trial)
            note(name, "escape", trial.frame(b"\x1b", marker=b"q quit"), trial)
            value(name, trial)
            trial.finish(b"\x1bq")

        for mode in ("observed", "compare"):
            # Before that reader, equal stamps left the key at 16 selected,
            # its value reachable and the saved selection restorable.
            stale = mode == "compare" and not refutes
            for step in ("ctrl-p", "enter", "value"):
                old = [(20, "2")] if step == "value" else [(16, "id")]
                assert seen["repeat", mode, "!", step] == (old if stale else []), (mode, step)
            assert seen["repeat", mode, " ", "ctrl-p"] == seen["repeat", mode, " ", "enter"] == [(9, "id")]
            assert seen["repeat", mode, " ", "value"] == [(13, "1")]
            assert seen["repeat", mode, "!", "again"] == seen["repeat", mode, "!", "miss"] == [(2, "id")]
            assert seen["draft", mode, "!", "draft"] == []
            for step in ("escape", "next"):
                assert seen["draft", mode, "!", step] == ([(16, "id")] if stale else []), (mode, step)
            # An observed stamp change alone already releases a saved selection.
            kept = [(16, "id")] if mode == "compare" else []
            assert seen["draft", mode, " ", "escape"] == kept, mode
        for name in ("miss", "other"):
            at = 2 if name == "miss" else 16
            assert seen[name, "compare", "", "enter"] == [(at, "id")], name
            assert seen.get((name, "compare", "", "escape"), [(at, "id")]) == [(at, "id")], name
            assert seen[name, "compare", "", "value"] == [(at + 4, str(at // 7))], name

    pager.ensure_nonleader()
    sys.argv[1:] = [str(binary), "--require-device"]
    with os.fdopen(os.dup(1), "w") as report:
        pager.suite(lambda: (exercise(), late()))


def release_pair(root, revision):
    # Clone one source snapshot before either build. Keep all counters,
    # synthetic metadata and gates out of the timed binaries.
    import warm

    def prepare(src):
        # Before the copy, so both timed arms trust the cached page.
        historical(src)
        ui = src / "src/pager/interaction.rs"
        replace(ui, "if !work.recovering\n                    || (work.dirty", "if !work.recovering || (work.dirty")
        warm.instrument(src)
        after(ui, "let mut previous = Some(false);",
              "let warm_fixture = self.inputs.docs[0].pages.end() == 1048577;")
        replace(ui, "if key == 16 && previous.is_some()", "if warm_fixture && key == 16 && previous.is_some()")
        shutil.copytree(src, root / "hint")
        prototype(root / "hint")

    root.mkdir()
    (root / "full").mkdir()
    base.build(root / "full", revision or "HEAD", snapshot, prepare, not revision, release=True)
    hint = root / "hint"
    subprocess.run(["cargo", "build", "--release", "--offline", "--locked", "-j1",
                    "--bin", "qat", "--target-dir", hint / "target"], cwd=hint, check=True)
    print("hint", hashlib.sha256((hint / "target/release/qat").read_bytes()).hexdigest())


def filtered_neighbour(pager, records):
    """Change membership without touching any of the three keys."""
    path = Path("changed.jsonl")
    first = b'{"keep":true,"id":1}\n'
    path.write_bytes(first + b'{"weep":true,"id":2}\n' + b'{"keep":true,"id":3}\n')
    os.utime(path, (1_600_000_000, 1_600_000_000))
    with pager.run("--no-config", "--table=jsonl", "-n", path, height=7) as trial:
        records.frame(trial)
        records.frame(trial, b"f.keep\r", b"filtered byte 0 ")
        records.frame(trial, b"/", b"/ ")
        for key, row in ((b"\x0bid", b"1"), (b"\x0e", b"3"), (b"\x10", b"2")):
            if row == b"2":
                pager.rewrite(path, len(first) + 2, b"k")
            rows = records.frame(trial, key, b"/ key id  ^N next")
            assert rows[2].split()[0] == row, rows
        records.frame(trial, b"\r", b"filtered key match byte 35 ")
        trial.finish()


def measure(root):
    import ctypes
    import json
    import warm
    import records
    import search

    def sessions():
        lib = ctypes.CDLL(None, use_errno=True)
        clock = (ctypes.c_uint32 * 2)()
        assert lib.mach_timebase_info(clock) == 0
        unit = clock[0] / clock[1] / 1e6
        for binary in binaries.values():
            warm.pager.binary = binary
            search.json_key_reversal()
            records.filtered_repeat_rewrite(Path("filtered.jsonl"))
            filtered_neighbour(warm.pager, records)
            for late in (False, True):
                warm.reject_suffix(late)
        for i in range(6):
            shapes = ("empty", "nested")
            for shape in shapes if i % 2 == 0 else shapes[::-1]:
                order = list(binaries)
                for name in order if i % 2 == 0 else order[::-1]:
                    warm.pager.binary = binaries[name]
                    row = warm.sample(shape, lib, unit)
                    print(json.dumps(dict(shape=shape, variant=name, run=i + 1, **row)),
                          file=report, flush=True)

    if sys.platform != "darwin":
        raise SystemExit("macOS PTY and process accounting required")
    warm.pager.ensure_nonleader()
    binaries = {name: str(root / name / "target/release/qat") for name in ("full", "hint")}
    sys.argv[1:] = [binaries["full"], "--require-device"]
    with os.fdopen(os.dup(1), "w") as report:
        warm.pager.suite(sessions)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Use Python with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("revision", nargs="?")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--resident", action="store_true")
    mode.add_argument("--build", type=Path, metavar="NEW_DIR")
    mode.add_argument("--measure", type=Path, metavar="PAIR_DIR")
    args = parser.parse_args()
    if args.resident:
        from interactive import pager
        pager.ensure_nonleader()
        with tempfile.TemporaryDirectory() as scratch:
            resident(base.build(Path(scratch), args.revision or "HEAD", snapshot, resident_probe, not args.revision))
    elif args.build:
        release_pair(args.build.resolve(), args.revision)
    elif args.measure:
        measure(args.measure.resolve())
    else:
        with tempfile.TemporaryDirectory() as scratch:
            controls(base.build(Path(scratch), args.revision or "HEAD", snapshot, instrument, not args.revision))
