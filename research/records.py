"""Compare public PTY actions on an existing large JSONL file (macOS).

python3 -IB research/records.py BEFORE AFTER FILE
No file contents, names or PTY traces enter the report. The record count
and last start are independently established before measuring warm reads.
"""
import ctypes
import json
import os
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from interactive import pager, processes, usage

HEIGHT = 35


def reference():
    total = count = last = 0
    suffix = b""
    with path.open("rb") as source:
        while block := source.read(4 << 20):
            data = suffix + block
            suffix = data[-1:]
            data = data[:-1]
            if (i := data.rfind(b"\n")) >= 0:
                last = total + i + 1
            total += len(data)
            count += data.count(b"\n")
    assert total+1 == path.stat().st_size
    return count+1, last


def measure(binary, table, lib, unit, count, last):
    pager.binary = str(binary)
    flags = ["--table=jsonl"] if table else []
    stamp = time.monotonic_ns()
    with pager.run("--no-config", "--paging=always", *flags, path, height=HEIGHT) as trial:
        def frame(key, marker):
            body = trial.frame(key, height=HEIGHT, marker=marker)
            if table and b"scanning" in trial.screen.pending:
                trial.observe(lambda: b"  t source" in trial.screen.pending and
                              b"scanning" not in trial.screen.pending)
                body = trial.screen.body
            end = time.monotonic_ns()
            assert any(body.values())
            return end

        result = {}
        opened = frame(b"", b"  t source" if table else b"  line 1")
        result["open_ms"] = (opened-stamp)/1e6
        pair = processes(lib, trial)
        before = usage(lib, pair)[0]
        stamp = time.monotonic_ns()
        end = frame(b"G", b"JSONL byte %d col" % last if table else
                    b"find  file  0..%d" % path.stat().st_size)
        result["end_ms"] = (end-stamp)/1e6
        ticks, rss, footprint = usage(lib, pair)
        result.update(end_cpu_ms=(ticks-before)*unit, rss=rss, footprint=footprint)
        if table:
            stamp = time.monotonic_ns()
            frame(b"n", b"JSONL byte %d" % last)
            expected = b"%d " % count
            trial.observe(lambda: pager.CSI.sub(b"", trial.screen.body[3]).startswith(expected))
            elapsed = time.monotonic_ns()-stamp
            final, rss, footprint = usage(lib, pair)
            result.update(rank_ms=elapsed/1e6, rank_cpu_ms=(final-ticks)*unit,
                          rank_rss=rss, rank_footprint=footprint)
        trial.finish()
        return result


def exercise():
    phase = "reference"
    try:
        lib = ctypes.CDLL(None, use_errno=True)
        base = (ctypes.c_uint32 * 2)()
        assert lib.mach_timebase_info(base) == 0
        unit = base[0] / base[1] / 1e6
        initial = path.stat()
        count, last = reference()
        cases = [("before", before, False), ("after", after, False), ("table", after, True)]
        if os.environ.get("QAT_PAIR_TABLE"):
            cases = [("old_table", before, True), ("table", after, True)]
        for i in range(int(os.environ.get("QAT_ROUNDS", "3"))):
            for phase, binary, table in (cases if i%2 == 0 else reversed(cases)):
                result = measure(binary, table, lib, unit, count, last)
                print(json.dumps(dict(case=phase, run=i, size=initial.st_size, lines=count,
                                      **result)), file=report, flush=True)
        final = path.stat()
        assert (initial.st_ino,initial.st_size,initial.st_mtime_ns) == (
            final.st_ino,final.st_size,final.st_mtime_ns)
    except Exception as exc:
        raise RuntimeError((phase, type(exc).__name__)) from None


if __name__ == "__main__":
    if not __debug__ or sys.platform != "darwin" or len(sys.argv) != 4:
        raise SystemExit(__doc__)
    before, after, path = [Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
    sys.argv[2:] = ["--require-device"]
    with os.fdopen(os.dup(1), "w") as report:
        pager.suite(exercise)
