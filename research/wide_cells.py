"""R65. Count regular-file work when a horizontal move leaves the viewport.

python3 -IB research/wide_cells.py --build "$work/probe" f32e086
python3 -IB research/wide_cells.py "$work/probe/target/debug/qat"
Use a new build directory and a private controlling PTY. Add --preview
to both commands to run with four retained previews. For paired timings
build both again with --release and pass STOCK --time PREVIEW on macOS.
"""
import argparse
import ctypes
import csv
import hashlib
import io
import json
import os
from pathlib import Path
import sys
import termios
import time

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "tests")]
from key_replay import build, replace
import pager


def instrument(root):
    pages = root / "crates/qat-source/src/pages.rs"
    with pages.open("a") as out:
        out.write(r'''
pub fn wide(kind: &str, start: u64, size: usize) {
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static EVENTS: AtomicUsize = AtomicUsize::new(0);
    assert!(EVENTS.fetch_add(1, Ordering::Relaxed) < 4096);
    let mut log = std::fs::OpenOptions::new().append(true).open("events").unwrap();
    writeln!(log, "{kind} {start} {size}").unwrap();
}
''')
    read = "file.read_exact_at(&mut self.buf[..size], lo)?;"
    replace(pages, read, read + ' wide("fill", lo, size);')
    table = root / "src/pager/table"
    # Force only the shortcut off. Keep placement, preview and file cache.
    condition = "if matches!(key, Action::Left | Action::Right) && self.window.selected().is_some() {"
    replace(table.with_suffix(".rs"), condition, '''
        qat_source::pages::wide("move", self.window.column, 0);
        if std::env::var_os("REFRAME").is_none()
            && matches!(key, Action::Left | Action::Right) && self.window.selected().is_some() {''')
    scan = "let result = self.scanner.next(&mut bytes);"
    batch = "let mut fields = 4096;"
    replace(table / "scan.rs", batch, 'qat_source::pages::wide("batch", 0, 0); ' + batch)
    replace(table / "scan.rs", scan, "let at = self.scanner.offset(); " + scan + '''
                qat_source::pages::wide("scan", at, before.len() - bytes.len());''')
    layout = "let layout = self.layout(size, numbers, depth);"
    replace(table / "paint.rs", layout, 'qat_source::pages::wide("paint", 0, 0); ' + layout)
    # Negative control: extend the first off-screen field by one byte
    # without touching the scanner, selection or rendered contents.
    bounds = "field.span.start, field.span.end"
    replace(table / "paint.rs", bounds, bounds + '''
            + u64::from(self.window.column == 4 && std::env::var_os("BAD_END").is_some())''')


def previews(root):
    """One scratch grid, four slots, invalidated on every reframe."""
    grid = root / "src/pager/table.rs"
    paint = root / "src/pager/table/paint.rs"
    replace(grid, "window: Window,", """window: Window,
    generation: std::cell::Cell<Option<u64>>,
    samples: std::cell::RefCell<[Option<(qat_table::Field, header::Preview)>; 4]>,""")
    replace(grid, "window: Window::default(),", """window: Window::default(),
            generation: std::cell::Cell::new(None),
            samples: std::cell::RefCell::new(Default::default()),""")
    reset = "self.scroll = Scroll::default();"
    replace(grid, reset, reset + " *self.samples.get_mut() = Default::default();")
    start = "let mut screen = 1;"
    # This experiment admits immutable input only. Refuse to reuse even
    # the field boundaries on an observed metadata change.
    replace(paint, start, '''
        let generation = pages.verify_replay()?;
        if self.generation.replace(Some(generation)).is_some_and(|old| old != generation) {
            return Err(io::Error::other("source changed during preview"));
        }
        ''' + start)
    read = "Preview::read(pages, field)?.paint(output, layout.width)?;"
    replace(paint, read, '''
                if i == 0 && j < 4 {
                    let slot = &mut self.samples.borrow_mut()[j];
                    if slot.as_ref().is_none_or(|(old, _)| old != field) {
                        *slot = Some((field.clone(), Preview::read(pages, field)?));
                    }
                    slot.as_ref().unwrap().1.paint(output, layout.width)?;
                } else {
                    ''' + read + '''
                }''')


