#!/usr/bin/env python3
"""Time a cold jump to the end of one item kept in a file: plain first, then drawn from its state.

Usage: walk.py GIB prose|code. Writes GIB of text under target/ and removes it."""
import json
import shutil
import subprocess
import sys
import time
from pathlib import Path
tests = Path(__file__).resolve().parents[1] / "tests"
sys.path.insert(0, str(tests))
import reads, smoke
from tools import View
gib, kind = float(sys.argv[1]), sys.argv[2]
smoke.directory.mkdir(mode=0o700)
store = smoke.directory / "store"; store.mkdir()
smoke.env.update(ROOST_PROVIDER=str(tests / "reads.py"), READS_STORE=str(store))
try:
    line = {"prose": "prose line of an ordinary long answer, sixty-four bytes to a line\n"[-64:],
            "code": "value_of_x = compute(1, 'two', [3.0])  # sixty-four bytes of code\n"[-64:]}[kind]
    assert len(line) == 64
    chunk = line * (1 << 14)
    with open(store / "fenced", "w") as f:
        f.write("fence-first-line\n" + ("\x60\x60\x60python\n" if kind == "code" else ""))
        for _ in range(int(gib * 1024)):
            f.write(chunk)
        f.write(("" if kind == "code" else "\x60\x60\x60python\n") + "x = 1\n" * 40 + "fence-last-line\n\x60\x60\x60")
    t = time.monotonic()
    smoke.cli("ask", "far")
    deadline = time.monotonic() + 120
    while json.loads(smoke.cli("list", "--json"))["slots"][0]["state"] != "ready":
        assert time.monotonic() < deadline; time.sleep(.05)
    print(f"{gib} GiB {kind}: host ready after {time.monotonic() - t:.2f} s", flush=True)
    t = time.monotonic()
    view = View("attach", "1")
    plain = boxed = None
    while boxed is None:
        shown = "\n".join(view.lines(settle=.02))
        now = time.monotonic() - t
        if plain is None and "fence-last-line" in shown: plain = now
        if "│ fence-last-line" in shown: boxed = now
        assert now < 300, shown[-300:]
    print(f"  last line shown after {plain:.2f} s, drawn from its state after {boxed:.2f} s", flush=True)
    for row in subprocess.run(["ps", "-axo", "rss=,time=,command="], capture_output=True, text=True).stdout.splitlines():
        if str(smoke.binary) in row: print("  ", row.strip()[:70] + " …" + row.strip()[-18:])
    # Back to the oldest row and to the end again: checkpoints make it near.
    view.send(b"\x1b[5;2~"); view.until("fence-first-line")
    t = time.monotonic(); view.send(b"\x1b[F")
    while "│ fence-last-line" not in "\n".join(view.lines(settle=.02)): assert time.monotonic() - t < 300
    print(f"  to the start and back to the end: {time.monotonic() - t:.2f} s", flush=True)
    view.send(b"\x15"); view.detach()
finally:
    subprocess.run([smoke.binary, "stop", "--force"], cwd=smoke.directory, env=smoke.env, capture_output=True)
    shutil.rmtree(smoke.directory)
