"""R12. Compare foreground page latency and exact terminal rows on return."""

import ctypes
import os
from pathlib import Path
import signal
import statistics
import struct
import sys
import tempfile
import time
import traceback

if not __debug__ or sys.platform != "darwin" or len(sys.argv) < 2:
    raise SystemExit("Run on macOS with assertions enabled and one or more qat binaries")

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
import pager

pager.ensure_nonleader()

libproc = ctypes.CDLL("/usr/lib/libproc.dylib", use_errno=True)


def rss(pid):
    # PROC_PIDTASKINFO, struct proc_taskinfo in Darwin sys/proc_info.h.
    buf = ctypes.create_string_buffer(96)
    if libproc.proc_pidinfo(pid, 4, 0, buf, 96) != 96:
        raise OSError(ctypes.get_errno(), "proc_pidinfo")
    return struct.unpack("6Q12i", buf)[1]


def measure(binary, path, start):
    pager.binary = str(Path(binary).resolve(strict=True))
    with pager.run(path, height=35) as trial:
        trial.frame(height=35)
        first = trial.frame(f"{start}g".encode(), 35)
        pager.check_line(first[1], start, False)
        assert b"38;2;" in first[1]
        times = []
        matched = 0
        for _ in range(5):
            for key in [b" "] * 4 + [b"b"] * 4:
                now = time.monotonic_ns()
                frame = trial.frame(key, 35)
                times.append((time.monotonic_ns() - now) / 1000)
            matched += int(frame == first)
        memory = rss(trial.child.pid)
        trial.finish()
    return (f"{binary} line={start} identical={matched}/5 "
            f"median={statistics.median(times):.0f}us max={max(times):.0f}us "
            f"owner_rss={memory}\n")


report = os.dup(2)
pager.master, slave = os.openpty()
os.login_tty(slave)
signal.signal(signal.SIGTTOU, signal.SIG_IGN)
try:
    with tempfile.TemporaryDirectory() as work:
        path = Path(work) / "long.rs"
        path.write_text("".join(f"fn row_{n}() {{}}\n" for n in range(1, 105001)))
        for line in (35, 5000, 100000):
            for executable in sys.argv[1:]:
                os.write(report, measure(executable, path, line).encode())
except Exception:
    os.write(report, traceback.format_exc().encode())
    sys.exit(1)
