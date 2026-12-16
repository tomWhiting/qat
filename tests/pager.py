"""Private controlling-terminal tests for the shipped executable. Python 3.11+."""
from contextlib import contextmanager
import os
from pathlib import Path
import re
import select
import signal
import subprocess
import sys
import tempfile
import termios
import time
import traceback

ENTER, LEAVE = b"\x1b[?1049h", b"\x1b[?1049l"
CSI = re.compile(rb"\x1b\[[0-?]*[ -/]*[@-~]")
# SGR is part of the row payload. Every other CSI delimits a write.
CONTROL = re.compile(rb"\x1b\[[0-?]*[ -/]*(?!m)[@-~]")
POSITION = re.compile(rb"\x1b\[(\d+);1H")
FOUR = b"one\ntwo\nthree\nfour\n"


def foreground():
    # This hook runs before exec in a single-threaded private session.
    os.setpgid(0, 0)
    os.tcsetpgrp(0 if os.isatty(0) else 1, os.getpgrp())
    signal.signal(signal.SIGTTOU, signal.SIG_DFL)


def check_line(row, number, numbered):
    text = CSI.sub(b"", row).strip()
    label, sep, _ = text.partition(f"fn row_{number}()".encode())
    assert sep, text
    assert re.findall(rb"\d+", label) == ([str(number).encode()] if numbered else []), text
    assert not label or numbered, text


class Screen:
    """Alternate-buffer model for whole-row paints at column one.

    Retain exact SGR bytes, including resets. Payloads are pre-wrapped.
    The stale-tail fixtures use ASCII so one byte occupies one cell.
    """
    def __init__(self):
        self.rows = []
        self.active = False
        self.cursor = 0
        self.pending = b""
        self.body = {}

    def resize(self, height):
        if height == len(self.rows):
            return
        # Preserve old cells, including the status row when growing taller.
        self.rows = self.rows[:height] + [b""] * max(0, height - len(self.rows))
        self.cursor = min(self.cursor, height - 1)

    def feed(self, chunk):
        # A PTY read can split a CSI or an SGR. Commit a row only at the
        # following control. State is independent of the retained trace.
        data = self.pending + chunk
        start = 0
        for match in CONTROL.finditer(data):
            if self.active and match.start() > start:
                text = data[start:match.start()]
                old = self.rows[self.cursor]
                if old:
                    # Shorter writes leave an old tail unless the row was
                    # erased. A stale tail must remain visible to the oracle.
                    text += CSI.sub(b"", old)[len(CSI.sub(b"", text)):]
                self.rows[self.cursor] = text
            self.control(match.group())
            start = match.end()
        self.pending = data[start:]

    def control(self, seq):
        if seq == ENTER:
            self.active = True
            self.cursor = 0
            self.rows[:] = [b""] * len(self.rows)
        elif seq == LEAVE:
            self.active = False
        elif not self.active or seq in (b"\x1b[?25h", b"\x1b[?25l"):
            return
        elif seq == b"\x1b[H":
            self.cursor = 0
        elif seq == b"\x1b[2J":
            self.rows[:] = [b""] * len(self.rows)
        elif seq == b"\x1b[2K":
            self.rows[self.cursor] = b""
        elif seq == b"\x1b[1S":
            self.rows = self.rows[1:] + [b""]
        elif seq == b"\x1b[1T":
            self.rows = [b""] + self.rows[:-1]
        elif position := POSITION.fullmatch(seq):
            self.cursor = int(position[1]) - 1
            assert 0 <= self.cursor < len(self.rows), seq
            if self.cursor == len(self.rows) - 1:
                self.body = dict(enumerate(self.rows[:-1], 1))
        else:
            raise AssertionError(("unexpected terminal control", seq))


@contextmanager
def child_events():
    # The parent retains the slave, so the master need not see EOF when
    # qat exits. Wake select on child state changes. Only waitpid or poll
    # can establish which child changed state and how.
    reader, writer = os.pipe()
    try:
        os.set_blocking(writer, False)
        previous = signal.signal(signal.SIGCHLD, lambda *_: None)
        try:
            old_fd = signal.set_wakeup_fd(writer)
            try:
                yield reader
            finally:
                signal.set_wakeup_fd(old_fd)
        finally:
            signal.signal(signal.SIGCHLD, previous)
    finally:
        os.close(reader)
        os.close(writer)