WINDOW = 16384
CACHE = 4 * WINDOW
# Hand-labelled groups at 80 columns. Column 1 stays put with a stub.
GROUPS = {
    True: [(1, 2, 3, 4), (1, 5, 6, 7), (1, 8, 9, 10), (1, 11, 12, 13)],
    False: [(1, 2, 3, 4), (5, 6, 7, 8), (9, 10, 11, 12), (13,)],
}
COLUMNS = [*range(1, 14), *range(12, 0, -1)]


def fixture(n):
    # Generate bare source spans, including the quotes, separately from
    # the decoded preview. Split lines and doubled quotes are payload here.
    fields = [b"c%02d" % col for col in range(1, 14)]
    tail = b'"",\r\nend"'
    fields[1] = b'"c02' + tail
    pad = n - len(b",".join(fields)) - 2
    fields[1] = b'"c02' + b"x" * pad + tail
    data = b",".join(fields) + b"\r\n"
    assert len(data) == n
    values = [f"c{col:02}" for col in range(1, 14)]
    values[1] += "x" * pad + '",\r\nend'
    csv.field_size_limit(n)
    assert list(csv.reader(io.StringIO(data.decode(), newline=""), strict=True)) == [values]
    Path("cells.csv").write_bytes(data)
    spans = {}
    for i, field in enumerate(fields, 1):
        start = data.index(field)
        spans[i] = (start, start + len(field))
    return spans


def screen(trial, key, column, visible, samples=None):
    if samples is not None:
        before = len(trial.trace)
        start = time.monotonic_ns()
    frame = trial.frame(key, height=35, marker=b"CSV row 1 col %d  bytes " % column)
    trial.observe(lambda: b"  t source" in pager.CSI.sub(b"", trial.screen.pending))
    if samples is not None:
        samples.append(((time.monotonic_ns() - start) / 1e6, len(trial.trace) - before))
    row = frame[1]
    assert all(not frame[i] for i in range(2, 35)), frame
    width = 32 if visible == (13,) else 17
    cells = {c: "c02" + "x" * 13 + "…" if c == 2 else f"c{c:02}".ljust(width)
             for c in visible}
    assert pager.CSI.sub(b"", row).decode() == " │ ".join(cells.values()), row
    assert row.count(b"\x1b[7m") == row.count(b"\x1b[27m") == 1
    selected = row.split(b"\x1b[7m")[1].split(b"\x1b[27m")[0]
    assert selected.decode() == cells[column], selected
    return row, pager.CSI.sub(b"", trial.screen.pending).split(b"  t source")[0]


def configure(pin):
    Path("opts").write_text("paging=always\nheader_row=off\nheader_column="
                            + ("on" if pin else "off") + "\n")


def moves(pin):
    visible = ()
    for i, col in enumerate(COLUMNS):
        kind = "open" if not i else "hit" if col in visible else "miss"
        if kind != "hit":
            visible = next(group for group in GROUPS[pin] if col in group)
        key = b"" if not i else b"l" if i <= 12 else b"h"
        yield key, col, visible, kind


def drive(pin, **settings):
    configure(pin)
    log = Path("events")
    log.write_bytes(b"")
    results = []
    actions = []
    with pager.run("--config=opts", "--table=csv", "cells.csv", height=35,
                   settings=settings) as trial:
        for key, col, visible, kind in moves(pin):
            results.append(screen(trial, key, col, visible))
            actions.append((kind, visible))
        trial.finish()
    trace = [[]]
    for line in log.read_text().splitlines():
        event, start, size = line.split()
        start, size = int(start), int(size)
        if event == "move":
            assert start + 1 == COLUMNS[len(trace)] and size == 0
            trace.append([])
        else:
            trace[-1].append((event, start, size))
    assert len(trace) == len(actions)
    return results, actions, trace


def coordinates(results, spans):
    for col, (_, status) in zip(COLUMNS, results, strict=True):
        expected = b"q quit  CSV row 1 col %d  bytes %d..%d" % (col, *spans[col])
        assert status == expected, (col, status, expected)


