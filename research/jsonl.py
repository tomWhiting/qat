"""Time first display and a cold G on valid JSONL via the release executable.

python3 -IB research/jsonl.py BEFORE [AFTER] > /tmp/jsonl.jsonl
Set QAT_MIB to change the prefix size, QAT_ROUNDS for alternating pairs.
"""
import ctypes
import hashlib
import json
import os
from pathlib import Path
import select
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from interactive import pager, processes, usage

HEIGHT = 35
MIB = int(os.environ.get("QAT_MIB", "256"))
ROUNDS = int(os.environ.get("QAT_ROUNDS", "3"))


def record(n):
    return b'{"event":"write","id":%d,"ok":true}' % n


def build(path, giant):
    # Exact MiB prefix, followed by 34 distinct whole records and no final LF.
    # The long string spans many read windows, with no escapes or newlines.
    with path.open("wb") as out:
        if giant:
            start = b'{"huge":"'
            end = b'"}\n'
            out.write(start)
            for _ in range(MIB - 1):
                out.write(b"x" * (1 << 20))
            out.write(b"x" * ((1 << 20) - len(start) - len(end)) + end)
        else:
            block = (record(10000000).ljust(63) + b"\n") * 16384
            assert len(block) == 1 << 20
            for _ in range(MIB):
                out.write(block)
        assert out.tell() == MIB << 20
        out.write(b"\n".join(record(20000000 + i) for i in range(HEIGHT - 1)))


def measure(path, giant, lib, unit):
    start = time.monotonic_ns()
    with pager.run("--no-config", path, height=HEIGHT) as trial:
        first = trial.frame(height=HEIGHT, marker=b"  line 1")
        opening = (time.monotonic_ns()-start)/1e6
        assert b"38;2;" in first[1]
        assert pager.CSI.sub(b"", first[1]).startswith(b'{"huge":"' if giant else record(10000000))
        pair = processes(lib, trial)
        before = usage(lib, pair)[0]
        prefixes = (b"q quit  n numbers  / find  ",
                    b"q quit  p pretty  t table  n numbers  / find  ")
        status = b"file  0..%d" % path.stat().st_size
        settled = {p + status for p in prefixes}
        valid = settled | {p + b"styling  " + status for p in prefixes}
        expected = [record(20000000 + i) for i in range(HEIGHT-1)]
        screen = trial.screen
        stamp = time.monotonic_ns()
        os.write(pager.master, b"G")
        provisional = None
        while True:
            # A read may contain several frames, or only part of a status.
            left = 60 - (time.monotonic_ns() - stamp) / 1e9
            if left <= 0 or not select.select([trial.output], [], [], left)[0]:
                raise TimeoutError((path, screen.pending, screen.body.get(1)))
            chunk = os.read(trial.output, 8192)
            assert chunk and trial.child.poll() is None
            trial.trace.extend(chunk)
            assert len(trial.trace) < 1 << 20
            screen.feed(chunk)
            if screen.pending not in valid:
                continue
            elapsed = (time.monotonic_ns() - stamp) / 1e6
            assert [pager.CSI.sub(b"", row) for row in screen.body.values()] == expected
            if screen.pending in settled:
                assert all(b"38;2;" in row for row in screen.body.values())
                break
            provisional = elapsed
        ticks, rss, footprint = usage(lib, pair)
        trial.finish()
    return dict(open_ms=opening, plain_ms=provisional, settled_ms=elapsed,
                cpu_ms=(ticks-before)*unit, rss=rss, footprint=footprint)


def exercise():
    lib = ctypes.CDLL(None, use_errno=True)
    base = (ctypes.c_uint32 * 2)()
    assert lib.mach_timebase_info(base) == 0
    unit = base[0] / base[1] / 1e6
    for giant in (False, True):
        path = Path("huge.jsonl" if giant else "events.jsonl")
        build(path, giant)
        with path.open("rb") as source:
            digest = hashlib.file_digest(source, "sha256").hexdigest()
        for r in range(ROUNDS):
            for binary in (binaries if r % 2 == 0 else binaries[::-1]):
                pager.binary = str(binary)
                sample = measure(path, giant, lib, unit)
                print(json.dumps(dict(exe=hashlib.sha256(binary.read_bytes()).hexdigest(),
                                      mib=MIB, file=path.name, digest=digest, run=r,
                                      **sample)), file=report, flush=True)
        path.unlink()


if __name__ == "__main__":
    if not __debug__ or sys.platform != "darwin" or len(sys.argv) < 2 or min(MIB, ROUNDS) < 1:
        raise SystemExit(__doc__)
    binaries = [Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
    sys.argv[2:] = ["--require-device"]
    with os.fdopen(os.dup(1), "w") as report:
        pager.suite(exercise)