class Run:
    def __init__(self, child, errors, output, original, events):
        self.child = child
        self.errors = errors
        self.trace = bytearray()
        self.screen = Screen()
        self.screen.resize(termios.tcgetwinsize(1)[0])
        self.output = output
        self.events = events
        self.original = original

    def observe(self, ready, *, probe_interval=None):
        deadline = time.monotonic() + 4
        if ready():
            return
        while (remaining := deadline - time.monotonic()) > 0:
            exited = self.child.poll() is not None
            wait = min(remaining, probe_interval) if probe_interval else remaining
            readable, _, _ = select.select([self.output, self.events], [], [], 0 if exited else wait)
            if self.events in readable:
                os.read(self.events, 4096)
            if self.output in readable:
                chunk = os.read(self.output, 8192)
                self.trace.extend(chunk)
                self.screen.feed(chunk)
                assert len(self.trace) <= 1 << 20, "unbounded terminal output"
            elif exited:
                self.errors.seek(0)
                assert ready(), (self.child.returncode, self.errors.read(), self.trace[-512:])
                return
            if ready():
                return
        raise TimeoutError(self.trace[-512:])

    def frame(self, key=b"", height=5, marker=b"q quit"):
        self.screen.resize(height)
        previous = self.screen.body
        if key:
            os.write(master, key)

        def ready():
            # Match only a newly addressed status line. A document row in
            # a later frame can contain the same text as the search prompt.
            return (self.screen.body is not previous and self.screen.cursor == height - 1
                    and marker in CSI.sub(b"", self.screen.pending))

        self.observe(ready)
        assert self.screen.active and not termios.tcgetattr(1)[3] & termios.ICANON
        return self.screen.body

    def wait_stopped(self):
        def observed_stop():
            pid, status = os.waitpid(self.child.pid, os.WUNTRACED | os.WNOHANG)
            return pid and os.WIFSTOPPED(status)

        self.observe(observed_stop)

    def suspend(self):
        os.write(master, b"\x1a")
        self.observe(lambda: LEAVE in self.trace)
        self.wait_stopped()
        os.tcsetpgrp(1, os.getpgrp())
        check_restored(self.original)
        self.original[3] ^= termios.ECHO
        termios.tcsetattr(1, termios.TCSANOW, self.original)
        os.tcsetpgrp(1, self.child.pid)
        os.killpg(self.child.pid, signal.SIGCONT)
        before = self.screen.body
        assert self.frame() == before
        assert self.trace.count(ENTER) == 2

    def finish(self, key=b"q", expected=0):
        if isinstance(key, signal.Signals):
            self.child.send_signal(key)
        elif key:
            os.write(master, key)
        errors = self.collect(expected)
        if key:
            assert self.trace.count(ENTER) == self.trace.count(LEAVE) > 0
            assert self.trace.rfind(LEAVE) > self.trace.rfind(ENTER)
        else:
            assert ENTER not in self.trace and LEAVE not in self.trace
        return errors

    def collect(self, expected):
        """Collect exit and diagnostics independently of screen recovery."""
        self.observe(lambda: self.child.poll() is not None)
        while select.select([self.output], [], [], 0)[0]:
            self.trace.extend(os.read(self.output, 8192))
            assert len(self.trace) <= 1 << 20, "unbounded output after exit"
        code = self.child.wait(timeout=2)
        self.errors.seek(0)
        errors = self.errors.read()
        assert code == expected, (code, errors, self.trace[-512:])
        if expected == 0:
            assert not errors, errors
        return errors


def check_restored(original, typeahead=b""):
    # Darwin clears its transient PENDIN bit on the next canonical read.
    assert termios.tcgetattr(1)[3] & termios.ICANON
    os.write(master, b"sentinel\n")
    for line in (typeahead + b"sentinel\n").splitlines(keepends=True):
        assert select.select([0], [], [], 2)[0], ("missing typeahead", line)
        received = os.read(0, 128)
        assert received == line, ("wrong typeahead", line, received)
    assert original == termios.tcgetattr(1), "terminal settings changed"
    while select.select([master], [], [], 0)[0]:
        os.read(master, 8192)


@contextmanager
def run(*args, pipe=False, mono=False, separate=False, typeahead=b"", settings=None, height=5):
    termios.tcsetwinsize(1, (height, 80))
    original = termios.tcgetattr(1)
    env = dict(TERM="xterm-256color", COLORTERM="truecolor", PATH=os.defpath)
    if settings:
        env.update(settings)
    if mono:
        env["NO_COLOR"] = "1"
    with tempfile.TemporaryFile() as errors, child_events() as events:
        output, stdout = os.openpty() if separate else (master, 1)
        if separate:
            termios.tcsetwinsize(stdout, (5, 80))
            os.write(master, b"queued\n")
        child = subprocess.Popen([binary, *args], env=env, stderr=errors, stdout=stdout,
                                 stdin=subprocess.PIPE if pipe else None,
                                 preexec_fn=foreground, bufsize=0)
        try:
            yield Run(child, errors, output, original, events)
            assert child.poll() is not None
            try:
                os.killpg(child.pid, 0)
            except ProcessLookupError:
                pass
            else:
                raise AssertionError("pager left a process in its private group")
        except BaseException:
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            raise
        finally:
            child.wait(timeout=2)
            os.tcsetpgrp(1, os.getpgrp())
            if pipe:
                child.stdin.close()
            if separate:
                os.close(output)
                os.close(stdout)
        if separate:
            assert select.select([0], [], [], 2)[0] and os.read(0, 128) == b"queued\n"
        check_restored(original, typeahead)


def rewrite(path, at, byte):
    """Make a one-byte overwrite with equal length/mtime and distinct ctime."""
    before = path.stat()
    with path.open("r+b") as out:
        out.seek(at)
        out.write(byte)
    restore_mtime(path, before)


