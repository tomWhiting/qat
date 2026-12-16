#!/usr/bin/env python3
"""The terminal owner keeps the reader's modes and controls, in a real PTY.

  python3 -IB tests/owner_pty.py [--exe PATH] [suspend|keys|kill|interrupt ...]

The reader runs `read FILE` on a synthetic public document in a foreground
PTY (foreground.Session). Speech and player are the offline stand-ins from
`tests/stubs2`, copied into a private directory: nothing is audible and no
provider, clipboard or network is used.

  suspend    Ctrl-Z: the owner stops, and the shell sees mouse reports off,
             the cursor shown and the main screen. SIGCONT in the
             foreground: the alternate screen and mouse reports are back,
             a wheel report scrolls, the window resizes, q exits cleanly.
             Worker wakeups arrive as audio records in the trace.
  keys       every reader binding, arrows, pages, wheel and click reach
             the reader's own commands, in order, then q exits cleanly.
  frames     incomplete mouse and arrow reports produce no extra frames.
  malformed  a count before g runs nothing, as it did under qat-session,
             and an unrequested paste start or end leaves every later
             key working, q included.
  kill       SIGKILL of the renderer: the owner alone turns mouse reports
             off and restores the terminal.
  interrupt  Ctrl-C ends the session with mouse reports off.

After kill and interrupt the renderer has no chance to stop its player, so
the process group is printed, not asserted.

Each case reports exit status, terminal settings, screen modes and the
process group separately (foreground.cleanup). Exit 0: every case passed.
Exit 1: a check failed. Set KR_EXE or --exe to test another build.
"""
import importlib.util, os, shutil, signal, subprocess, sys, tempfile, time

TESTS = os.path.dirname(os.path.abspath(__file__))
HERE = os.path.dirname(TESTS)
_spec = importlib.util.spec_from_file_location("kks_pty", os.path.join(TESTS, "foreground.py"))
P = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(P)
say = P.say

EXE = os.environ.get("KR_EXE", os.path.join(HERE, "target", "debug", "kks-reader"))
WHEEL_DOWN, WHEEL_UP = b"\x1b[<65;10;5M", b"\x1b[<64;10;5M"
DOC = "# Harbour\n\nThe lamp is lit. The tide is low.\n\n" + "".join(
    f"Line {i} of the harbour wall.\n\n" for i in range(1, 41))


LIVE = []


def reap():
    """After a failure: kill the whole PTY session this test started."""
    while LIVE:
        s = LIVE.pop()
        if s.status is None:
            try:
                os.killpg(s.pid, signal.SIGKILL)
            except OSError:
                pass
            os.waitpid(s.pid, 0)


class Reader:
    def __init__(self, dir, rows=16, cols=60):
        self.dir = dir
        self.log = os.path.join(dir, "trace.log")
        argv = [EXE, "read", os.path.join(dir, "doc.md"), "--trace", self.log,
                "--koko-cmd", os.path.join(dir, "koko"), "--koko-home", os.path.join(dir, "kokoro"),
                "--mpv-cmd", os.path.join(dir, "mpv")]
        self.s = P.Session(argv, rows, cols)
        LIVE.append(self.s)

    def records(self):
        try:
            return P.trace(self.log)
        except OSError:
            return []

    def until(self, what, test, timeout=15):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            self.s.pump(0.02)
            found = test()
            if found:
                return found
        raise AssertionError(f"never saw: {what}\nexit={self.s.status}\n{self.s.screen.dump()}")

    def lines(self, kind):
        return [line for k, _, line in self.records() if k == kind]

    def press(self, key, command):
        """Send one key and wait for the reader's trace to record it."""
        before = len(self.lines("cmd"))
        self.s.send(key)
        got = self.until(f"{key!r} -> {command}", lambda: self.lines("cmd")[before:])
        say(got[0].startswith(f"cmd {command}"), f"{key!r} runs {command}", got[0])

    def owner(self):
        """The reader process, child of the PTY's session leader."""
        kids = processes(self.s.pid)
        return kids[0][0] if len(kids) == 1 else None


def processes(parent):
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,stat="], capture_output=True, text=True).stdout
    rows = [l.split() for l in out.splitlines()]
    return [(int(r[0]), r[2]) for r in rows if len(r) == 3 and int(r[1]) == parent]


def stat(pid):
    out = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout
    return out.strip()