def check(n, spans, actions, trace, force, preview_cache):
    """Compare each scanner path and fill to a regular-file window model."""
    cache = None
    totals = {"hit": [0] * 4, "miss": [0] * 4}
    for (kind, visible), events in zip(actions, trace, strict=True):
        scan = 0
        painting = False
        actual = []
        for event, at, size in events:
            if event == "scan":
                assert not painting and scan == at and size > 0, (scan, at, size)
                scan += size
            elif event in ("batch", "paint"):
                painting = event == "paint"
            else:
                assert event == "fill"
                actual.append((painting, at, size))
        assert scan == (0 if kind == "hit" and not force else n), (kind, scan, n)

        # Each raw window needs up to 16 KiB. A backward miss puts the
        # window at the right of a 64 KiB cache. Forward misses refill
        # from the request. The quoted preview starts after its opening ".
        expected = []
        requests = [(False, at) for at in range(0, scan, WINDOW)]
        if not preview_cache or scan:
            requests += [(True, spans[c][0] + (c == 2)) for c in visible]
        for preview, at in requests:
            end = min(n, at + WINDOW)
            if cache is None or at < cache or end > cache + CACHE:
                cache = max(0, end - CACHE) if cache is not None and at < cache else at
                expected.append((preview, cache, min(n - cache, CACHE)))
        assert actual == expected, (kind, visible, actual, expected)
        if kind != "open":
            row = totals[kind]
            row[0] += 1
            row[1] += scan
            for preview, _, size in actual:
                row[2 + preview] += size
    return totals


def transitions():
    # Column eight moves from the second slot to the fourth, then back.
    configure(True)
    spans = fixture(CACHE + 1)
    with pager.run("--config=opts", "--table=csv", "cells.csv", height=35) as trial:
        for c in range(1, 9):
            group = next(g for g in GROUPS[True] if c in g)
            previous = screen(trial, b"" if c == 1 else b"l", c, group)
        _, status = screen(trial, b"C", 8, (5, 6, 7, 8))
        assert status == previous[1] and status.endswith(b"bytes %d..%d" % spans[8])
        assert screen(trial, b"C", 8, (1, 8, 9, 10)) == previous
        trial.finish()

    # Narrow, then widen a selected value with wide and combining scalars.
    prefix = "漢e\u0301"
    text = prefix + "x" * 28
    path = Path("cells.csv")
    path.write_bytes(("a," + text + "\n").encode())
    with pager.run("--config=opts", "--table=csv", path) as trial:
        trial.frame(marker=b"row 1 col 1")
        for width, expected in [(80, text + " "), (36, prefix + "x" * 12 + "…"), (80, text + " ")]:
            if width != termios.tcgetwinsize(1)[1]:
                termios.tcsetwinsize(1, (5, width))
                key = b""
            else:
                key = b"l"
            row = trial.frame(key, marker=b"row 1 col 2")[1]
            selected = row.split(b"\x1b[7m")[1].split(b"\x1b[27m")[0]
            assert selected.decode() == expected, selected
        trial.finish()

    # Same length, restored mtime, observed ctime change. A delimiter has
    # gone. The prototype must refuse the old schema before the next hit.
    with pager.run("--config=opts", "--table=csv", path) as trial:
        trial.frame(marker=b"row 1 col 1")
        pager.rewrite(path, 1, b";")
        errors = trial.finish(b"l", expected=1)
        assert b"col 2" not in trial.trace, errors