def restore_mtime(path, before):
    # A coarse filesystem clock may still be on the original tick. Only
    # proceed on an observed change, independently of pager readiness.
    deadline = time.monotonic() + 3
    while True:
        os.utime(path, ns=(before.st_atime_ns, before.st_mtime_ns))
        after = path.stat()
        assert (after.st_size, after.st_mtime_ns) == (before.st_size, before.st_mtime_ns)
        if after.st_ctime_ns != before.st_ctime_ns:
            return
        assert time.monotonic() < deadline, "inode change time did not advance"
        time.sleep(0.01)


def record_restarts():
    # A damaged previous record cannot colour the next JSONL record.
    # Ordinary JSON with a block comment still needs its prefix.
    tail = [b'{"id":%d,"valid":true}' % i for i in range(4)]
    payload = b"\r\n".join(tail)
    path = Path("records.JsOnL")
    path.write_bytes(payload)
    with run("--paging=always", path) as trial:
        expected = trial.frame()
        assert all(b"38;2;" in row for row in expected.values())
        trial.finish()
    path.write_bytes(b"/*\n" + b"123\n" * 5000 + payload)
    for args in [(), ("-lndjson",)]:
        with run(*args, path) as trial:
            trial.frame()
            result = trial.frame(b"G")
            assert result == expected, result
            assert b"styling" not in trial.trace
            trial.finish()
    with run("-ljson", path) as trial:
        trial.frame()
        result = trial.frame(b"G", marker=b"find  file")
        assert b"styling" in trial.trace
        assert result != expected
        assert all(b"\x1b[0;3;38;2;110;115;130m" in row for row in result.values()), result
        trial.finish()


def record_scroll():
    # Put the display cut four rows into the second record. The first
    # continuation enters at the bottom before it becomes the top row.
    path = Path("scroll.jsonl")
    prefix = b'"' + b'p' * (16380 - 4 * 80 - 3) + b'"\n'
    labels = [bytes([ch]) * 80 for ch in b"abcdefg"]
    path.write_bytes(prefix + b'"' + b'x' * 79 + b"".join(labels) + b'x' * 25000 + b'"\n')
    with run(path) as trial:
        trial.frame()
        initial = trial.frame(b"2g")
        sample = initial[2]
        assert CSI.sub(b"", sample) == labels[0] and b"38;2;" in sample, sample
        expected = [sample.replace(labels[0], label) for label in labels]
        for key, offsets in [(b"\x1b[B", range(4)), (b"\x1b[A", range(2, -1, -1))]:
            for index in offsets:
                rows = trial.frame(key)
                assert list(rows.values()) == expected[index:index + 4], rows
        assert trial.frame(b"\x1b[A") == initial
        trial.finish()

    # The final piece of a cold record needs multiple replay batches.
    # A provisional plain row has a different anchor once SGR is present.
    path.write_bytes(b'"' + b'x' * (80 * 16380 - 1) + b"".join(labels[:3])
                     + b'last"\n{}\nnull\ntrue\nfalse\n')
    with run(path) as trial:
        sample = trial.frame()[2]
        assert CSI.sub(b"", sample) == b"x" * 80 and b"38;2;" in sample, sample
        following = trial.frame(b"2g", marker=b"line 2")
        assert CSI.sub(b"", following[1]) == b"{}"
        start = len(trial.trace)
        rows = trial.frame(b"\x1b[A", marker=b"find  file")
        assert b"styling" not in trial.trace[start:], trial.trace[start:]
        assert rows[1] == sample.replace(b"x" * 80, b'last"'), rows
        assert list(rows.values())[1:] == list(following.values())[:3], rows
        assert trial.frame(b"\x1b[B") == following
        trial.finish()

    # A burst may arrive while an earlier movement is still replaying.
    # Wait for the selected source row, independent of frame coalescing.
    with run(path) as trial:
        trial.frame()
        assert trial.frame(b"2g", marker=b"line 2") == following
        start = len(trial.trace)
        os.write(master, b"\x1b[A" * 4)
        trial.observe(lambda: trial.screen.body[1] == expected[0])
        assert list(trial.screen.body.values()) == [*expected[:3], rows[1]]
        assert b"styling" not in trial.trace[start:]
        trial.finish()


def parked_rank():
    # Merging two lines while the first file is parked must discard its
    # old rank even when both length and mtime stay unchanged.
    first, second = Path("first.txt"), Path("second.txt")
    first.write_bytes(b"".join(b"r%02d\n" % i for i in range(1, 90)))
    second.write_bytes(b"other\n" * 30)
    with run(first, second, mono=True) as trial:
        trial.frame()
        assert b"r42" in trial.frame(b"42g")[1]
        assert b"other" in trial.frame(b"G")[1]
        rewrite(first, 3, b"+")
        assert b"r01+r02" in trial.frame(b"g")[2]
        row = trial.frame(b"42g")[1]
        assert b"r43" in row, row
        trial.finish()


def shared_last_screen():
    # G transfers the first file's buffer before walking back into that
    # same file. Both sources must remain readable in the resulting frame.
    first, last = Path("head.txt"), Path("tail.txt")
    first.write_bytes(b"one\ntwo\nthree\nfour\nfive\nsix\n")
    last.write_bytes(b"final\n")
    with run(first, last, mono=True) as trial:
        start = trial.frame()
        check_body(start, [b"head.txt", b"one", b"two", b"three"])
        for _ in range(2):
            check_body(trial.frame(b"G"), [b"five", b"six", b"tail.txt", b"final"])
            assert trial.frame(b"g") == start
        trial.finish()


