#!/usr/bin/env python3
"""Mac PTY. Time quiet listening and Finish to visible insertion with no audio."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import statistics
import sys
import time

if os.environ.get("ROOST_HELD_TAKE") and os.environ.get("ROOST_SLOT"):
    with socket.socket(socket.AF_UNIX) as s:
        s.connect("ready.sock")
        assert sys.stdin.readline() == "\n"
        if os.environ["ROOST_HELD_TAKE"] == "--stall":
            s.sendall(b"F")
            s.recv(1)  # Stay blocked after Finish until the job deadline.
        print("the blue boat", flush=True)
    raise SystemExit(0)

sys.path.insert(0, str(Path(__file__).resolve().parent))
from typing_latency import smoke, sample, child, ms_per_tick


def deadline(term, peer, stall):
    start = time.monotonic()
    peer.settimeout(310)
    if stall:
        assert peer.recv(1) == b"F"
    assert peer.recv(1) == b""
    elapsed = time.monotonic() - start
    if stall:
        term.expect(b"Helper timed out")
        assert 298 < elapsed < 305
        term.send(b"\x13")
        term.expect(b"1 stashed")
        term.send(b"\x13")
        term.expect(b"keep this")
    else:
        output = term.expect(b"the blue boat")
        assert b"Dictated into slot 1" in output and 268 < elapsed < 275
    return dict(case="stall" if stall else "auto_finish", elapsed_s=elapsed)


def measure(term, listener, mode):
    worker = child(child(term.p.pid))
    limit = mode in ("--limit", "--stall")
    times = []
    if mode == "--stall":
        term.send(b"keep this")
        term.expect(b"keep this")
    for i in range(1 if limit else 41):
        term.send(b"\x17d")
        term.expect(b"Dictating")
        with listener.accept()[0] as peer:
            if limit:
                result = deadline(term, peer, mode == "--stall")
            else:
                if i == 0:
                    before = sample(worker)
                    time.sleep(int(mode))  # measured idle interval only
                    after = sample(worker)
                start = time.perf_counter_ns()
                term.send(b"\x17d")
                output = term.expect(b"the blue boat")
                times.append((time.perf_counter_ns() - start) / 1e6)
                assert b"Dictated into slot 1" in output
        term.send(b"\x15")
        term.expect(b"\x1b[21;4H\x1b[?25h")
    if limit:
        return result
    return dict(idle_s=int(mode), cpu_ms=(after[0] - before[0]) * ms_per_tick,
                rss_kib=after[1], footprint_kib=after[2], samples=len(times) - 1,
                p50_ms=statistics.median(times[1:]), p95_ms=sorted(times[1:])[37])


def run(mode):
    digest = hashlib.sha256(smoke.binary.read_bytes()).hexdigest()
    smoke.directory.mkdir(mode=0o700)
    os.chdir(smoke.directory)
    smoke.env.update(ROOST_STT=str(Path(__file__).resolve()), ROOST_HELD_TAKE=mode)
    smoke.cli("start")
    try:
        assert smoke.cli("ask", "first") == "1"
        smoke.check(1, "Completed first")
        term = smoke.Terminal("attach", "1")
        term.expect(b"1/1")
        with socket.socket(socket.AF_UNIX) as listener:
            listener.bind("ready.sock")
            listener.listen(1)
            listener.settimeout(5)
            result = measure(term, listener, mode)
        term.detach()
        history = smoke.cli("show", "1")
        assert "the blue boat" not in history and "keep this" not in history
        print(json.dumps(dict(sha256=digest, **result)))
    finally:
        smoke.cli("stop", "--force")
    os.chdir(smoke.root)
    shutil.rmtree(smoke.directory)


if __name__ == "__main__":
    assert __debug__
    run(sys.argv[1] if len(sys.argv) > 1 else "5")
