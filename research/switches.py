"""R70 file switching on macOS. Pass one or more release binaries to compare."""
import ctypes
import hashlib
import json
import os
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from interactive import distribution, pager, processes, usage


def measure(paths, lib, ms_per_tick):
    with pager.run("--no-config", *paths, height=35) as trial:
        first = trial.frame(height=35)
        assert paths[0].name.encode() in first[1]
        for row in range(2, 35):
            assert pager.CSI.sub(b"", first[row]) == b"file00-line%04d" % (row - 1)
        last = {i: b"file15-line%04d" % (4096 - 34 + i) for i in range(1, 35)}
        pair = processes(lib, trial)
        before, _, opened = usage(lib, pair)
        elapsed = []
        written = 0
        for _ in range(2048):
            for key, expected in [(b"G", last), (b"g", first)]:
                start = len(trial.trace)
                then = time.monotonic_ns()
                frame = trial.frame(key, height=35)
                elapsed.append((time.monotonic_ns() - then) / 1e6)
                assert frame == expected, (key, frame, expected)
                assert pager.ENTER not in trial.trace[start:] and pager.LEAVE not in trial.trace[start:]
                written += len(trial.trace) - start
                del trial.trace[start:]
        after, rss, closed = usage(lib, pair)
        trial.finish()
    return dict(open_bytes=opened, final_bytes=closed, rss_bytes=rss, pty_bytes=written,
                cpu_ms=(after - before) * ms_per_tick, switch_ms=distribution(elapsed))


def exercise():
    lib = ctypes.CDLL(None, use_errno=True)
    scale = (ctypes.c_uint32 * 2)()
    assert lib.mach_timebase_info(scale) == 0
    paths = [Path(f"doc-{i:02}.txt") for i in range(16)]
    for i, path in enumerate(paths):
        path.write_bytes(b"".join(b"file%02d-line%04d\n" % (i, j) for j in range(1, 4097)))
    builds = [hashlib.sha256(path.read_bytes()).hexdigest() for path in binaries]
    print(json.dumps(dict(load=os.getloadavg(), builds=builds)), file=report, flush=True)
    for cycle in range(3):
        for step in range(len(binaries)):
            index = (cycle + step) % len(binaries)
            pager.binary = str(binaries[index])
            sample = measure(paths, lib, scale[0] / scale[1] / 1e6)
            print(json.dumps(dict(build=index, cycle=cycle, **sample)), file=report, flush=True)


if __name__ == "__main__":
    if sys.platform != "darwin" or len(sys.argv) < 2:
        raise SystemExit(__doc__)
    pager.ensure_nonleader()
    binaries = [Path(p).resolve(strict=True) for p in sys.argv[1:]]
    sys.argv[2:] = ["--require-device"]
    with os.fdopen(os.dup(1), "w") as report:
        pager.suite(exercise)