def queued_motion():
    # Cross both edges and reverse without waiting for intermediate frames.
    # The sequence clamps at line 40, then returns to 17. A net delta
    # applied just once, or a stale trailing repaint, gives the wrong answer.
    path = Path("motion.txt")
    path.write_bytes(b"".join(b"r%02d\n" % i for i in range(1, 41)))
    for keys, count in [(b"k" * 8 + b"j" * 55 + b"k" * 23, 86),
                        (b"\x1b[B" * 24 + b"\x1bOA" * 8, 32)]:
        with run(path, mono=True, typeahead=b"next\n") as trial:
            trial.frame()
            start = len(trial.trace)
            # A non-motion key is a fence. Validate its effect before quit.
            assert os.write(master, keys + b"n") == len(keys) + 1
            trial.observe(lambda: b"line 17" in trial.screen.pending and
                          CSI.sub(b"", trial.screen.body[1]).split() == [b"17", b"r17"])
            assert [CSI.sub(b"", v).split() for v in trial.screen.body.values()] == [
                [str(i).encode(), b"r%02d" % i] for i in range(17, 21)], trial.screen.body
            trial.finish(b"qnext\n")
            frames = trial.trace[start:].count(b"q quit")
            assert frames < count, ("one repaint per queued key", frames)
    with run(path, mono=True) as trial:
        trial.frame()
        # An unfinished arrow must not hold back an already completed move.
        trial.frame(b"jj\x1b", marker=b"line 3")
        trial.frame(b"[A", marker=b"line 2")
        trial.finish(b"q")


def exercise():
    parked_rank()
    shared_last_screen()
    queued_motion()
    record_restarts()
    record_scroll()
    short, long = Path("short"), Path("long.rs")
    short.write_bytes(FOUR)
    long.write_text("".join(f"fn row_{n}() {{}}\n" for n in range(1, 61)))
    streaming_recognition()
    fit_and_eligibility(short, long)
    navigation(long)
    physical_jumps()
    inherited_key_settings()
    redraw()
    syntax_on_return()
    configuration(short, long)
    recovery(long)
    foreground_lost()
    streams()
    stalled_output()
    if sys.argv[2:] == ["--require-device"]:
        renderer_lost()
        stalled_output(permanent=True)


def streaming_recognition():
    # Require publication before supplying more data. A timeout only fails.
    for program, styled in [(b"python3", True), (b"pyxtra", False)]:
        with run("--paging=never", pipe=True) as trial:
            head = b"#!/usr/bin/py"
            trial.child.stdin.write(head)
            trial.observe(lambda: head in trial.trace)
            tail = program[2:] + b"\nprint(1)\n"
            trial.child.stdin.write(tail)
            trial.observe(lambda: b"print" in trial.trace)
            trial.child.stdin.close()
            trial.finish(None)
            assert CSI.sub(b"", trial.trace).replace(b"\r\n", b"\n") == head + tail
            assert (b"38;2;" in trial.trace) == styled, trial.trace
    with run("--paging=never", pipe=True) as trial:
        trial.child.stdin.write(b"A")
        trial.observe(lambda: b"A" in trial.trace)
        trial.child.stdin.write(b"\0B")
        trial.finish(None)
        assert CSI.sub(b"", trial.trace).startswith(b"A\r\nbinary data"), trial.trace
        assert b"\0" not in trial.trace
    name = Path("untrusted\x1b[2J")
    name.write_bytes(b"safe\n")
    with run("--paging=never", name, name) as trial:
        trial.finish(None)
        assert CSI.sub(b"", trial.trace) == b"untrusted^[[2J\r\nsafe\r\n" * 2


def fit_and_eligibility(short, long):
    for args in [(short,), ("--paging=never", short), ("--plain", "--paging=always", short)]:
        with run(*args) as trial:
            trial.finish(b"")
            assert trial.trace.replace(b"\r\n", b"\n") == FOUR, trial.trace

    boundary = Path("boundary")
    for suffix in (b"", b"\n"):
        boundary.write_bytes(b"a\nb\nc\n" + b"x" * 80 + suffix)
        with run(boundary) as trial:
            trial.finish(b"")
            assert trial.trace.replace(b"\r\n", b"\n") == boundary.read_bytes()
        boundary.write_bytes(b"a\nb\nc\n" + b"x" * 81 + suffix)
        with run(boundary) as trial:
            assert b"x" * 80 in trial.frame()[4]
            trial.finish()

    with run("--paging=always", short, typeahead=b"next\n") as trial:
        assert CSI.sub(b"", trial.frame()[1]).split() == [b"one"]
        assert CSI.sub(b"", trial.frame(b"n")[1]).split() == [b"1", b"one"]
        trial.finish(b"qnext\n")

    with run("--paging=never", long) as trial:
        trial.finish(b"")
        assert b"row_60" in trial.trace

    with run(long, separate=True) as trial:
        trial.finish(b"")
        assert b"row_60" in trial.trace

    # A late stdin operand aliases the control terminal for the whole invocation.
    with run("--paging=always", long, "-") as trial:
        os.write(master, b"\x04")
        trial.finish(b"")
        assert b"row_60" in trial.trace

    unsafe = Path("controls")
    unsafe.write_bytes(FOUR + b"\x1b]52;c;SGk=\x07text\n")
    with run(unsafe) as trial:
        trial.frame()
        assert any(b"text" in row for row in trial.frame(b"G").values())
        trial.finish()
        assert b"\x1b]52;" not in trial.trace and b"\x07" not in trial.trace


