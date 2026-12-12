"""R13. Sample both processes on macOS. Write JSON lines to the original stdout.

Pass --pages before the binaries to isolate 12 alternating page traces.
"""

import ctypes
import gzip
import hashlib
import json
import os
from pathlib import Path
import platform
import select
import signal
from statistics import median
import struct
import subprocess
import sys
import tempfile
import time
import traceback

if not __debug__ or sys.platform != "darwin" or len(sys.argv) < 2:
    raise SystemExit("Run on macOS with assertions enabled and one or more qat binaries")

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
import pager

pager.ensure_nonleader()

PAGES_ONLY = sys.argv[1] == "--pages"
if PAGES_ONLY:
    del sys.argv[1]
    if len(sys.argv) < 2:
        raise SystemExit("Supply a binary after --pages")

HEIGHT = 35
ROW_KEYS = b"j" * 30 + b"k" * 30
PIPE = b"fn data() {}\n" * 100
lib = ctypes.CDLL(None, use_errno=True)
timebase = (ctypes.c_uint32 * 2)()
if lib.mach_timebase_info(timebase) != 0:
    raise RuntimeError("mach_timebase_info failed")
MS_PER_TICK = timebase[0] / timebase[1] / 1e6


def counters(pid):
    # Darwin sys/resource.h (rusage_info_v4) and sys/proc_info.h (proc_taskinfo).
    buf = ctypes.create_string_buffer(512)
    if lib.proc_pid_rusage(pid, 4, buf):
        raise OSError(ctypes.get_errno(), "proc_pid_rusage")
    usage = struct.unpack_from("16x35Q", buf)
    if lib.proc_pidinfo(pid, 4, 0, buf, 96) != 96:
        raise OSError(ctypes.get_errno(), "PROC_PIDTASKINFO")
    task = struct.unpack_from("6Q12i", buf)
    return dict(ticks=usage[0] + usage[1], rss=usage[6], footprint=usage[7],
                syscalls=task[13], switches=task[14], threads=task[15])


def processes(trial):
    owner = trial.child.pid
    children = (ctypes.c_int * 4)()
    count = lib.proc_listchildpids(owner, children, ctypes.sizeof(children))
    if count != 1 or children[0] <= 0:
        raise RuntimeError(f"expected one renderer, found {count}")
    return owner, children[0]


def sample(pair, action):
    before = list(map(counters, pair))
    start = time.monotonic()
    action()
    after = list(map(counters, pair))
    wall_ms = (time.monotonic() - start) * 1000
    result = {}
    for name, a, b in zip(("owner", "renderer"), before, after):
        result[name] = dict(cpu_ms=(b["ticks"] - a["ticks"]) * MS_PER_TICK,
                            rss_bytes=b["rss"], footprint_bytes=b["footprint"],
                            syscalls=b["syscalls"] - a["syscalls"],
                            switches=b["switches"] - a["switches"], threads=b["threads"])
    cpu_ms = result["owner"]["cpu_ms"] + result["renderer"]["cpu_ms"]
    return dict(wall_ms=wall_ms, cpu_ms=cpu_ms, one_core_pct=100 * cpu_ms / wall_ms,
                footprint_mib=sum(b["footprint"] for b in after) / 2**20,
                rss_mib=sum(b["rss"] for b in after) / 2**20, **result)


def idle(trial, seconds):
    if select.select([trial.output], [], [], seconds)[0]:
        raise RuntimeError("unexpected terminal output during idle sample")


def scroll(trial, first, keys, rate=0):
    start = time.monotonic()
    mark = len(trial.trace)
    for i, key in enumerate(keys):
        if rate:
            time.sleep(max(0, start + i / rate - time.monotonic()))
        frame = trial.frame(bytes([key]), HEIGHT)
        assert pager.ENTER not in trial.trace[mark:] and pager.LEAVE not in trial.trace[mark:]
        del trial.trace[mark:]  # Keep the measured trace bounded across 1,000 frames.
    if rate:
        time.sleep(max(0, start + len(keys) / rate - time.monotonic()))
    assert frame == first, "original styled page was not restored"


def document(path, settings):
    with pager.run(path, height=HEIGHT, settings=settings) as trial:
        first = trial.frame(height=HEIGHT)
        assert len(first) == HEIGHT - 1 and b"38;2;" in first[1]
        pair = processes(trial)
        results = {}
        if not PAGES_ONLY:
            results["idle"] = sample(pair, lambda: idle(trial, 2))
            results["rows"] = sample(pair, lambda: scroll(trial, first, ROW_KEYS, 30))
        results["pages"] = sample(pair, lambda: scroll(trial, first, b"    bbbb" * 125))
        trial.finish()
    return results


