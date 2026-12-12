"""Replay rapid arrow sequences through a long record on macOS.

python3 -IB research/record_scroll.py BINARY FILE
Set QAT_MIN_BYTES to choose the record size threshold (default 512 KiB).
Read only. Emit aggregate counters. Never print traces, names or inputs.
"""
from collections import deque
import ctypes
import json
import os
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from interactive import pager, processes, usage

HEIGHT = 9
STEPS = 224


class Frames(pager.Screen):
    count = 0
    bare = 0

    def control(self, seq):
        before = self.body
        super().control(seq)
        if self.body is not before:
            self.count += 1
            if any(pager.CSI.sub(b"", row).strip() and b"38;2;" not in row
                   for row in self.body.values()):
                self.bare += 1


def reference():
    # Choose an interior record and establish two table anchors by LF.
    threshold = int(os.environ.get("QAT_MIN_BYTES", 512 * 1024))
    with path.open("rb") as stream:
        preceding = deque(maxlen=HEIGHT-3)
        for number, data in enumerate(stream, 1):
            if len(preceding) == preceding.maxlen and len(data) >= threshold:
                start = stream.tell() - len(data)
                for _ in range(2):
                    assert stream.readline()
                end = stream.tell()
                assert stream.readline()
                return number, start, end, len(data), preceding[0]
            preceding.append(stream.tell() - len(data))
    raise ValueError()


def exercise():
    phase = "reference"
    try:
        initial = path.stat()
        number, start, end, size, prior = reference()
        lib = ctypes.CDLL(None, use_errno=True)
        base = (ctypes.c_uint32 * 2)()
        assert lib.mach_timebase_info(base) == 0
        unit = base[0] / base[1] / 1e6
        jump = b"%dg" % number
        for mode in ("source", "pretty", "table"):
            phase = mode + " open"
            flags = ["--table=jsonl"] if mode == "table" else []
            with pager.run("--no-config", "--paging=always", *flags, path, height=HEIGHT) as trial:
                screen = trial.screen = Frames()
                trial.frame(height=HEIGHT)
                if mode == "pretty":
                    trial.frame(b"p", HEIGHT, b"p source")
                phase = mode + " jump"
                marker = b"line %d" % number
                pair = processes(lib, trial)
                if mode == "table":
                    # Start the scan and input burst together, while the
                    # expensive row lies just ahead of the selected record.
                    trial.frame(b"%dg" % (number-(HEIGHT-3)), HEIGHT, b"JSONL byte %d col" % prior)
                else:
                    initial_body = trial.frame(jump, HEIGHT, marker)
                    steps = STEPS
                screen.count = screen.bare = 0
                offset = len(trial.trace)
                ticks = usage(lib, pair)[0]
                stamp = time.monotonic_ns()
                for arrow, target in ((b"B", end), (b"A", start)):
                    phase = mode + (" down" if arrow == b"B" else " up")
                    if mode == "table":
                        steps = HEIGHT if arrow == b"B" else 3
                        trial.frame((b"\x1b[" + arrow)*steps, HEIGHT, b"JSONL byte %d col" % target)
                        assert b"q quit  p pretty" not in trial.trace[offset:]
                    else:
                        expected = screen.count + steps
                        os.write(pager.master, (b"\x1b[" + arrow)*steps)
                        trial.observe(lambda: screen.count >= expected and marker in screen.pending)
                        assert screen.count == expected
                        assert (screen.body == initial_body) == (arrow == b"A")
                elapsed = (time.monotonic_ns() - stamp)/1e6
                if mode != "table":
                    assert screen.bare == 0
                assert b"styling" not in trial.trace[offset:]
                final_ticks, rss, footprint = usage(lib, pair)
                trial.finish()
                print(json.dumps(dict(mode=mode, record_bytes=size, frames=screen.count,
                                      bare_frames=None if mode == "table" else screen.bare,
                                      ms=elapsed, cpu_ms=(final_ticks-ticks)*unit, rss=rss,
                                      footprint=footprint)), file=report, flush=True)
        final = path.stat()
        assert (initial.st_ino, initial.st_size, initial.st_mtime_ns) == (
            final.st_ino, final.st_size, final.st_mtime_ns)
    except Exception as exc:
        raise RuntimeError((phase, type(exc).__name__)) from None


if __name__ == "__main__":
    if not __debug__ or sys.platform != "darwin" or len(sys.argv) != 3:
        raise SystemExit(__doc__)
    path = Path(sys.argv[2]).absolute()
    sys.argv[2:] = ["--require-device"]
    with os.fdopen(os.dup(1), "w") as report:
        pager.suite(exercise)