def navigation(long):
    # The row oracle must reject both a stale gutter and a displaced anchor.
    for wrong in (b"1 | fn row_2() {}", b"fn row_3() {}"):
        try:
            check_line(wrong, 2, False)
        except AssertionError:
            continue
        raise AssertionError("broken frame accepted")

    # After a wrapped scroll the same source cell must remain on the top
    # row when the gutter changes which group of cells surrounds it.
    wrapped = Path("wrapped")
    wrapped.write_bytes(b"x" * 80 + b"anchor" + b"y" * 400 + b"\n")
    with run(wrapped) as trial:
        trial.frame()
        assert b"anchor" in trial.frame(b"j")[1]
        assert b"anchor" in trial.frame(b"n")[1]
        assert b"anchor" in trial.frame(b"n")[1]
        trial.finish()

    with run(long) as trial:
        for key, number, numbered in [
            (b"", 1, False), (b"j", 2, False), (b"n", 2, True), (b"k", 1, True),
            (b" ", 5, True), (b"b", 1, True), (b"42g", 42, True), (b"n", 42, False),
        ]:
            row = trial.frame(key)[1]
            check_line(row, number, numbered)
            assert b"38;2;" in row, row
        termios.tcsetwinsize(1, (7, 80))
        check_line(trial.frame(height=7)[1], 42, False)
        assert any(b"row_60" in row for row in trial.frame(b"G", 7).values())
        check_line(trial.frame(b"g", 7)[1], 1, False)
        trial.finish()

    with run("-n", "--paging=always", long, mono=True) as trial:
        check_line(trial.frame()[1], 1, True)
        check_line(trial.frame(b"n")[1], 1, False)
        assert b"38;" not in trial.trace
        trial.finish()


def physical_jumps():
    path = Path("physical.txt")
    # A blank run and a final multi-piece line force a cold prefix build,
    # several coarsening steps, a backwards lookup and both EOF cases.
    for final in (b"", b"\n"):
        path.write_bytes(b"\n" * 300000 + b"start\r\nlast" + b"z" * 200000 + final)
        with run("--paging=always", "-n", path) as trial:
            trial.frame()
            for n, wanted, text in [(900000, 300002, b"last"), (300001, 300001, b"start"),
                                    (300002, 300002, b"last"), (1, 1, b""),
                                    (300003, 300002, b"last")]:
                frame = trial.frame(b"%dg" % n, marker=b"line %d" % wanted)
                row = CSI.sub(b"", frame[1]).strip()
                assert row.startswith(str(wanted).encode()) and text in row, row
            trial.finish()
    path.write_bytes(b"")
    with run("--paging=always", path) as trial:
        trial.frame()
        assert not any(trial.frame(b"999g").values())
        trial.finish()

    # The requested LF is in the first scan window, while lexical replay
    # needs many batches. Queue cancellation and the next command together.
    code = Path("jump.rs")
    code.write_bytes(b"fn original() {}\n" + b"\n" * 15000 + b"fn target() {}\n")
    with run("--paging=always", code) as trial:
        assert b"original" in trial.frame()[1]
        row = trial.frame(b"15002g\x1bn", marker=b"n numbers")[1]
        assert b"original" in row and b"1" in CSI.sub(b"", row), row
        trial.finish()


def inherited_key_settings():
    path = Path("keys")
    path.write_bytes("é first\né second\n".encode())
    saved = termios.tcgetattr(1)
    attrs = termios.tcgetattr(1)
    # Strip high bits, drop Enter, and reserve Ctrl-N for literal input.
    attrs[0] |= termios.ISTRIP | termios.IGNCR
    attrs[3] |= termios.IEXTEN
    attrs[6][termios.VLNEXT] = b"\x0e"
    try:
        termios.tcsetattr(1, termios.TCSANOW, attrs)
        # ASCII and LF round-trip even under the restored line discipline.
        with run("--paging=always", path, typeahead=b"next\n") as trial:
            trial.frame()
            trial.frame(b"/", marker=b"/ ")
            prompt = "/ é".encode()
            assert b"first" in trial.frame("é".encode(), marker=prompt)[1]
            second = trial.frame(b"\x0e", marker=prompt)
            assert b"second" in second[1], second
            assert trial.frame(b"\r", marker=b"match") == second
            trial.finish(b"qnext\n")
    finally:
        termios.tcsetattr(1, termios.TCSANOW, saved)


def check_body(frame, expected):
    assert len(frame) == len(expected), (len(frame), len(expected))
    for row, text in enumerate(expected, 1):
        assert CSI.sub(b"", frame[row]) == text, (row, frame[row], text)


