"""Drive the qat-terminal prompt example on a private foreground PTY.

Its profile differs from the pager: an inline prompt with a visible cursor,
bracketed paste as the only mode pair, byte 3 delivered, no suspend byte, a
1x1 minimum and a countdown on poll timeouts.
"""
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pager

ON, OFF = b"\x1b[?2004h", b"\x1b[?2004l"
CLEAR = b"\r\x1b[2K"
QUESTION = "Delete all the files?"
FULL = re.compile(rb"Delete all the files\? \[y/n (\d+)s\] ")


def latest(trial, after=0):
    """The most recent repaint at or after `after`, while the prompt is up."""
    at = trial.trace.rfind(CLEAR)
    if at < after:
        return None
    text = bytes(trial.trace[at + len(CLEAR):])
    return None if b"\x1b" in text else text


def shown(trial, pattern=FULL, after=0):
    trial.observe(lambda: (text := latest(trial, after)) is not None and pattern.fullmatch(text))
    assert not termios.tcgetattr(1)[3] & termios.ICANON
    return pattern.fullmatch(latest(trial, after))


def ended(trial, code, printed, enters=1):
    errors = trial.collect(code)
    trace = bytes(trial.trace)
    assert trace.startswith(ON), trace[:64]
    assert trace.count(ON) == trace.count(OFF) == enters, trace
    assert trace.rfind(OFF) > trace.rfind(ON), trace
    # The pager's alternate screen and hidden cursor never appear.
    assert b"\x1b[?1049" not in trace and b"\x1b[?25l" not in trace, trace
    assert trace[trace.rfind(OFF) + len(OFF):] == printed, trace[-64:]
    return errors


def run(*args, **options):
    return pager.run("--timeout", "30", QUESTION, *args, **options)


def answers():
    # Typeahead after the deciding key stays queued for the shell.
    with run(typeahead=b"after\n") as trial:
        assert int(shown(trial)[1]) <= 30
        os.write(pager.master, b"yafter\n")
        ended(trial, 0, b"yes\r\n")
    for key, code, printed in [(b"\r", 0, b"yes\r\n"), (b"n", 1, b"no\r\n"),
                               (b"\x1b", 1, b"no\r\n")]:
        with run() as trial:
            shown(trial)
            os.write(pager.master, key)
            ended(trial, code, printed)


def delivered_controls():
    # Byte 3 reaches the renderer and declines without an interrupt.
    with run() as trial:
        shown(trial)
        os.write(pager.master, b"\x03")
        assert ended(trial, 1, b"no\r\n") == b""
    # Byte 26 is ordinary input: no suspension, no second entry.
    with run() as trial:
        shown(trial)
        os.write(pager.master, b"\x1ay")
        ended(trial, 0, b"yes\r\n")
    # Byte 28 is this profile's only end key.
    with run() as trial:
        shown(trial)
        os.write(pager.master, b"\x1c")
        errors = ended(trial, 1, b"")
        assert b"prompt: interrupted" in errors, errors


def decoded_input():
    # A cursor key is a sequence, not Escape, so it cannot decline.
    with run() as trial:
        shown(trial)
        os.write(pager.master, b"\x1b[Ay")
        ended(trial, 0, b"yes\r\n")
    # Pasted bytes never answer, not even y and Enter.
    with run() as trial:
        shown(trial)
        os.write(pager.master, b"\x1b[200~y\r\x1b[201~n")
        ended(trial, 1, b"no\r\n")


def expiry():
    # The count repaints on poll timeouts, then expiry declines.
    with pager.run("--timeout", "2", QUESTION) as trial:
        shown(trial, re.compile(rb"Delete all the files\? \[y/n 2s\] "))
        shown(trial, re.compile(rb"Delete all the files\? \[y/n 1s\] "))
        ended(trial, 1, b"no\r\n")


def sizes():
    # One row is enough for this profile. The pager refuses it.
    with run(height=1) as trial:
        shown(trial)
        termios.tcsetwinsize(1, (3, 20))
        short = shown(trial, re.compile(rb"Delete a \[y/n \d+s\] "))
        assert len(short[0]) == 19, short[0]
        mark = len(trial.trace)
        termios.tcsetwinsize(1, (3, 80))
        shown(trial, after=mark)
        mark = len(trial.trace)
        termios.tcsetwinsize(1, (1, 1))
        shown(trial, re.compile(rb""), after=mark)
        os.write(pager.master, b"y")
        ended(trial, 0, b"yes\r\n")


def suspended():
    # Only SIGTSTP suspends. Leave restores the shell's settings, a changed
    # setting survives resume, and resume re-enters before repainting.
    with run() as trial:
        shown(trial)
        trial.child.send_signal(signal.SIGTSTP)
        trial.observe(lambda: OFF in trial.trace)
        trial.wait_stopped()
        os.tcsetpgrp(1, os.getpgrp())
        pager.check_restored(trial.original)
        trial.original[3] ^= termios.ECHO
        termios.tcsetattr(1, termios.TCSANOW, trial.original)
        mark = len(trial.trace)
        os.tcsetpgrp(1, trial.child.pid)
        os.killpg(trial.child.pid, signal.SIGCONT)
        shown(trial, after=mark)
        assert trial.trace.find(ON, mark) >= 0, trial.trace[mark:]
        os.write(pager.master, b"y")
        ended(trial, 0, b"yes\r\n", enters=2)


def renderer_lost():
    # Listing the owner's children requires ordinary process access.
    with run() as trial:
        shown(trial)
        child, = subprocess.check_output(["pgrep", "-P", str(trial.child.pid)], timeout=2).split()
        os.kill(int(child), signal.SIGKILL)
        errors = ended(trial, 2, b"")
        assert b"renderer failed" in errors, errors


def unavailable():
    # Without a foreground terminal the question goes to stderr, nothing else.
    result = subprocess.run([pager.binary, QUESTION], stdin=subprocess.DEVNULL,
                            capture_output=True, timeout=4)
    assert result.returncode == 2, result
    assert result.stdout == b"" and result.stderr.startswith(QUESTION.encode() + b"\n"), result
    with run(settings=dict(TERM="dumb")) as trial:
        errors = trial.collect(2)
        assert trial.trace == b"" and b"no foreground terminal" in errors, (trial.trace, errors)
    for args in [[], ["--timeout", "0", "Go?"], ["--timeout"]]:
        result = subprocess.run([pager.binary, *args], capture_output=True, timeout=4)
        assert result.returncode == 2 and b"usage" in result.stderr, result


def exercise():
    answers()
    delivered_controls()
    decoded_input()
    expiry()
    sizes()
    suspended()
    unavailable()
    if sys.argv[2:] == ["--require-device"]:
        renderer_lost()


if __name__ == "__main__":
    pager.suite(exercise)
