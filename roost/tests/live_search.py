#!/usr/bin/env python3
"""Drive live search through a private PTY. Add --measure for a 60 MiB line."""
import json
import os
from pathlib import Path
import shutil
import signal
import sys
import time


def history():
    query = os.environ["ROOST_QUERY"]

    def emit(kind, text, index):
        print(json.dumps(dict(kind=kind, text=text, thread=os.environ["ROOST_THREAD"],
                              turn=f"turn-{index}", id=f"id-{index}")), flush=True)

    if query == "blocked":
        Path("worker").write_text(str(os.getpid()))
        signal.alarm(12)
        emit("agent", "blocked old search", "old")
        signal.pause()
    elif query == "anchor":
        emit("agent", "anchor streaming", "first")
        chunk = b"x" * 65536
        out = sys.stdout.buffer
        out.write(b'{"kind":"agent","text":"')
        for _ in range(60 * 16):
            out.write(chunk)
        out.write(b'anchor tail","turn":"huge","id":"end"}\n')
    elif query == "mark":
        for n in range(49):
            emit("you", f"mark question {n}", n)
        emit("agent", "mark response", 50)
        emit("command", "mark build", 51)
    else:
        raise AssertionError(query)


if os.environ.get("ROOST_OPERATION") == "search":
    history()
    sys.exit(0)

sys.path.insert(0, str(Path(__file__).resolve().parent))
import smoke


def measure(view):
    sys.path.insert(0, str(smoke.root / "research"))
    from typing_latency import child, sample
    renderer = child(child(view.p.pid))
    samples = [sample(renderer)[1]]
    view.send(b"\x06anchor")
    view.expect(b"anchor streaming")
    timings = []
    for _ in range(16):
        for key, pos in [(b"\x01", 4), (b"\x05", 10)]:
            start = time.perf_counter_ns()
            view.send(key)
            view.expect(f"\x1b[2;{pos}H\x1b[?25h".encode())
            timings.append((time.perf_counter_ns() - start) / 1e6)
            samples.append(sample(renderer)[1])
    view.expect(b"anchor tail")
    samples.append(sample(renderer)[1])
    print("60 MiB, 32 caret moves, PTY median / max ms", sorted(timings)[15],
          max(timings), "renderer before / max sampled KiB", samples[0], max(samples))
    view.send(b"\x1b")
    view.expect(b"draft retained")


def host_history():
    """Search a real host export backed by the local Claude fixture."""
    smoke.directory.mkdir(mode=0o700)
    smoke.env.pop("ROOST_HISTORY", None)
    smoke.env.update(ROOST_PROVIDER=str(smoke.root / "plugins/claude"),
                     ROOST_CLAUDE=str(smoke.root / "tests/fake_claude.py"))
    try:
        smoke.cli("ask", "sample")
        smoke.check(1, "Reply to sample")
        view = smoke.Terminal("attach", "1")
        view.expect(b"Reply to sample")
        view.send(b"still composing\x06sample")
        view.expect(b"1/2")
        view.send(b"\x1b[B\r")
        view.expect(b"History  2/2")
        view.send(b"\r")
        view.expect(b"still composing")
        view.send(b"\x15")
        view.detach()
        print("History streamed directly from host, selected result opened in transcript OK")
    finally:
        smoke.cli("stop", "--force")
        shutil.rmtree(smoke.directory)


def test():
    smoke.directory.mkdir(mode=0o700)
    smoke.env.update(ROOST_HISTORY=str(Path(__file__).resolve()), PYTHONDONTWRITEBYTECODE="1")
    try:
        smoke.cli("ask", "seed")
        smoke.check(1, "Completed seed")
        smoke.cli("name", "1", "Finch")
        view = smoke.Terminal("attach", "1")
        view.expect(b"Finch")
        view.send(b"draft retained\x06blocked")
        view.expect(b"blocked old search")
        worker = int((smoke.directory/"worker").read_text())
        view.send(b"\x15mark")
        view.expect(b"1/48+")
        deadline = time.monotonic()+2
        while time.monotonic()<deadline:
            try:
                os.kill(worker, 0)
            except ProcessLookupError:
                break
            time.sleep(.01)
        else:
            raise AssertionError("stale history helper still alive")
        view.send(b"\t")
        view.expect(b"User")
        view.expect(b"mark question")
        view.send(b"\t")
        frame = view.expect(b"mark response")
        assert b"blocked old" not in frame
        view.send(b"\t")
        view.expect(b"mark build")
        view.send(b"\r")
        view.expect(b"History  1/1")
        view.send(b"\x1b")
        view.expect(b"draft retained")
        view.send(b"\x06\x10Fin")
        view.expect(b"#1  Finch")
        view.send(b"\x1b")
        view.expect(b"draft retained")
        if "--measure" in sys.argv:
            measure(view)
        view.send(b"\x15")
        view.detach()
        assert "draft retained" not in smoke.cli("show", "1")
        print("Live previews, speaker filters before limits, stale cancellation and draft retention OK")
    finally:
        smoke.cli("stop", "--force")
        shutil.rmtree(smoke.directory)


if __name__ == "__main__":
    assert __debug__
    test()
    host_history()
