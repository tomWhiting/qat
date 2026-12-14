"""R58. Repeat within a recovered JSON line on macOS (one serial release build).

python3 -IB research/warm.py --build "$work/probe" f497609
python3 -IB research/warm.py "$work/probe/target/release/qat" > "$work/warm.jsonl"
"""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from key_objects import LENGTH
from key_replay import build, replace
from replay_frames import json_case, pager, processes, reject_suffix, settle, usage


# A one-off in-band receipt avoids racing the PTY's final cold redraw.
# Repeating cursor-hide is idempotent and the pager never emits this pair.
READY = b"\x1b[?25l" * 2
RECEIPT = r'''
                    if previous == Some(true) && !work.recovering && !self.search.active() {
                        use std::io::Write;
                        let hit = self.scratch.hit.expect("first key");
                        assert_eq!((self.top.byte, hit.start, hit.end), (1048551, 1048553, 1048555));
                        previous = None;
                        output.write_all(b"\x1b[?25l\x1b[?25l")?;
                        output.flush()?;
                    }'''


def instrument(root):
    ui = root / "src/pager/interaction.rs"
    screen = "let mut screen = Screen::default();"
    replace(ui, screen, screen + " let mut previous = Some(false);")
    key = "Event::Key(key) => {"
    replace(ui, key, key + " if key == 16 && previous.is_some() { previous = Some(true); }")
    replace(ui, "frame.finish()?;", "frame.finish()?;" + RECEIPT)
    draw = "if !work.recovering || (work.dirty"
    replace(ui, draw, 'assert!(previous.is_some() || !work.recovering, "recovery resumed"); ' + draw)


def sample(shape, lib, unit):
    path, setup, labels = json_case(LENGTH, True, shape)
    with pager.run("--no-config", "--paging=always", path, mono=True) as trial:
        for key, marker in setup:
            trial.frame(key, marker=marker)
        for label in labels[:-1]:
            settle(trial, *label)
        key, prompt, spelling = labels[-1]
        assert READY not in trial.trace
        assert os.write(pager.master, key) == 1
        trial.observe(lambda: trial.trace.endswith(READY))
        assert trial.screen.rows[-1] == prompt and spelling in trial.screen.body[1]

        owner, renderer = processes(lib, trial)
        start = len(trial.trace)
        owner0 = usage(lib, [owner])[0]
        renderer0 = usage(lib, [renderer])[0]
        times = [settle(trial, *label) for label in labels[-2:]]
        renderer1, rss, footprint = usage(lib, [renderer])
        owner1, owner_rss, owner_footprint = usage(lib, [owner])
        written = len(trial.trace) - start
        trial.finish(b"\rq")
        assert trial.trace.count(READY) == 1
    return dict(ms=times, owner_ms=(owner1 - owner0) * unit, renderer_ms=(renderer1 - renderer0) * unit,
                terminal=written, rss=rss + owner_rss, footprint=footprint + owner_footprint)


def exercise(report):
    digest = hashlib.sha256(Path(pager.binary).read_bytes()).hexdigest()
    lib = ctypes.CDLL(None, use_errno=True)
    base = (ctypes.c_uint32 * 2)()
    assert lib.mach_timebase_info(base) == 0
    unit = base[0] / base[1] / 1e6
    for late in (False, True):
        reject_suffix(late)
    shapes = ("empty", "nested")
    for i in range(6):
        for shape in shapes if i % 2 == 0 else shapes[::-1]:
            result = sample(shape, lib, unit)
            print(json.dumps(dict(sha256=digest, shape=shape, run=i + 1, **result)), file=report, flush=True)


if __name__ == "__main__":
    if not __debug__ or sys.platform != "darwin":
        raise SystemExit("Use macOS with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", type=Path, metavar="NEW_DIR")
    parser.add_argument("source", help="probe executable, or revision with --build")
    args = parser.parse_args()
    if args.build:
        args.build.mkdir()
        build(args.build.resolve(), args.source, instrument, release=True)
    else:
        pager.ensure_nonleader()
        sys.argv[1:] = [args.source, "--require-device"]
        with os.fdopen(os.dup(1), "w") as report:
            pager.suite(lambda: exercise(report))
