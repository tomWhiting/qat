"""Time verified public PTY actions on macOS.

python3 -IB research/interactive.py BEFORE [AFTER] > /tmp/interactive.jsonl
Use saved release binaries. Each JSON sample covers one fresh pager session.
"""

import argparse
from collections import defaultdict
import ctypes
import hashlib
import json
import os
from pathlib import Path
import platform
import signal
from statistics import median
import struct
import sys
import tempfile
import termios
import time
import traceback

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
import pager


SIZE = 8 << 20
HEIGHT, WIDTH = 35, 70
RANGE = b"  file  0..%d" % SIZE
NORMAL = b"q quit  n numbers  / find" + RANGE
MATCH = b"q quit  n numbers  match  [] prev/next  byte %d" + RANGE


class Source:
    """Use Python's whole-file byte search and LF counts as the reference."""

    def __init__(self, path, stride):
        self.path = path
        count = SIZE // stride
        markers = {count // 8 + 17: "RUSH", count * 3 // 4 + 37: "ZETA",
                   count * 7 // 8 + 61: "ZETA"}
        with path.open("wb") as out:
            for n in range(1, count + 1):
                row = f"{n:06} {markers.get(n, '')}".encode()
                out.write(row.ljust(stride - 1, b".") + b"\n")
        raw = path.read_bytes()
        assert len(raw) == SIZE
        self.digest = hashlib.sha256(raw).hexdigest()
        self.lines = raw.splitlines()
        self.first = raw.index(b"Z")
        self.second = raw.rindex(b"Z")
        self.reverse = raw.rindex(b"R")
        self.ranks = {at: raw.count(b"\n", 0, at) + 1
                      for at in (self.first, self.second, self.reverse)}
        # Match statuses end exactly at the right margin, including the
        # complete byte and file range. The optional rank cannot split them.
        assert len(MATCH % self.first) == len(MATCH % self.second) == WIDTH

    def body(self, line, numbered, query):
        rows = {}
        for row, text in enumerate(self.lines[line - 1:line + HEIGHT - 2], 1):
            if row == 1 and query:
                assert text.count(query) == 1
                text = text.replace(query, b"\x1b[7m" + query + b"\x1b[27m")
            label = f"{line + row - 1:4} ".encode() if numbered else b""
            rows[row] = label + text
        assert len(rows) == HEIGHT - 1
        return rows


def check(screen, expected):
    for row, text in expected.items():
        assert screen.body[row] == text, (row, text, screen.body[row], screen.pending)


def normal(line):
    return NORMAL + b"  line %d" % line


class Trace:
    def __init__(self, source, trial, action):
        self.source = source
        self.trial = trial
        self.times = defaultdict(list)
        numbered = action in ("jumps", "reverse")
        self.send(b"", normal(1), 1, numbered=numbered)
        self.mark = len(trial.trace)
        termios.tcsetwinsize(1, (HEIGHT, WIDTH))
        self.send(b"", normal(1), 1, numbered=numbered)
        self.origin = 1
        if action == "reverse":
            # Resolve the last page's rank before timing, so its complete
            # status after cancellation is known even on the old release.
            self.origin = len(source.lines) - HEIGHT + 2
            self.send(b"G", normal(self.origin), self.origin, numbered=True)
            self.send(b"n", normal(self.origin), self.origin)
        elif action == "hits":
            self.send(b"/", b"/ ", 1)
            self.send(b"Z\r", MATCH % source.first, source.ranks[source.first], b"Z")
            # The other hit has the same query and styling. Reject it even
            # if its highlight and a valid status arrived together.
            try:
                check(trial.screen, source.body(source.ranks[source.second], False, b"Z"))
            except AssertionError:
                pass
            else:
                raise AssertionError("accepted the wrong source row")

    def send(self, keys, status, line, query=b"", numbered=False, case=None):
        expected = self.source.body(line, numbered, query)
        trial = self.trial
        screen = trial.screen
        previous = screen.body

        def complete():
            # Ignore provisional scans, split status writes and the '?' gutter.
            return (screen.body is not previous and screen.cursor == HEIGHT - 1
                    and screen.pending == status and screen.body[1] == expected[1])

        start = time.monotonic_ns()
        if keys:
            assert os.write(pager.master, keys) == len(keys)
        trial.observe(complete)
        elapsed = (time.monotonic_ns() - start) / 1e6
        check(screen, expected)
        if case:
            self.times[case].append(elapsed)
        if keys:
            assert pager.ENTER not in trial.trace[self.mark:] and pager.LEAVE not in trial.trace[self.mark:]
            del trial.trace[self.mark:]

    def edits(self, backward):
        src = self.source
        if backward:
            prompt, word, at = b"? ", b"RUSH", src.reverse
        else:
            prompt, word, at = b"/ ", b"ZETA", src.first
        self.send(prompt[:1], prompt, self.origin)

        def preview(key, length, case):
            query = word[:length]
            self.send(key, prompt + query + b"  ^N next  ^P prev", src.ranks[at], query, case=case)

        preview(word[:1], 1, "first")
        for _ in range(9):
            for n in (2, 3, 4):
                preview(word[n - 1:n], n, "extend")
            for n in (3, 2, 1):
                preview(b"\x7f", n, "backspace")
        self.send(b"\x1b", normal(self.origin), self.origin, case="cancel")

    def hits(self):
        src = self.source
        for _ in range(4):
            for key, at, direction in [(b"]", src.second, "next"), (b"[", src.first, "previous")]:
                line = src.ranks[at]
                self.send(key, MATCH % at, line, b"Z", case=direction)
                self.send(b"n", MATCH % at, line, b"Z", numbered=True, case="rank")
                self.send(b"n", MATCH % at, line, b"Z", case="hide")

    def jumps(self):
        count = len(self.source.lines)
        for visit in range(3):
            for target, line in [("far", count * 15 // 16 + 23), ("mid", count * 5 // 8 + 13)]:
                case = ("repeat_" if visit else "first_") + target
                self.send(b"%dg" % line, normal(line), line, numbered=True, case=case)


def processes(lib, trial):
    children = (ctypes.c_int * 4)()
    pid = trial.child.pid
    assert lib.proc_listchildpids(pid, children, ctypes.sizeof(children)) == 1 and children[0] > 0
    return pid, children[0]


def usage(lib, pair):
    # Same Darwin rusage_info_v4 fields and tick conversion as runtime.py.
    ticks = rss = footprint = 0
    buf = ctypes.create_string_buffer(512)
    for pid in pair:
        if lib.proc_pid_rusage(pid, 4, buf):
            raise OSError(ctypes.get_errno(), "proc_pid_rusage")
        fields = struct.unpack_from("16x8Q", buf)
        ticks += fields[0] + fields[1]
        rss += fields[6]
        footprint += fields[7]
    return ticks, rss, footprint


def measure(source, action, lib, ms_per_tick):
    numbered = action in ("reverse", "jumps")
    args = ("--number",) if numbered else ()
    with pager.run("--no-config", *args, source.path, height=HEIGHT) as trial:
        trace = Trace(source, trial, action)
        pair = processes(lib, trial)
        before = usage(lib, pair)[0]
        if action == "hits":
            trace.hits()
        elif action == "jumps":
            trace.jumps()
        else:
            trace.edits(action == "reverse")
        after, rss, footprint = usage(lib, pair)
        trial.finish()
    return dict(times_ms=trace.times, cpu_ms=(after - before) * ms_per_tick,
                rss_bytes=rss, footprint_bytes=footprint)


def distribution(values):
    ordered = sorted(values)
    n = len(values)
    return dict(count=n, p50=ordered[(n - 1) // 2], p99=ordered[(99 * n - 1) // 100],
                maximum=ordered[-1])


def benchmark(root, args, report):
    def emit(**data):
        print(json.dumps(data), file=report, flush=True)

    for path in ("/dev/tty", os.ttyname(1)):
        os.close(os.open(path, os.O_RDWR | os.O_NONBLOCK | os.O_NOCTTY))
    lib = ctypes.CDLL(None, use_errno=True)
    timebase = (ctypes.c_uint32 * 2)()
    assert lib.mach_timebase_info(timebase) == 0
    ms_per_tick = timebase[0] / timebase[1] / 1e6
    sources = [Source(root / f"rows-{stride}.txt", stride) for stride in (64, 16)]
    binaries = [path.resolve(strict=True) for path in args.binaries]
    emit(os=platform.release(), arch=platform.machine(), python=platform.python_version(),
         rounds=args.rounds, load=os.getloadavg(), rows=HEIGHT, cols=WIDTH,
         inputs={s.path.name: s.digest for s in sources},
         binaries=[dict(sha256=hashlib.sha256(p.read_bytes()).hexdigest(),
                        size=p.stat().st_size) for p in binaries])
    records = defaultdict(list)
    for run in range(args.rounds):
        order = list(range(len(binaries)))
        for source in sources:
            for action in ("forward", "reverse", "hits", "jumps"):
                for index in order[::-1] if run % 2 else order:
                    pager.binary = str(binaries[index])
                    sample = measure(source, action, lib, ms_per_tick)
                    records[index, source.path.name, action].append(sample)
                    emit(binary=index, run=run + 1, source=source.path.name, action=action, **sample)
    for (index, name, action), samples in records.items():
        latency = {case: distribution([t for s in samples for t in s["times_ms"][case]])
                   for case in samples[0]["times_ms"]}
        costs = {field: median(s[field] for s in samples)
                 for field in ("cpu_ms", "rss_bytes", "footprint_bytes")}
        emit(binary=index, source=name, action=action, latency_ms=latency, medians=costs)


if __name__ == "__main__":
    if not __debug__ or sys.platform != "darwin":
        raise SystemExit("Use macOS and enable assertions")
    pager.ensure_nonleader()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binaries", nargs="+", type=Path)
    parser.add_argument("--rounds", type=int, default=4)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    with os.fdopen(os.dup(1), "w") as output, os.fdopen(os.dup(2), "w") as errors:
        pager.master, slave = os.openpty()
        os.login_tty(slave)
        signal.signal(signal.SIGTTOU, signal.SIG_IGN)
        try:
            with tempfile.TemporaryDirectory() as directory:
                benchmark(Path(directory), args, output)
        except Exception:
            traceback.print_exc(file=errors)
            sys.exit(1)
