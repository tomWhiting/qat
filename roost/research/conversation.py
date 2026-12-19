#!/usr/bin/env python3
"""Open one large conversation through a stand-in backend and measure Roost.

From roost, on macOS:
  ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py [--files|--mixed] COUNT HUGE_MIB

The backend sends COUNT short messages with one HUGE_MIB message in the middle.
With --files every message is an `item` naming a file and a byte range. Without
it every message is an `item` carrying text. With --mixed the short messages
carry text and the long one names a file, as a recording backend sends them. Peak figures are each process's
lifetime maximum physical footprint from proc_pid_rusage, in KiB.
"""
import ctypes
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import time

FIRST, MIDDLE, LAST = "huge-first-line", "needle-in-the-middle", "huge-last-line"


def text(i):
    return f"message {i} of the fixture\nwith a second line"


def write_huge(path, size):
    """Markdown-like lines of about 60 bytes with three distinct markers."""
    with open(path, "wb") as out:
        out.write(f"{FIRST}\n".encode())
        written, n = len(FIRST) + 1, 0
        block = []
        while written < size:
            line = f"line {n:09} of one long recorded answer, kept as a file.\n"
            if written < size // 2 <= written + len(line):
                line = f"{MIDDLE} {n}\n"
            block.append(line)
            written += len(line)
            n += 1
            if len(block) == 4096:
                out.write("".join(block).encode())
                block.clear()
        out.write("".join(block).encode())
        out.write(LAST.encode())


def backend():
    files = os.environ.get("READS_FILES") == "1"
    mixed = os.environ.get("READS_FILES") == "2"
    count = int(os.environ["READS_COUNT"])
    store = Path(os.environ["READS_STORE"])
    Path("host.pid").write_text(str(os.getppid()))

    def emit(**data):
        print(json.dumps(data), flush=True)

    emit(version=1, provider="reads", capabilities=["resume"])
    for line in sys.stdin:
        op = json.loads(line)
        if op["op"] != "send":
            continue
        run = op["run"]
        emit(event="session", run=run, thread="reads-1")
        out = sys.stdout
        for i in range(count):
            if i == count // 2:
                huge = store / "huge"
                if files or mixed:
                    emit(event="item", kind="agent", id="huge", run=run, file=str(huge),
                         start=0, end=huge.stat().st_size)
                else:
                    out.write('{"event":"item","kind":"agent","id":"huge","run":%s,"text":'
                              % json.dumps(run))
                    out.write(json.dumps(huge.read_text()))
                    out.write("}\n")
                    out.flush()
            if files:
                path = store / f"m{i}"
                emit(event="item", kind="agent", id=f"m{i}", run=run, file=str(path),
                     start=0, end=path.stat().st_size)
            else:
                emit(event="item", kind="agent", id=f"m{i}", run=run, text=text(i))
        emit(event="done", run=run)