def fixture():
    dir = tempfile.mkdtemp(prefix="kks-owner-")
    os.makedirs(os.path.join(dir, "kokoro", "models"))
    for model in ("kokoro-v1.0-timestamped.onnx", "voices-v1.0.bin"):
        open(os.path.join(dir, "kokoro", "models", model), "w").close()
    for name in ("koko", "mpv"):
        body = open(os.path.join(TESTS, "stubs2", name)).read().split("\n", 1)[1]
        path = os.path.join(dir, name)
        with open(path, "w") as f:
            f.write(f"#!{sys.executable} -IB\n{body}")
        os.chmod(path, 0o755)
    with open(os.path.join(dir, "doc.md"), "w") as f:
        f.write(DOC)
    return dir


def opened(r):
    r.until("the first frame", lambda: "Harbour" in r.s.screen.dump() and "1049" in r.s.screen.modes)
    modes = r.s.screen.modes
    say({"1000", "1006", "1049"} <= modes and "25" not in modes, "open: alternate screen, mouse reports on, cursor hidden", sorted(modes))


def suspend(dir):
    r = Reader(dir)
    opened(r)
    r.until("a worker wakeup", lambda: r.lines("audio"))
    say(True, "worker wakeup delivered to the renderer", r.lines("audio")[0])
    owner = r.until("the owner process", r.owner)
    r.s.send(b"\x1a")
    r.until("the owner stopped", lambda: stat(owner).startswith("T"))
    r.s.pump(0.2)
    modes = r.s.screen.modes
    say("1000" not in modes and "1006" not in modes, "suspended: mouse reports off in the shell", sorted(modes))
    say("1049" not in modes and "25" in modes, "suspended: main screen, cursor shown", sorted(modes))
    os.kill(owner, signal.SIGCONT)
    r.until("the alternate screen again", lambda: "1049" in r.s.screen.modes)
    r.s.pump(0.2)
    modes = r.s.screen.modes
    say({"1000", "1006"} <= modes and "25" not in modes, "resumed: mouse reports on again, cursor hidden", sorted(modes))
    r.press(WHEEL_DOWN, "WheelDown")
    r.s.resize(12, 50)
    r.until("a frame at 50x12", lambda: "size=50x12" in (r.lines("frame") or [""])[-1])
    say(True, "resize reaches the reader at 50x12")
    r.s.send("q")
    P.cleanup(r.s.finish(), "suspend and resume", 0)


KEYS = [
    (b" ", "TogglePause"), (b"p", "TogglePause"), (b"j", "LineDown"), (b"\r", "LineDown"),
    (b"k", "LineUp"), (b"\x1b[B", "LineDown"), (b"\x1b[A", "LineUp"), (b"\x1bOB", "LineDown"),
    (b"\x1b[6~", "PageDown"), (b"\x1b[5~", "PageUp"), (b"\x06", "PageDown"), (b"b", "PageUp"),
    (b"\x02", "PageUp"), (b"G", "Bottom"), (b"g", "Top"), (b"\x1b[F", "Bottom"), (b"\x1b[H", "Top"),
    (b"l", "NextSentence"), (b"h", "PreviousSentence"), (b"\x1b[C", "NextSentence"),
    (b"\x1b[D", "PreviousSentence"), (b"]", "ScrubForward"), (b"[", "ScrubBack"),
    (b"r", "ReplaySentence"), (b"a", "Restart"), (b"i", "ToggleWord"), (b"i", "ToggleWord"),
    (b"t", "ToggleView"), (b"t", "ToggleView"), (b"f", "Follow"), (b"n", "NextRendition"),
    (b"w", "Save"), (b"?", "Help"), (b"?", "Help"), (WHEEL_DOWN, "WheelDown"), (WHEEL_UP, "WheelUp"),
    (b"\x1b[<0;20;3M", "Click { row: 3, col: 20 }"),
    # A release, a right button and a stray Escape run nothing; the next key still does.
    (b"\x1b[<0;20;3m\x1b[<2;5;5M\x1bj", "LineDown"),
    (b"q", "Quit"),
]


def keys(dir):
    r = Reader(dir)
    opened(r)
    for key, command in KEYS:
        r.press(key, command)
    P.cleanup(r.s.finish(), "every key", 0)


