"""Table navigation through a foreground PTY. Use Python 3.11+ on macOS.

python3 -IB research/tables.py BEFORE [AFTER] > /tmp/tables.jsonl
The first binary must already support --table. Test a repeated column shift
in a viewport containing a large field, and verify selected source spans.
"""
from collections import defaultdict
import ctypes
import hashlib
import json
import os
from pathlib import Path
from statistics import median
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from interactive import distribution, pager, processes, usage


def fixture(name, count, width):
    # Exactly three fields. One contains a quoted newline. The first and
    # last have independent identities to catch stale rows and selections.
    path = Path(name)
    with path.open("wb") as stream:
        for n in range(count):
            stream.write(b"%07d,\"%s\n\",v%07d\n" % (n, b"x" * width, n))
    assert path.stat().st_size == count * (width + 21)
    return path, count, width


def run(source, lib, unit):
    path, count, width = source
    times = defaultdict(list)
    written = defaultdict(list)
    with pager.run("--no-config", "--table=csv", path, height=35) as trial:
        def step(key, row, column, case):
            left = row * (width + 21)
            start, end = [(0, 7), (8, width + 11), (width + 12, width + 20)][column]
            marker = b"row %d col %d  bytes %d..%d" % (row+1, column+1, left+start, left+end)
            before = len(trial.trace)
            stamp = time.monotonic_ns()
            frame = trial.frame(key, height=35, marker=marker + b"  t source")
            times[case].append((time.monotonic_ns() - stamp) / 1e6)
            written[case].append(len(trial.trace) - before)
            styled = "│".encode() in frame[1]
            pinned = styled and row != 0
            for i, content in frame.items():
                if styled and i == 2 and count > 1:
                    assert pager.CSI.sub(b"", content).decode() == "─┼─".join(["─" * 24] * 3)
                    continue
                if pinned and i == 1:
                    n = 0
                else:
                    n = row + i - 1 - int(pinned) - int(styled and count > 1 and i > 2)
                if n < count:
                    assert b"v%07d" % n in content, (i, content)
                else:
                    assert not content, (i, content)
            active = frame[3 if pinned else 1]
            selected = active.split(b"\x1b[7m")[1].split(b"\x1b[27m")[0]
            assert selected.startswith([b"%07d" % row, b"xxx", b"v%07d" % row][column])

        step(b"", 0, 0, "opened")
        pair = processes(lib, trial)
        ticks = usage(lib, pair)[0]
        for _ in range(6):
            for key, col in [(b"l", 1), (b"l", 2), (b"h", 1), (b"h", 0)]:
                step(key, 0, col, "column")
        step(b"G", count-1, 0, "end")
        step(b"g", 0, 0, "start")
        done, rss, footprint = usage(lib, pair)
        trial.finish()
    return dict(times=times, written=written, cpu=(done-ticks)*unit, rss=rss, footprint=footprint)


def exercise():
    lib = ctypes.CDLL(None, use_errno=True)
    base = (ctypes.c_uint32 * 2)()
    assert lib.mach_timebase_info(base) == 0
    unit = base[0] / base[1] / 1e6
    out = defaultdict(list)
    for source in (fixture("small.csv", 131072, 43), fixture("long.csv", 1, 8 << 20)):
        for r in range(4):
            for path in (binaries if r % 2 == 0 else binaries[::-1]):
                pager.binary = str(path)
                sample = run(source, lib, unit)
                digest = hashlib.sha256(path.read_bytes()).hexdigest()
                out[digest, source[0].name].append(sample)
                print(json.dumps(dict(sha256=digest, source=source[0].name, run=r, **sample)), file=report)
    for (digest, name), samples in out.items():
        costs = {k:median(s[k] for s in samples) for k in ("cpu", "rss", "footprint")}
        for measure in ("times", "written"):
            values = {case:distribution([n for s in samples for n in s[measure][case]])
                      for case in samples[0][measure]}
            print(json.dumps(dict(sha256=digest, source=name, **costs, **{measure:values})), file=report)


if __name__ == "__main__":
    if not __debug__ or sys.platform != "darwin" or len(sys.argv) < 2:
        raise SystemExit("Supply table-capable executables on macOS with assertions enabled")
    binaries = [Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
    sys.argv[2:] = ["--require-device"]
    with os.fdopen(os.dup(1), "w") as report:
        pager.suite(exercise)