def footprint(pid):
    lib = ctypes.CDLL(None, use_errno=True)
    buf = ctypes.create_string_buffer(512)
    if lib.proc_pid_rusage(pid, 4, buf):
        raise OSError(ctypes.get_errno(), "proc_pid_rusage")
    usage = struct.unpack_from("16x29Q", buf)
    rss = int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(pid)]))
    return dict(rss_kib=rss, footprint_kib=usage[7] // 1024, peak_footprint_kib=usage[28] // 1024)


def children(pid):
    table = subprocess.check_output(["ps", "-axo", "pid=,ppid="], text=True)
    return [int(a) for a, b in (row.split() for row in table.splitlines()) if int(b) == pid]


def drive(files, count, huge_bytes):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
    import smoke
    smoke.directory.mkdir(mode=0o700)
    store = smoke.directory / "store"
    store.mkdir()
    for i in range(count):
        (store / f"m{i}").write_text(text(i))
    write_huge(store / "huge", huge_bytes)
    smoke.env.update(ROOST_PROVIDER=str(Path(__file__).resolve()), READS_COUNT=str(count),
                     READS_STORE=str(store), READS_FILES=str(int(files)))
    result = dict(files=files, count=count, huge_bytes=(store / "huge").stat().st_size)
    try:
        started = time.monotonic()
        smoke.cli("ask", "seed")
        deadline = time.monotonic() + 120
        while json.loads(smoke.cli("list", "--json"))["slots"][0]["state"] != "ready":
            assert time.monotonic() < deadline
            time.sleep(.05)
        result["loaded_s"] = round(time.monotonic() - started, 2)
        host = int((smoke.directory / "host.pid").read_text())
        shown = subprocess.run([smoke.binary, "show", "1"], cwd=smoke.directory, env=smoke.env,
                               capture_output=True, timeout=120).stdout.decode()
        result["show_bytes"] = len(shown)
        result["short_messages_shown"] = sum(f"message {i} of the fixture" in shown
                                             for i in range(count))
        result["clip_markers"] = shown.count("[item clipped]")
        result["huge_markers_in_show"] = [m in shown for m in (FIRST, MIDDLE, LAST)]

        view = smoke.Terminal("attach", "1")
        steps = {}

        def step(name, keys, needle, wait=20):
            # Leave nothing from the step before for this one to match.
            import select
            while keys and select.select([view.m], [], [], .15)[0]:
                os.read(view.m, 65536)
            begin = time.monotonic()
            if keys:
                view.send(keys)
            try:
                end = time.monotonic() + wait
                seen = b""
                while needle.encode() not in seen:
                    assert time.monotonic() < end
                    try:
                        seen += view.expect(needle.encode(), plain=True)
                    except AssertionError:
                        if view.p.poll() is not None:
                            raise
                steps[name] = round(time.monotonic() - begin, 3)
            except AssertionError:
                steps[name] = "not shown"
                if "READS_DEBUG" in os.environ:
                    import re
                    print(name, re.sub(rb"\x1b\[[0-9;?]*[a-zA-Z]", b"|", view.output).decode(errors="replace"), file=sys.stderr)

        step("open_at_newest", b"", f"message {count - 1} of the fixture")
        # Shift-PageUp jumps to the oldest row where the view offers it.
        step("jump_to_oldest", b"\x1b[5;2~", "message 0 of the fixture", wait=6)
        step("follow_newest", b"\x1b[F", f"message {count - 1} of the fixture", wait=6)
        # Search for each end and the middle of the long message, then open
        # the hit in the conversation and require the text on screen there.
        for name, marker in (("middle", MIDDLE), ("last", LAST), ("first", FIRST)):
            step(f"search_{name}_of_huge", b"\x06\x15" + marker.encode(), "1/1", wait=30)
            step(f"list_{name}_hit", b"\r", "History  1/1", wait=5)
            step(f"show_{name}_of_huge_in_conversation", b"\r", marker, wait=30)
        # From the first line of the long message, page down into its text.
        step("page_down_inside_huge", b"\x1b[6~", "line 000000020 of one long", wait=6)
        view.send(b"\x1b[F")
        time.sleep(.3)
        result["steps_s"] = steps
        owner = children(view.p.pid)[0]
        result["daemon"] = footprint(host)
        result["terminal_owner"] = footprint(owner)
        result["terminal_renderer"] = footprint(children(owner)[0])
        view.send(b"\x15")
        view.detach()
    finally:
        smoke.cli("stop", "--force", ok=None) if False else subprocess.run(
            [smoke.binary, "stop", "--force"], cwd=smoke.directory, env=smoke.env,
            capture_output=True)
        shutil.rmtree(smoke.directory)
    print(json.dumps(result, indent=1))


if __name__ == "__main__":
    if "READS_COUNT" in os.environ and len(sys.argv) == 1:
        backend()
    else:
        args = [a for a in sys.argv[1:] if not a.startswith("--")]
        how = 2 if "--mixed" in sys.argv else int("--files" in sys.argv)
        drive(how, int(args[0]), int(float(args[1]) * (1 << 20)))
