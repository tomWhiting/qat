"""Paired whole-process smoke comparison of the two local release binaries."""
import hashlib
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import perf_counter_ns


def sample(argv):
    start = perf_counter_ns()
    pid = os.posix_spawn(argv[0], argv, os.environ, file_actions=[
        (os.POSIX_SPAWN_OPEN, 1, os.devnull, os.O_WRONLY, 0)
    ])
    _, status, usage = os.wait4(pid, 0)
    elapsed = perf_counter_ns() - start
    if status != 0:
        raise RuntimeError((argv, status))
    return elapsed / 1e6, usage.ru_maxrss


def compare(before, after, file, options, expected=None):
    commands = [[exe, *options, str(file)] for exe in (before, after)]
    digests = [hashlib.sha256(subprocess.check_output(argv)).digest() for argv in commands]
    for argv, digest in zip(commands, digests):
        print(argv[0], digest.hex())
    if expected is None:
        if digests[0] != digests[1]:
            raise ValueError("ordinary output changed")
    elif digests[1] != hashlib.sha256(expected).digest():
        raise ValueError("incorrect candidate bytes")
    timings = [[], []]
    for trial in range(6):
        for index in (trial % 2, 1 - trial % 2):
            timings[index].append(sample(commands[index]))
    print(file.name, options, file.stat().st_size, "median ms, peak RSS (native units)")
    for argv, records in zip(commands, timings):
        print(argv[0], *map(median, zip(*records)))


if __name__ == "__main__":
    old, new = sys.argv[1:]
    os.environ["COLORTERM"] = "truecolor"
    with TemporaryDirectory() as tmp:
        short = Path(tmp) / "lines.rs"
        short.write_bytes(b"let x = 123; // abc\n" * 262144)
        long = Path(tmp) / "long.rs"
        long.write_bytes(b"//" + b"x" * (8 << 20) + b"fn f() {}\n")
        compare(old, new, short, [], short.read_bytes())
        compare(old, new, short, ["--color=always"])
        comment = b"\x1b[0;3;38;2;110;115;130m" + long.read_bytes()[:-1] + b"\x1b[0m\n"
        compare(old, new, long, ["--color=always"], comment)
