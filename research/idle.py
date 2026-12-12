"""R11. Measure the macOS foreground owner's work after its first frame."""

import ctypes
import os
from pathlib import Path
import select
import signal
import struct
import sys
import time
import traceback

if not __debug__ or sys.platform != "darwin" or len(sys.argv) < 2:
    raise SystemExit("Run on macOS with assertions enabled and one or more qat binaries")

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
import pager

pager.ensure_nonleader()

libproc = ctypes.CDLL("/usr/lib/libproc.dylib", use_errno=True)


def sample(pid):
    # PROC_PIDTASKINFO, struct proc_taskinfo in Darwin sys/proc_info.h.
    layout = struct.Struct("6Q12i")
    buf = ctypes.create_string_buffer(layout.size)
    if libproc.proc_pidinfo(pid, 4, 0, buf, layout.size) != layout.size:
        raise OSError(ctypes.get_errno(), "proc_pidinfo")
    fields = layout.unpack(buf)
    return fields[13], fields[14], fields[1]


def measure(binary):
    pager.binary = str(Path(binary).resolve(strict=True))
    with pager.run("src/main.rs") as trial:
        trial.frame()
        pid = trial.child.pid
        calls, switches, _ = sample(pid)
        start = time.monotonic()
        assert not select.select([trial.output], [], [], 2)[0], "output while idle"
        elapsed = time.monotonic() - start
        after, changed, rss = sample(pid)
        trial.finish()
    return (f"{binary} idle {elapsed:.3f}s unix_calls={after - calls} "
            f"switches={changed - switches} owner_rss={rss}\n")


report = os.dup(2)
pager.master, slave = os.openpty()
os.login_tty(slave)
signal.signal(signal.SIGTTOU, signal.SIG_IGN)
try:
    for executable in sys.argv[1:]:
        os.write(report, measure(executable).encode())
except Exception:
    os.write(report, traceback.format_exc().encode())
    sys.exit(1)