def exercise(out, preview_cache):
    print("Per group: moves, scanner consumption, scan fill bytes, paint fill bytes", file=out)
    for n in (CACHE, CACHE + 1, 4 * CACHE + 3):
        spans = fixture(n)
        for pin in GROUPS:
            cached, actions, trace = drive(pin)
            full, reference, eager = drive(pin, REFRAME="1")
            coordinates(cached, spans)
            coordinates(full, spans)
            assert cached == full and actions == reference
            for force, observed in [(False, trace), (True, eager)]:
                totals = check(n, spans, actions, observed, force, preview_cache)
                print(n, "stub" if pin else "free", "full" if force else "reuse", totals,
                      file=out, flush=True)
            # Identical screens must not conceal real extra scans. Also
            # reject losing a whole miss at the first rightward crossing.
            dropped = trace.copy()
            dropped[4] = []
            # Keep read lengths identical but move the first crossing's fills.
            shifted = [[(kind, at + (kind == "fill"), size) for kind, at, size in events]
                       if i == 4 else events for i, events in enumerate(trace)]
            for bad in [eager, dropped] + ([shifted] if n > CACHE else []):
                try:
                    check(n, spans, actions, bad, False, preview_cache)
                except AssertionError:
                    continue
                raise AssertionError("accepted wrong scanner work")
    shifted, _, _ = drive(True, BAD_END="1")
    try:
        coordinates(shifted, spans)
    except AssertionError as wrong:
        assert wrong.args[0][0] == 5, wrong
        print("rejected shifted span", wrong, file=out)
    else:
        raise AssertionError("accepted wrong public span")
    if preview_cache:
        transitions()
        print("preview controls passed", file=out)


def sample(lib, unit, pin):
    from interactive import processes, usage

    configure(pin)
    results = []
    samples = {"hit": [], "miss": []}
    with pager.run("--config=opts", "--table=csv", "cells.csv", height=35) as trial:
        for key, col, visible, kind in moves(pin):
            results.append(screen(trial, key, col, visible, samples.get(kind)))
            if kind == "open":
                owner, renderer = processes(lib, trial)
                owner0 = usage(lib, [owner])[0]
                renderer0 = usage(lib, [renderer])[0]
        renderer1, rss, footprint = usage(lib, [renderer])
        owner1, owner_rss, owner_footprint = usage(lib, [owner])
        trial.finish()
    assert len(samples["hit"]) == 18 and len(samples["miss"]) == 6
    return results, dict(samples, owner_ms=(owner1 - owner0) * unit, renderer_ms=(renderer1 - renderer0) * unit,
                         rss=rss + owner_rss, footprint=footprint + owner_footprint)


def timings(out, candidate):
    binaries = [pager.binary, candidate]
    hashes = [hashlib.sha256(Path(binary).read_bytes()).hexdigest() for binary in binaries]
    assert hashes[0] != hashes[1]
    lib = ctypes.CDLL(None, use_errno=True)
    base = (ctypes.c_uint32 * 2)()
    assert lib.mach_timebase_info(base) == 0
    unit = base[0] / base[1] / 1e6
    pager.binary = candidate
    transitions()
    for n in (CACHE, CACHE + 1, 4 * CACHE + 3):
        spans = fixture(n)
        for pin in GROUPS:
            for r in range(6):
                previous = None
                for index in (0, 1) if r % 2 == 0 else (1, 0):
                    pager.binary = binaries[index]
                    rows, measures = sample(lib, unit, pin)
                    coordinates(rows, spans)
                    assert previous is None or rows == previous
                    previous = rows
                    print(json.dumps(dict(sha256=hashes[index], size=n, pin=pin, pair=r + 1,
                                          preview=bool(index), **measures)), file=out, flush=True)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", type=Path, metavar="NEW_DIR")
    parser.add_argument("--release", action="store_true", help="omit all trace instrumentation")
    parser.add_argument("--preview", action="store_true", help="apply the four-slot scratch change")
    parser.add_argument("--time", type=Path, metavar="PREVIEW", help="compare two release binaries")
    parser.add_argument("source", help="probe executable, or revision with --build")
    args = parser.parse_args()
    if args.time and (args.preview or args.build or sys.platform != "darwin"):
        parser.error("compare with STOCK --time PREVIEW on macOS")
    if args.release and not args.build:
        parser.error("--release needs --build")
    if args.build:
        args.build.mkdir()
        def patch(root):
            if not args.release:
                instrument(root)
            if args.preview:
                previews(root)
        build(args.build.resolve(), args.source, patch, release=args.release)
    else:
        pager.ensure_nonleader()
        sys.argv[1:] = [args.source, "--require-device"]
        with os.fdopen(os.dup(1), "w") as report:
            if args.time:
                preview = str(args.time.resolve(strict=True))
                pager.suite(lambda: timings(report, preview))
            else:
                pager.suite(lambda: exercise(report, args.preview))
