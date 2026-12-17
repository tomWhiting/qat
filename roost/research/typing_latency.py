"""macOS, from roost: ROOST_TEST_BINARY=target/release/roost python3 -IB research/typing_latency.py

Compare settled conversations via the private foreground terminal and fake peer
from smoke.py. Times end at the expected PTY bytes, before display by an emulator.
CPU and bytes cover each phase including clears. Latencies exclude clears.
"""
import ctypes
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import struct
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
import smoke

if not __debug__ or sys.platform != "darwin":
    raise SystemExit("Run on macOS with assertions enabled")

# Same Darwin rusage_info_v4 fields and Mach tick conversion as qat/research/runtime.py.
lib = ctypes.CDLL(None, use_errno=True)
base = (ctypes.c_uint32 * 2)()
if lib.mach_timebase_info(base):
    raise RuntimeError("mach_timebase_info failed")
ms_per_tick = base[0] / base[1] / 1e6


def child(pid):
    children = (ctypes.c_int * 4)()
    assert lib.proc_listchildpids(pid, children, ctypes.sizeof(children)) == 1
    assert children[0] > 0
    return children[0]


def sample(pid):
    buf = ctypes.create_string_buffer(512)
    if lib.proc_pid_rusage(pid, 4, buf):
        raise OSError(ctypes.get_errno(), "proc_pid_rusage")
    usage = struct.unpack_from("16x8Q", buf)
    return usage[0] + usage[1], usage[6] // 1024, usage[7] // 1024