def redraw():
    # A retained tail and a status row scrolled into the document must
    # both be observable, even if the PTY splits every escape sequence.
    for broken, repair, expected in [
        (b"\x1b[1;1Hx", b"\x1b[1;1H\x1b[2Kx", [b"x", b"two"]),
        (b"\x1b[1S", b"\x1b[2;1H\x1b[2K", [b"two", b""]),
    ]:
        screen = Screen()
        screen.resize(3)
        status = b"\x1b[3;1Hq quit"
        first = ENTER + b"\x1b[1;1H\x1b[31mlong\x1b[0m\x1b[2;1Htwo" + status
        for byte in first:
            screen.feed(bytes([byte]))
        assert screen.body == {1: b"\x1b[31mlong\x1b[0m", 2: b"two"}
        screen.feed(broken + status)
        try:
            check_body(screen.body, expected)
        except AssertionError:
            screen.feed(repair + status)
            check_body(screen.body, expected)
        else:
            raise AssertionError(("stale cells accepted", broken))

    path = Path("redraw")
    lines = [b"long first row", b"x", b"", b"wider than one cell", b"",
             b"same", b"same", b"same", b"same", b"same", b"tail", b"z"]
    path.write_bytes(b"\n".join(lines))
    with run(path, mono=True) as trial:
        check_body(trial.frame(), lines[:4])
        mark = len(trial.trace)
        for key, top in [
            (b"j", 1), (b"k", 0), (b" ", 4), (b"j", 5), (b"j", 6),
            (b"j", 7), (b"k", 6), (b"b", 2), (b"11g", 10), (b"12g", 11), (b"g", 0),
        ]:
            check_body(trial.frame(key), (lines[top:] + [b""] * 4)[:4])
            assert ENTER not in trial.trace[mark:] and LEAVE not in trial.trace[mark:]
            del trial.trace[mark:]  # As in the bounded runtime trace.
        for height in (7, 4, 5):
            termios.tcsetwinsize(1, (height, 80))
            check_body(trial.frame(height=height), lines[:height - 1])
        trial.finish()

    # At constant geometry the second page exceeds the 16 KiB cache.
    # Reusing the first cached image on return would leave the second visible.
    small, large = [b"x"] * 210, [b"y" * 79] * 210
    path.write_bytes(b"\n".join(small + large))
    with run(path, mono=True, height=211) as trial:
        check_body(trial.frame(height=211), small)
        check_body(trial.frame(b" ", 211), large)
        check_body(trial.frame(b"b", 211), small)
        trial.finish()


def syntax_on_return():
    # Two 34-row pages already exceed the original 64-entry cache. Compare
    # actual SGR transitions, including lines whose opener is off-screen.
    for name, opener, closer in [
        ("reverse.rs", "/* outer /* nested */", "*/"),
        ("reverse.md", "```rust", "```"),
    ]:
        path = Path(name)
        rows = [f"fn row_{n}() {{}}" for n in range(1, 240)]
        rows[3], rows[54] = opener, closer
        path.write_text("\r\n".join(rows))
        with run(path, height=35) as trial:
            trial.frame(height=35)
            before = trial.frame(b" ", 35)
            assert len(before) == 34 and b"38;2;" in before[1]
            for _ in range(4):
                trial.frame(b" ", 35)
            for _ in range(3):
                trial.frame(b"\x1b[5~", 35)
            after = trial.frame(b"b", 35)
            for index, expected in before.items():
                assert after[index] == expected, (name, index, expected, after[index])
            trial.frame(b"j", 35)
            assert trial.frame(b"k", 35) == before
            trial.finish()

    # Visit a region larger than both the local restart grid and the file
    # cache. Use the numbered gutter and a colour-changing Rust string.
    deep = Path("deep.rs")
    rows = [f"fn row_{n}() {{}}" for n in range(1, 6200)]
    rows[4000] = 'let s = r###"'
    rows[5012] = '"###;'
    deep.write_text("\n".join(rows))
    with run("-n", deep, height=35) as trial:
        trial.frame(height=35)
        before = trial.frame(b"5000g", 35)
        check_line(before[1], 5000, True)
        assert b"38;2;" in before[1] and b"38;2;" in before[34]
        trial.frame(b"5680g", 35)
        for _ in range(20):
            after = trial.frame(b"b", 35)
        assert after == before
        trial.finish()