def row_output(path, settings):
    # Measure whole sessions separately from the CPU trace. A PTY read
    # can stop midway through the status line, even after a frame is visible.
    def capture(keys):
        with pager.run(path, height=HEIGHT, settings=settings) as trial:
            first = frame = trial.frame(height=HEIGHT)
            for key in keys:
                frame = trial.frame(bytes([key]), HEIGHT)
            assert first == frame, "row trace did not restore the initial page"
            trial.finish()
            return len(trial.trace)

    extra = capture(ROW_KEYS) - capture(b"")
    assert extra > 0
    return dict(pty_bytes=extra, bytes_per_key=extra / len(ROW_KEYS))


def live(settings):
    with pager.run("--paging=always", "-lrs", height=HEIGHT, pipe=True, settings=settings) as trial:
        trial.frame(height=HEIGHT)
        assert trial.child.stdin.write(PIPE) == len(PIPE)
        trial.observe(lambda: b"0..1300" in trial.trace)
        result = sample(processes(trial), lambda: idle(trial, 1))
        trial.finish()
    return result


def copy(path):
    start = time.monotonic_ns()
    with subprocess.Popen([pager.binary, path], stdout=subprocess.DEVNULL) as child:
        _, status, usage = os.wait4(child.pid, 0)
        wall_ms = (time.monotonic_ns() - start) / 1e6
        child.returncode = os.waitstatus_to_exitcode(status)
        assert child.returncode == 0, child.returncode
    cpu_ms = (usage.ru_utime + usage.ru_stime) * 1000
    return dict(wall_ms=wall_ms, cpu_ms=cpu_ms, one_core_pct=100 * cpu_ms / wall_ms,
                peak_rss_mib=usage.ru_maxrss / 2**20)


def corpus(root):
    config = root / ".config/qat/config"
    config.parent.mkdir(parents=True)
    config.write_text("# Paging modes are auto, always and never.\npaging = auto\ntoggle_numbers = n\n")
    small, large = root / "main.rs", root / "large.rs"
    small.write_bytes(gzip.decompress((ROOT / "research/fixtures/r13-main.rs.gz").read_bytes()))
    block = b"fn example() { let sample = 42; }\n" * 32768
    with large.open("wb") as out:
        for _ in range(64):
            out.write(block)
    hashes = {}
    for path in (small, large):
        with path.open("rb") as source:
            hashes[path.name] = hashlib.file_digest(source, "sha256").hexdigest()
    assert hashes["main.rs"] == "978b1d35554274afe80bbea269c9106d29f3462caae3ae86ccc1fce69a5d79b0"
    assert hashes["large.rs"] == "80a04795d4b0ef3e69c4ac6e297e7a27c445806e0d8395039c4785e3968abc4b"
    hashes["pipe"] = hashlib.sha256(PIPE).hexdigest()
    return small, large, hashes


def benchmark(root, report):
    # A denied open would benchmark a different terminal path.
    for path in ("/dev/tty", os.ttyname(1)):
        os.close(os.open(path, os.O_RDWR | os.O_NONBLOCK | os.O_NOCTTY))
    small, large, hashes = corpus(root)
    settings = {"HOME": str(root)}
    binaries = [Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
    records = [{} for _ in binaries]

    def emit(**fields):
        print(json.dumps(fields), file=report, flush=True)

    emit(experiment="R13", os=platform.release(), arch=platform.machine(),
         python=platform.python_version(), inputs=hashes, load=os.getloadavg(),
         binaries=[dict(sha256=hashlib.sha256(p.read_bytes()).hexdigest(),
                        size=p.stat().st_size) for p in binaries])
    for run in range(12 if PAGES_ONLY else 3):
        order = list(range(len(binaries)))
        for index in order[::-1] if run % 2 else order:
            pager.binary = str(binaries[index])

            def record(case, result):
                records[index].setdefault(case, []).append(result)
                emit(binary=index, run=run + 1, case=case, sample=result)

            for path in (small, large):
                for name, result in document(path, settings).items():
                    record(f"{path.name}/{name}", result)
            if PAGES_ONLY:
                continue
            record("pipe/idle", live(settings))
            for _ in range(3):
                record("copy", copy(large))
            for path in (small, large):
                record(f"{path.name}/output", row_output(path, settings))
    for index, cases in enumerate(records):
        for case, samples in cases.items():
            summary = {k: median(row[k] for row in samples)
                       for k, v in samples[0].items() if isinstance(v, (float, int))}
            emit(binary=index, case=case, count=len(samples), medians=summary)


with os.fdopen(os.dup(1), "w") as output, os.fdopen(os.dup(2), "w") as errors:
    pager.master, slave = os.openpty()
    os.login_tty(slave)
    signal.signal(signal.SIGTTOU, signal.SIG_IGN)
    try:
        with tempfile.TemporaryDirectory() as directory:
            benchmark(Path(directory), output)
    except Exception:
        traceback.print_exc(file=errors)
        sys.exit(1)