def measure(terminal, processes, name, actions):
    before = [sample(pid) for pid in processes.values()]
    times = []
    clears = 0
    size = 0
    for keys, marker, required in actions:
        start = time.perf_counter_ns()
        terminal.send(keys)
        output = terminal.expect(marker)
        elapsed = (time.perf_counter_ns() - start) / 1e6
        if keys == b"\x15":
            clears += 1
        else:
            times.append(round(elapsed, 3))
        assert required in output, (keys[:20], output[-400:])
        size += len(output)
    after = [sample(pid) for pid in processes.values()]
    result = dict(action=name, count=len(times), clears=clears,
                  median_ms=round(statistics.median(times), 3),
                  p95_ms=sorted(times)[-1 - len(times) // 20], max_ms=max(times),
                  pty_bytes=size, samples_ms=times)
    for role, a, b in zip(processes, before, after):
        result[role] = dict(cpu_ms=round((b[0] - a[0]) * ms_per_tick, 3),
                            rss_kib=b[1], footprint_kib=b[2])
    return result


def events():
    state, *items = map(json.loads, smoke.cli("events", "1", "--once").splitlines())
    assert state["state"] == "ready" and not state["evicted"], state
    return [item["text"] for item in items]


def settled(reply):
    # The fake peer emits item/completed just before turn/completed.
    end = time.monotonic() + 5
    while time.monotonic() < end:
        body = smoke.cli("show", "1")
        if body.startswith("#1   ready ") and body.endswith("agent  " + reply):
            return
    raise AssertionError(body[-200:])


def seed(turns):
    expected = []
    for i in range(245 - turns, 245):
        prompt = f"Record {i:03} " + "some plain text " * 24 + "last line"
        reply = f"Completed {prompt} 🪶"
        if not expected:
            assert smoke.cli("ask", prompt) == "1"
        else:
            smoke.cli("send", "1", prompt)
        settled(reply)
        expected.extend([prompt, reply])
    assert events() == expected
    return expected


inverse = b"\x1b[7m \x1b[27m"
indent = " ▌ ".encode()


def edit(native, keys, line):
    row = b"\x1b[21;1H"
    if native:
        # All measured final lines are ASCII and the three-cell indent starts at 1.
        cursor = f"\x1b[21;{4 + len(line)}H\x1b[?25h".encode()
        return keys, cursor, row + b"\x1b[2K" + indent + line + b" "
    return keys, indent + line + inverse, row


def typing_actions(native):
    # Back-to-back individual keys. Require the full prefix and caret on row 21.
    for _ in range(2):
        draft = b""
        for key in b"abcdefghij" * 8:
            draft += bytes([key])
            yield edit(native, draft[-1:], draft)
        yield edit(native, b"\x15", b"")


def scroll_actions():
    # The status line is emitted after the transcript on both transitions.
    for _ in range(10):
        yield b"\x1b[5~", b"Reading history", b"Completed Record 243"
        yield b"\x1b[6~", b"Message agent", b"Completed Record 244"


def run(host, turns):
    expected = seed(turns)
    terminal = smoke.Terminal("attach", "1")
    try:
        initial = terminal.expect(b"F1 help", plain=True)
        assert b"Completed Record 244" in initial and indent in initial
        native = indent + inverse not in initial
        owner = child(terminal.p.pid)
        processes = dict(host=host.pid, owner=owner, renderer=child(owner))
        results = []
        if "--record" in sys.argv:
            terminal.send(b"\x0b")
            terminal.expect(b"Timing capture")

        def trace(name, actions):
            results.append(measure(terminal, processes, name, actions))

        trace("keys", typing_actions(native))
        if turns > 1:
            trace("page_up_down", scroll_actions())
        burst = b"rapidinput" * 8
        trace("burst", [edit(native, burst, burst), edit(native, b"\x15", b"")] * 10)
        # Only the last line reaches this column, even over multiple frames.
        last = b"end of the long paste"
        paste = b"single paste\n" * 77 + last
        trace("paste", [edit(native, b"\x1b[200~" + paste + b"\x1b[201~", last)])
        terminal.send(b"\r")
        reply = "Completed " + paste.decode() + " 🪶"
        settled(reply)
        assert events() == expected + [paste.decode(), reply]
        terminal.detach()
        if "--record" in sys.argv:
            path,=(smoke.directory/".roost").glob("perf-*.jsonl")
            raw=path.read_text()
            assert "Record 244" not in raw and "rapidinput" not in raw
            records=[json.loads(row) for row in raw.splitlines()]
            assert records[-1]==dict(event="end",dropped=0)
            frames=[r for r in records if r["event"]=="frame"]
            assert len(frames)>=160
            assert frames[0]["items"]==len(expected)
            assert all(not r["wrapped"] for r in frames[:160])
            assert any(r["wire_bytes"] for r in frames)
            assert "Worst input frame" in smoke.cli("timings")
    finally:
        if terminal.p.poll() is None:
            os.close(terminal.s)
            os.close(terminal.m)
            terminal.p.wait(timeout=5)
    return dict(native_cursor=native, items=len(expected), text_bytes=sum(len(s.encode()) for s in expected),
                paste_bytes=len(paste), results=results)


def trial(turns):
    home = smoke.directory
    home.mkdir(mode=0o700)
    host = subprocess.Popen([smoke.binary, "serve"], cwd=home, env=smoke.env,
                            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
    socket = home / ".roost/host.sock"
    try:
        deadline = time.monotonic() + 10
        while not socket.exists():
            assert host.poll() is None and time.monotonic() < deadline
            time.sleep(.01)
        result = run(host, turns)
    finally:
        if host.poll() is None:
            if socket.exists():
                smoke.cli("stop", "--force")
            else:
                host.terminate()
            host.wait(timeout=5)
    assert host.returncode == 0
    shutil.rmtree(home)
    print(json.dumps(result), flush=True)


if __name__ == "__main__":
    print(json.dumps(dict(binary=str(smoke.binary), platform=platform.platform(),
                          recording="--record" in sys.argv, load=os.getloadavg(), geometry="96x22",
                          sha256=hashlib.sha256(smoke.binary.read_bytes()).hexdigest())), flush=True)
    for count in (1, 245):
        trial(count)