def configuration(short, long):
    home = Path.cwd() / "home"
    xdg = Path.cwd() / "xdg"
    fallback, preferred = home / ".config/qat/config", xdg / "qat/config"
    for file in (fallback, preferred):
        file.parent.mkdir(parents=True)
    fallback.write_text("paging = never\n")
    preferred.write_text("# ISO layout\npaging = always\ntoggle_numbers = t\n")
    env = dict(XDG_CONFIG_HOME=str(xdg), HOME=str(home))
    with run(short, settings=env) as trial:
        trial.frame(marker=b"t numbers")
        assert b"t numbers" in trial.trace
        # The old binding must be inert. The following move is a barrier.
        assert CSI.sub(b"", trial.frame(b"nj")[1]).split() == [b"two"]
        assert CSI.sub(b"", trial.frame(b"t")[1]).split() == [b"2", b"two"]
        trial.finish()
    for args in [("--no-config",), ("--paging=auto",), ("--paging", "never"),
                 ("--config", fallback), ("--plain",)]:
        with run(*args, short, settings=env) as trial:
            trial.finish(b"")
            assert trial.trace.replace(b"\r\n", b"\n") == FOUR

    with run(long, settings=dict(HOME=str(home), XDG_CONFIG_HOME="relative")) as trial:
        trial.finish(b"")
        assert b"row_60" in trial.trace
    with run("--paging=always", short, settings=dict(HOME=str(home))) as trial:
        trial.frame(marker=b"n numbers")
        assert b"n numbers" in trial.trace
        trial.finish()
    preferred.write_text("paging = always\ntoggle_numbers = #\n")
    with run(f"--config={preferred}", short) as trial:
        trial.frame()
        assert CSI.sub(b"", trial.frame(b"#")[1]).split() == [b"1", b"one"]
        trial.finish()
    preferred.write_text("paging = always\ntoggle_numbers = q\n")
    with run(short, settings=env) as trial:
        errors = trial.finish(b"", expected=2)
        assert b"qat/config:2:" in errors and b"toggle_numbers" in errors, errors
        assert not trial.trace
    with run("--config=absent", short) as trial:
        assert b"absent" in trial.finish(b"", expected=2)
    preferred.write_bytes(b"#" * 4096)
    with run(short, settings=env) as trial:
        trial.finish(b"")
    preferred.write_bytes(b"#" * 4097)
    with run(short, settings=env) as trial:
        assert b"4096" in trial.finish(b"", expected=2)
    with run("--no-config", short, settings=env) as trial:
        trial.finish(b"")


def recovery(long):
    with run("no-such-file", long) as trial:
        assert any(b"row_1" in row for row in trial.frame().values())
        errors = trial.finish(expected=1)
        assert errors.count(b"no-such-file") == 1, errors

    with run(long) as trial:
        trial.frame()
        trial.suspend()
        trial.finish(signal.SIGTERM, expected=1)

    with run(long) as trial:
        trial.frame()
        trial.finish(b"\x03", expected=1)


def active_pipe(trial):
    trial.frame()
    trial.child.stdin.write(b"visible\n")
    check_body(trial.frame(), [b"visible", b"", b"", b""])
    assert os.tcgetpgrp(1) == trial.child.pid


def reader_closed(trial):
    try:
        os.write(trial.child.stdin.fileno(), b"closed")
    except BrokenPipeError:
        return
    raise AssertionError("surviving document reader")


def renderer_lost():
    # Listing the private owner's children requires ordinary process access.
    with run("--paging=always", pipe=True, mono=True) as trial:
        active_pipe(trial)
        owner = trial.child.pid
        child, = subprocess.check_output(["pgrep", "-P", str(owner)], timeout=2).split()
        pid = int(child)
        assert pid > 0 and os.getpgid(pid) == owner
        os.kill(pid, signal.SIGKILL)
        errors = trial.collect(1)
        assert trial.trace.count(ENTER) == trial.trace.count(LEAVE) == 1
        assert b"pager renderer failed" in errors, errors
        reader_closed(trial)


def foreground_lost():
    with run("--paging=always", pipe=True, mono=True, typeahead=b"kept\n") as trial:
        active_pipe(trial)
        owner = trial.child.pid
        os.kill(owner, signal.SIGSTOP)
        trial.wait_stopped()
        os.tcsetpgrp(1, os.getpgrp())
        os.write(master, b"kept\n")
        os.kill(owner, signal.SIGCONT)

        def terminated():
            if trial.child.poll() is not None:
                return True
            # An attempted background read can stop the group with SIGTTIN.
            event = os.waitid(os.P_PID, owner, os.WSTOPPED | os.WEXITED | os.WNOHANG | os.WNOWAIT)
            assert not event or event.si_code != os.CLD_STOPPED, event
            return event is not None

        trial.observe(terminated)
        errors = trial.collect(1)
        assert trial.trace.count(ENTER) == 1 and LEAVE not in trial.trace
        assert errors.count(b"lost terminal foreground") == 2, errors
        assert b"before restoration" in errors, errors
        reader_closed(trial)
        # The background owner must leave our terminal alone. Repair it
        # here and require every queued byte back in run's sentinel check.
        assert not termios.tcgetattr(1)[3] & termios.ICANON
        termios.tcsetattr(1, termios.TCSANOW, trial.original)


