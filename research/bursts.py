"""R69. Alternating macOS PTY trials for single keys, queued reversals and open files."""
import ctypes
import hashlib
import json
import math
import os
from pathlib import Path
import statistics
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from interactive import HEIGHT, Source, Trace, check, normal, pager, processes, usage

lib = ctypes.CDLL(None, use_errno=True)
scale = (ctypes.c_uint32 * 2)()
assert lib.mach_timebase_info(scale) == 0
ms_tick = scale[0] / scale[1] / 1e6


class CountFrames(pager.Screen):
    frames = 0

    def control(self, seq):
        super().control(seq)
        if seq == b"\x1b[%d;1H" % HEIGHT:
            self.frames += 1


def trial(source):
    start = time.monotonic_ns()
    with pager.run("--no-config", source.path, height=HEIGHT) as session:
        screen = session.screen = CountFrames()
        screen.resize(HEIGHT)
        session.observe(lambda: screen.pending == normal(1))
        first = (time.monotonic_ns() - start) / 1e6
        check(screen, source.body(1, False, b""))
        session.finish()
    result = dict(first_ms=first)
    with pager.run("--no-config", source.path, height=HEIGHT) as session:
        screen = session.screen = CountFrames()
        screen.resize(HEIGHT)
        trace = Trace(source, session, "single")
        pair = processes(lib, session)
        numbered = False
        for mode in ("single", "burst", "arrows"):
            frames = screen.frames
            before = usage(lib, pair)[0]
            for i in range(40):
                if mode == "single":
                    line, keys = (2, b"j") if i % 2 == 0 else (1, b"k")
                else:
                    # Only the final toggle can satisfy both the expected
                    # row AND gutter. Send the entire burst in one write.
                    down, up = (b"j", b"k") if mode == "burst" else (b"\x1b[B", b"\x1b[A")
                    line, keys = 1, down * 32 + up * 32 + b"n"
                    numbered = not numbered
                trace.send(keys, normal(line), line, numbered=numbered, case=mode)
            after = usage(lib, pair)[0]
            result[mode] = dict(ms=trace.times[mode], frames=screen.frames-frames,
                                cpu_ms=(after-before)*ms_tick)
        session.finish()
    with pager.run("--no-config", *([source.path] * 16), height=HEIGHT) as session:
        page = session.frame(height=HEIGHT)
        assert source.lines[0] in page[2]
        result["files_kib"] = usage(lib, processes(lib, session))[2] / 1024
        session.finish()
    return result


def exercise():
    source = Source(Path("data.txt"), 64)
    runs = [[] for _ in binaries]
    print(json.dumps(dict(load=os.getloadavg(), input=source.digest,
                          builds=[hashlib.sha256(b.read_bytes()).hexdigest() for b in binaries])),
          file=report, flush=True)
    for run in range(4):
        for i in ([0, 1] if run % 2 == 0 else [1, 0]):
            pager.binary = str(binaries[i])
            result = trial(source)
            runs[i].append(result)
            print(json.dumps(dict(binary=i, round=run, sample=result)), file=report, flush=True)
    for i, samples in enumerate(runs):
        for mode in ("single", "burst", "arrows"):
            ms = sorted(t for r in samples for t in r[mode]["ms"])
            print(json.dumps(dict(binary=i, mode=mode, n=len(ms), median=statistics.median(ms),
                                  p95=ms[math.ceil(len(ms)*.95)-1], p99=ms[math.ceil(len(ms)*.99)-1],
                                  worst=ms[-1], frames=sum(r[mode]["frames"] for r in samples),
                                  cpu_ms=sum(r[mode]["cpu_ms"] for r in samples),
                                  first_ms=[r["first_ms"] for r in samples],
                                  files_kib=[r["files_kib"] for r in samples])), file=report)


if __name__ == "__main__":
    pager.ensure_nonleader()
    if len(sys.argv) != 3 or sys.platform != "darwin":
        raise SystemExit("python3 -IB research/bursts.py BEFORE AFTER on macOS")
    binaries = [Path(p).resolve(strict=True) for p in sys.argv[1:]]
    sys.argv[2] = "--require-device"
    with os.fdopen(os.dup(1), "w") as report:
        pager.suite(exercise)
