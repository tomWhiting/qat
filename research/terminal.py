"""R2. Measure terminal output on a private Unix PTY. Python 3.11+."""
import fcntl
import json
import os
from pathlib import Path
import select
import shutil
import struct
import subprocess
import sys
import termios
import time

LINE = b"fn a() {}\n"
ENTER = b"\x1b[?1049h"
LEAVE = b"\x1b[?1049l"


def observe(master, child, reader, writer, case):
    output = bytearray()
    sent = False

    def collect(seconds, *, live=False):
        nonlocal sent
        end = time.monotonic() + seconds
        while (remaining := end - time.monotonic()) > 0:
            done = child.poll() is not None
            if select.select([master], [], [], min(remaining, 0.02))[0]:
                output.extend(os.read(master, 4096))
                if len(output) > 65536:
                    raise RuntimeError("unexpectedly large output")
            elif done:
                return
            active = not (termios.tcgetattr(1)[3] & termios.ICANON)
            if active and ENTER in output and b"fn" in output and not sent:
                if live:
                    return
                os.write(master, b"q")
                sent = True
        if not live:
            raise TimeoutError(bytes(output))

    data = {"partial": b"fn a() {}", "line": LINE, "full": LINE * 6,
            "4": LINE * 4, "5": LINE * 5, "6": LINE * 6,
            "5-no-lf": (LINE * 5)[:-1]}[case]
    writer.write(data)
    writer.flush()
    before = None
    if case in ("partial", "line", "full"):
        deadline = time.monotonic() + 2
        while struct.unpack("i", fcntl.ioctl(reader, termios.FIONREAD, bytes(4)))[0]:
            if child.poll() is not None or time.monotonic() >= deadline:
                raise RuntimeError("input consumption not observed")
            select.select([], [], [], 0.005)
        collect(0.5, live=True)
        before = len(output)
    writer.close()
    collect(3)
    if child.wait() or b"fn" not in output:
        raise RuntimeError((child.args, bytes(output)))
    return dict(open_bytes=before, enter=ENTER in output, quit=sent,
                leave=LEAVE in output, trace=repr(bytes(output)))


def sample(master, cmd, case):
    termios.tcsetwinsize(1, (5, 40))
    initial = termios.tcgetattr(1)
    if not cmd:
        # Control. Change only ICANON and then restore the original settings.
        trial = initial.copy()
        trial[3] &= ~termios.ICANON
        termios.tcsetattr(1, termios.TCSANOW, trial)
        termios.tcsetattr(1, termios.TCSANOW, initial)
        result = {}
    else:
        env = dict(TERM="xterm-256color", LC_ALL="C", LESSHISTFILE="-",
                   PATH=os.defpath, COLORTERM="truecolor")
        r, w = os.pipe()
        with os.fdopen(r, "rb") as reader, os.fdopen(w, "wb") as writer:
            with subprocess.Popen(cmd, stdin=reader, env=env) as child:
                try:
                    result = observe(master, child, reader, writer, case)
                finally:
                    if child.poll() is None:
                        child.kill()
                        child.wait()
    final = termios.tcgetattr(1)
    result["diff"] = [i for i, pair in enumerate(zip(initial, final))
                      if pair[0] != pair[1]]
    result["lflag_xor"] = hex(initial[3] ^ final[3])
    if not final[3] & termios.ICANON:
        raise RuntimeError("left noncanonical")
    os.write(master, b"probe\n")
    if not select.select([0], [], [], 1)[0] or os.read(0, 128) != b"probe\n":
        raise RuntimeError("canonical sentinel failed")
    result["equal_after_input"] = initial == termios.tcgetattr(1)
    return result


def main():
    kat = str(Path(sys.argv[1]).resolve(strict=True))
    commands = {
        "control": [],
        "kat": [kat, "-l", "rust"],
        "plain": [kat, "--plain"],
        "less": [shutil.which("less"), "-FR"],
    }
    for name, cmd in commands.items():
        cases = ("partial", "line", "full", "4", "5", "6", "5-no-lf")
        for case in (cases if cmd else ("control",)):
            proc = subprocess.run(
                [sys.executable, "-I", __file__, "--sample", case, *cmd],
                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, timeout=7,
            )
            if proc.returncode:
                raise RuntimeError(proc.stdout.decode())
            print(name, case, json.loads(proc.stdout))


if __name__ == "__main__":
    if sys.argv[1] == "--sample":
        # Keep the session leader alive until the final termios readback.
        report = os.dup(1)
        master, slave = os.openpty()
        os.login_tty(slave)
        try:
            result = sample(master, sys.argv[3:], sys.argv[2])
        except Exception:
            import traceback
            os.write(report, traceback.format_exc().encode())
            sys.exit(1)
        os.write(report, json.dumps(result).encode())
    else:
        main()