MALFORMED = [
    # A count then g ran nothing, and the count ends at the next key.
    (b"G", "Bottom"), (b"5gj", "LineDown"), (b"12g5j", "LineDown"), (b"5 ", "TogglePause"),
    (b"g", "Top"), (b"5\x1b[Bg", "LineDown"), (b"g", "Top"),
    # The reader never asks for bracketed paste. A stray start or end is
    # an unknown sequence: the keys after it, and inside it, still act.
    (b"\x1b[200~j", "LineDown"), (b"k", "LineUp"), (b"\x1b[A", "LineUp"),
    (b"\x1b[201~j", "LineDown"), (b"\x1b[200~", None), (b"q", "Quit"),
]


def frames(dir):
    # Stop the synthetic producer at the first sentence. No playback ticks
    # compete with input. The original remains independently scrollable.
    with open(os.path.join(dir, "koko-mode"), "w") as mode:
        mode.write("fail")
    r = Reader(dir)
    opened(r)
    r.until("the failed speech frame", lambda: any(
        k == "frame" and fields.get("failure", "-") != "-" for k, fields, _ in r.records()))
    r.press(b"g", "Top")
    # Count frames strictly between adjacent commands. A command is traced
    # before its own paint. No timing threshold can make extra frames pass.
    r.s.send(b"\x1b[B\x1b[A" + WHEEL_DOWN + WHEEL_UP + b"q")
    result = r.s.finish()
    trace = [(k, line) for k, _, line in r.records() if k in ("cmd", "frame")]
    start = next(i for i, (k, _) in enumerate(trace) if k == "cmd")
    events = trace[start:]
    names = [line.split()[1] for k, line in events if k == "cmd"]
    say(names == ["Top", "LineDown", "LineUp", "WheelDown", "WheelUp", "Quit"],
        "all commands in order", names)
    say([k for k, _ in events] == ["cmd", "frame"] * 5 + ["cmd"],
        "one frame per completed movement", sum(k == "frame" for k, _ in events))
    say(b"\x1b[M" in r.s.raw and b"\x1b[L" in r.s.raw, "scroll inside fixed controls")
    say("Harbour" in r.s.screen.line(0), "returned to the original top")
    P.cleanup(result, "failed producer with navigation", 3)


def malformed(dir):
    r = Reader(dir)
    opened(r)
    for key, command in MALFORMED:
        if command:
            r.press(key, command)
        else:
            r.s.send(key)
    P.cleanup(r.s.finish(), "malformed input", 0)


def restored(result, what, want_exit):
    """Exit and restoration only. A renderer killed by the owner cannot stop
    the programs it started, so the process group is reported, not judged."""
    print(f"cleanup after {what}:", result)
    say(result["exit_status"] == want_exit, f"{what}: exit status", result["exit_status"])
    say(result["termios_restored"], f"{what}: terminal settings restored", result["termios_raw_differences"])
    say(result["left_alternate_screen"] and result["cursor_shown"] and result["mouse_reporting_off"],
        f"{what}: alternate screen left, cursor shown, mouse reports off")
    print(f"note {what}: left in the group: {result['processes_left_in_group']}")


def kill(dir):
    r = Reader(dir)
    opened(r)
    owner = r.until("the owner process", r.owner)
    renderer = r.until("the renderer", lambda: [p for p, _ in processes(owner)])
    say(len(renderer) == 1, "one renderer under the owner", renderer)
    os.kill(renderer[0], signal.SIGKILL)
    restored(r.s.finish(), "renderer SIGKILL", 2)


def interrupt(dir):
    r = Reader(dir)
    opened(r)
    r.s.send(b"\x03")
    restored(r.s.finish(), "Ctrl-C", 2)


CASES = {"suspend": suspend, "keys": keys, "frames": frames, "malformed": malformed, "kill": kill, "interrupt": interrupt}


def main():
    global EXE
    args = sys.argv[1:]
    if "--exe" in args:
        i = args.index("--exe")
        EXE = os.path.abspath(args[i + 1])
        del args[i:i + 2]
    failed = []
    for name in args or list(CASES):
        dir = fixture()
        print(f"== {name} ({EXE})", flush=True)
        try:
            CASES[name](dir)
            shutil.rmtree(dir, ignore_errors=True)
        except AssertionError as error:
            print(f"FAIL {name}: {error}\nevidence kept in {dir}", flush=True)
            failed.append(name)
        finally:
            reap()
    print("failed: " + " ".join(failed) if failed else "all passed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
