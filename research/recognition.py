"""R41. Compare identical bytes across every single delivery cut on a FIFO."""
import fcntl
import os
from pathlib import Path
import struct
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
import pager


def capture(data, cut, mono=False):
    with os.fdopen(os.open("probe", os.O_RDONLY | os.O_NONBLOCK), "rb") as reader:
        with open("probe", "wb", buffering=0) as writer:
            assert writer.write(data[:cut]) == cut
            with pager.run("--no-config", "--paging=never", "probe", mono=mono) as trial:
                # Only the child drains the prefix. FIONREAD reaching zero
                # has no wakeup of its own when the child buffers the line.
                trial.observe(lambda: not struct.unpack(
                    "i", fcntl.ioctl(reader, termios.FIONREAD, bytes(4)))[0],
                    probe_interval=0.05)
                if cut < len(data):
                    assert writer.write(data[cut:]) == len(data) - cut
                writer.close()
                trial.finish(None)
                return bytes(trial.trace)


def compare():
    os.mkfifo("probe")
    changed = 0
    for data, mono in [
        (b"#!/usr/bin/python3\nprint(1)\n", False),
        (b"#!/usr/bin/pyxtra\nprint(1)\n", False),
        (b"A\0B", False), (b"A\0B", True),
        (b"A\x1b[2JB", False), (b"A\x1b[2JB", True),
    ]:
        whole = capture(data, len(data), mono)
        if data.startswith(b"#!"):
            assert pager.CSI.sub(b"", whole) == data.replace(b"\n", b"\r\n")
            assert (b"38;2;" in whole) == (b"python3" in data)
        elif b"\x1b" in data:
            assert whole == b"A^[[2JB"
        elif mono:
            assert whole == b"A^@B"
        else:
            assert b"binary data" in whole
        different = {}
        for cut in range(1, len(data)):
            split = capture(data, cut, mono)
            if split != whole:
                different.setdefault(split, []).append(cut)
                changed += 1
        print(data, mono, whole, different, file=report, flush=True)
    assert not changed, f"{changed} delivery cuts changed output"


if __name__ == "__main__":
    report = os.fdopen(os.dup(2), "w")
    pager.suite(compare)