def streams():
    with run("--paging=always", pipe=True) as trial:
        trial.frame()
        trial.frame(b"n")
        trial.child.stdin.write(b"first\n")
        assert CSI.sub(b"", trial.frame()[1]).split() == [b"1", b"first"]
        assert CSI.sub(b"", trial.frame(b"n")[1]).split() == [b"first"]
        trial.child.stdin.write(b"sec")
        check_body(trial.frame(), [b"first", b"sec", b"", b""])
        trial.child.stdin.write(b"ond\n\nfourth\n")
        check_body(trial.frame(), [b"first", b"second", b"", b"fourth"])
        trial.finish()

    with run("--number", pipe=True) as trial:
        trial.child.stdin.write(b"ab")
        trial.observe(lambda: b"ab" in trial.trace)
        trial.child.stdin.write(b"cd\n2\n3\n4\n")
        trial.observe(lambda: ENTER in trial.trace or b"4\n" in trial.trace.replace(b"\r\n", b"\n"))
        assert ENTER not in trial.trace, trial.trace
        trial.child.stdin.close()
        trial.finish(b"")
        rows = CSI.sub(b"", trial.trace).splitlines()
        assert [row.split() for row in rows] == [
            [b"1", b"abcd"], [b"2", b"2"], [b"3", b"3"], [b"4", b"4"]
        ], rows

    with run(pipe=True) as trial:
        trial.child.stdin.write(b"A\xc3")
        trial.observe(lambda: b"A" in trial.trace)
        trial.child.stdin.write(b"\xa9\r")
        trial.observe(lambda: b"\xc3\xa9" in trial.trace)
        trial.child.stdin.write(b"\n")
        trial.child.stdin.close()
        trial.finish(b"")
        assert trial.trace.replace(b"\r\n", b"\n") == b"A\xc3\xa9\n", trial.trace

    with run(pipe=True) as trial:
        trial.child.stdin.write(b"waiting")
        trial.observe(lambda: b"waiting" in trial.trace)
        trial.child.stdin.close()
        trial.finish(b"")
        assert trial.trace == b"waiting"

    with run(pipe=True) as trial:
        writer = trial.child.stdin.fileno()
        os.write(writer, FOUR)
        trial.observe(lambda: b"four" in trial.trace)
        assert ENTER not in trial.trace
        os.write(writer, b"q\n")
        frame = trial.frame()
        assert any(CSI.sub(b"", row).strip() == b"q" for row in frame.values()), frame
        trial.finish()
        normal, _, screen = trial.trace.partition(ENTER)
        assert normal.replace(b"\r\n", b"\n") == FOUR
        assert b"four" not in screen.partition(LEAVE)[2]
        reader_closed(trial)


def stalled_output(permanent=False):
    # Publish a real frame, then withhold master reads. Enough short rows
    # to fill the slave output queue on both Darwin and Linux. Keep the
    # document writer open and ready until quit.
    height = 1024
    with run("--paging=always", pipe=True, height=height, typeahead=b"" if permanent else b"after\n") as trial:
        writer = trial.child.stdin.fileno()
        os.write(writer, FOUR)
        trial.frame(height=height)
        os.set_blocking(writer, False)
        block = (b"x" * 63 + b"\n") * 64
        total = 0
        deadline = time.monotonic() + 4
        # Linux can report a busy slave before the master sees the
        # first output. Require pending bytes and backpressure together.
        # Keep feeding the permanent case until the owner exits.
        pressured = False
        while True:
            pending, output, _ = select.select([master], [1], [], 0)
            if pending and not output and total:
                pressured = True
                if not permanent:
                    break
            remaining = deadline - time.monotonic()
            assert remaining > 0 and total < 4 << 20, ("no output pressure", total)
            # There is no event for *loss* of writability. If the input
            # pipe fills too, recheck the slave, never infer it from time.
            wait = remaining if pressured else min(remaining, 0.01)
            ready, writable, _ = select.select([trial.events], [writer], [], wait)
            if ready:
                break
            if writable:
                try:
                    total += os.write(writer, block)
                except BrokenPipeError:
                    break
        assert pressured, ("child exited before output pressure", total)
        # Submit the key while the terminal cannot accept another write.
        # Resume draining so the owner can deliver the leave sequence.
        if permanent:
            # No drain. Screen cleanup may fail, attributes still must be
            # restored. Only the independent device is nonblocking.
            assert trial.child.wait(timeout=5) == 1
            trial.errors.seek(0)
            diagnostic = trial.errors.read()
            assert b"timed out" in diagnostic, diagnostic
        else:
            trial.finish(b"qafter\n")
        try:
            os.write(writer, block)
        except BrokenPipeError:
            pass
        else:
            raise AssertionError("a producer endpoint survived quit")


def ensure_nonleader():
    if os.getpid() == os.getpgrp():
        # An interactive shell can launch the script as a process group
        # leader. Only a nonleader can start the session for login_tty.
        raise SystemExit(subprocess.call([sys.executable, *sys.orig_argv[1:]]))


def suite(exercises):
    """Run a fixture on a private controlling PTY in an empty directory."""
    global binary, master
    if not __debug__:
        raise SystemExit("Assertions must be enabled")
    ensure_nonleader()
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    report = os.dup(2)
    master, slave = os.openpty()
    os.login_tty(slave)
    signal.signal(signal.SIGTTOU, signal.SIG_IGN)
    try:
        if sys.argv[2:] == ["--require-device"]:
            # Sandboxes may deny both opens and exercise only duplicated
            # stdout. Release verification must also cover normal access.
            for path in ("/dev/tty", os.ttyname(1)):
                os.close(os.open(path, os.O_RDWR | os.O_NONBLOCK | os.O_NOCTTY))
        elif sys.argv[2:]:
            raise ValueError("expected BINARY [--require-device]")
        with tempfile.TemporaryDirectory() as directory:
            os.chdir(directory)
            exercises()
    except Exception:
        os.write(report, traceback.format_exc().encode())
        sys.exit(1)


if __name__ == "__main__":
    suite(exercise)
