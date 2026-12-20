#!/usr/bin/env python3
"""Open one large conversation through a stand-in backend and measure Roost.

From roost, on macOS:
  ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py [--files|--mixed] [--sparse] COUNT HUGE_MIB

The backend sends COUNT short messages with one HUGE_MIB message in the middle.
With --files every message is an `item` naming a file and a byte range. Without
it every message is an `item` carrying text. With --mixed the short messages
carry text and the long one names a file, as a recording backend sends them.
With --sparse the long message's file has its length, half a mebibyte of text at
each end and nothing between, so it can be terabytes long: nothing then searches
or exports it. Peak figures are each
process's lifetime maximum physical footprint from proc_pid_rusage, in KiB.

After the conversation has loaded, a second turn streams 20,000 deltas into one
reply. `loaded_s` and `stream_s` are the two measures of the live path.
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

    emit(version=1, provider="reads", capabilities=["resume", "references"])
    for line in sys.stdin:
        op = json.loads(line)
        if op["op"] == "reference":
            Path("kept").write_text(line)
            emit(event="control", run=op["run"], result="Kept")
            continue
        if op["op"] != "send":
            continue
        run = op["run"]
        emit(event="session", run=run, thread="reads-1")
        out = sys.stdout
        if op["text"] == "stream":
            for n in range(20000):
                out.write('{"event":"delta","kind":"agent","id":"reply","run":%s,"text":"delta %05d of a streamed reply\\n"}\n'
                          % (json.dumps(run), n))
            out.flush()
            emit(event="item", kind="agent", id="reply", run=run, text="the streamed reply, complete")
            emit(event="done", run=run)
            continue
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


def drive(files, count, huge_bytes, sparse=False):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
    import smoke
    smoke.directory.mkdir(mode=0o700)
    store = smoke.directory / "store"
    store.mkdir()
    for i in range(count):
        (store / f"m{i}").write_text(text(i))
    if sparse:
        write_huge(store / "ends", 1 << 20)
        ends = (store / "ends").read_bytes()
        with open(store / "huge", "wb") as out:
            out.truncate(huge_bytes)
            if huge_bytes >= len(ends):
                out.write(ends[:len(ends) // 2])
                out.seek(huge_bytes - len(ends) // 2)
                out.write(ends[len(ends) // 2:])
    else:
        write_huge(store / "huge", huge_bytes)
    smoke.env.update(ROOST_PROVIDER=str(Path(__file__).resolve()), READS_COUNT=str(count),
                     READS_STORE=str(store), READS_FILES=str(int(files)))
    result = dict(files=files, count=count, huge_bytes=(store / "huge").stat().st_size, sparse=sparse)

    def ready(limit):
        deadline = time.monotonic() + limit
        while json.loads(smoke.cli("list", "--json"))["slots"][0]["state"] != "ready":
            assert time.monotonic() < deadline
            time.sleep(.01)

    try:
        started = time.monotonic()
        smoke.cli("ask", "seed")
        ready(120)
        result["loaded_s"] = round(time.monotonic() - started, 2)
        result["items_per_s"] = round(count / result["loaded_s"])
        if not sparse:
            # Everything a search reads: each short message once and every
            # byte of the long one, in order.
            started = time.monotonic()
            export = subprocess.run([smoke.binary, "export", "1"], cwd=smoke.directory, env=smoke.env,
                                    capture_output=True, timeout=600).stdout
            result["export_s"] = round(time.monotonic() - started, 2)
            rows = [json.loads(row) for row in export.splitlines()]
            short = [row["text"] for row in rows if row["id"] != "huge" and row["kind"] == "agent"]
            result["short_messages_exported"] = len(set(short) & {text(i) for i in range(count)})
            result["short_rows_exported"] = len(short)
            pages = [row["text"] for row in rows if row["id"] == "huge"]
            result["huge_exported_exactly"] = "".join(reversed(pages)) == (store / "huge").read_text()
            del export, rows, short, pages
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
        # Page down from the oldest row and say how far two hundred pages go.
        step("jump_to_oldest_again", b"\x1b[5;2~", "message 0 of the fixture", wait=6)
        import re
        import select
        begin = time.monotonic()
        view.send(b"\x1b[6~" * 200)
        drawn, last = b"", begin
        while select.select([view.m], [], [], .5)[0]:
            drawn = (drawn + os.read(view.m, 65536))[-400000:]
            last = time.monotonic()
        found = [int(n) for n in re.findall(rb"message (\d+) of the fixture", drawn)]
        steps["two_hundred_pages_down"] = round(last - begin, 3)
        result["message_reached_by_200_pages"] = found[-1] if found else None
        step("follow_newest_again", b"\x1b[F", f"message {count - 1} of the fixture", wait=6)
        if not sparse:
            # Search for each end and the middle of the long message, then
            # open the hit in the conversation and require the text there.
            early = "message 3 of the fixture"
            for name, marker in (("middle", MIDDLE), ("last", LAST), ("first", FIRST), ("early_short", early)):
                step(f"search_{name}", b"\x06\x15" + marker.encode(), "1/1", wait=30)
                step(f"list_{name}_hit", b"\r", "History  1/1", wait=5)
                step(f"show_{name}_in_conversation", b"\r", marker, wait=30)
            # Keep the old short message that the last search opened.
            step("keep_old_message", b"\x17ckeep as touchstone\r", "Kept", wait=10)
            kept = smoke.directory / "kept"
            asked = json.loads(kept.read_text())["selection"] if kept.exists() else []
            result["kept_old_message"] = [part.get("text") for part in asked] == [text(3)]
            view.send(b"\x1b")
            step("show_first_again", b"\x06\x15" + FIRST.encode(), "1/1", wait=30)
            step("list_first_again", b"\r", "History  1/1", wait=5)
            step("open_first_again", b"\r", FIRST, wait=30)
            # From the first line of the long message, page down into its text.
            step("page_down_inside_huge", b"\x1b[6~", "line 000000020 of one long", wait=6)
        view.send(b"\x1b[F")
        time.sleep(.3)
        # The live path: a reply of twenty thousand deltas while a view follows.
        begin = time.monotonic()
        smoke.cli("send", "1", "stream")
        ready(120)
        result["stream_s"] = round(time.monotonic() - begin, 3)
        result["deltas_per_s"] = round(20000 / result["stream_s"])
        step("streamed_reply_shown", b"", "the streamed reply, complete", wait=10)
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
        drive(how, int(args[0]), int(float(args[1]) * (1 << 20)), "--sparse" in sys.argv)
