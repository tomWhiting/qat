#!/usr/bin/env python3
"""A stand-in backend names files and byte ranges. Roost reads them by position.

Run all cases, or name one: preview, files, mixed, stream, tools, refused.
"""
import json
import os
from pathlib import Path
import re
import shutil
import sys
import time

FIRST, MIDDLE, LAST = "long-first-line", "needle-in-the-middle", "long-last-line"
HEADER, TRAILER = "HEADER OUTSIDE THE RANGE\n", "\nTRAILER OUTSIDE THE RANGE\n"


def long_text():
    lines = [FIRST]
    for n in range(4200):
        lines.append(MIDDLE if n == 2100 else f"line {n:05} of one long recorded answer kept in a file")
    lines.append(LAST)
    return "\n".join(lines)


def output_text():
    lines = ["out-first-line"]
    for n in range(5000):
        lines.append("out-needle-in-the-middle" if n == 2500 else f"out {n:05} of the kept command output")
    lines.append("out-last-line")
    return "\n".join(lines)


def backend():
    store = Path(os.environ["READS_STORE"])

    def emit(**data):
        print(json.dumps(data), flush=True)

    emit(version=1, provider="reads", capabilities=["resume"])
    for line in sys.stdin:
        op = json.loads(line)
        if op["op"] != "send":
            continue
        run = op["run"]

        def item(key, **rest):
            emit(event="item", kind="agent", id=key, run=run, **rest)

        def kept(key, name, start=0, end=None):
            path = store / name
            item(key, file=str(path), start=start,
                 end=path.stat().st_size if end is None else end)

        emit(event="session", run=run, thread="reads-1")
        if op["text"] == "preview":
            item("before", text="settled text before the preview")
            item("commentary-1", text="a preview that is superseded")
            while not (store / "release").exists():
                time.sleep(.005)
            item("commentary-1", text="")
            item("answer", text="the final answer")
        elif op["text"].startswith("mixed "):
            # What a recording backend sends: short messages as text and a
            # long one as a file.
            first, last = map(int, op["text"].split()[1:])
            if first == 0:
                item("oldest", text="oldest-plain-text-message")
                kept("long", "long", len(HEADER), len(HEADER) + len(long_text().encode()))
            for i in range(first, last):
                item(f"t{i}", text=f"plain text message {i:04}")
        elif op["text"] == "stream":
            # A long reply streams as text, then arrives once as a file.
            lines = [f"streamed line {n:04} of a long reply\n" for n in range(2000)]
            for n in range(0, 2000, 50):
                emit(event="delta", kind="agent", id="answer", run=run, text="".join(lines[n:n + 50]))
            while not (store / "release").exists():
                time.sleep(.005)
            kept("answer", "answer")
        elif op["text"] == "vast":
            item("vast", file="/nowhere/at-all", start=0, end=2**64 - 1)
        elif op["text"] == "tools":
            path = store / "output"
            emit(event="tool", run=run, id="call-1", kind="command", name="Shell",
                 label="seq 1 5000", status="completed", parts=[["command", "seq 1 5000"]],
                 file=str(path), start=len(HEADER), end=len(HEADER) + len(output_text().encode()))
            item("answer", text="tools done")
        else:
            for i in range(40):
                if i == 20:
                    kept("long", "long", len(HEADER), len(HEADER) + len(long_text().encode()))
                kept(f"m{i}", f"m{i}")
            item("answer", text="a streamed preview of the answer")
            kept("answer", "answer")
        emit(event="done", run=run)


if "READS_STORE" in os.environ and len(sys.argv) == 1:
    backend()
    sys.exit(0)

sys.path.insert(0, str(Path(__file__).resolve().parent))
import smoke
from tools import View


def ready():
    deadline = time.monotonic() + 10
    while json.loads(smoke.cli("list", "--json"))["slots"][0]["state"] != "ready":
        assert time.monotonic() < deadline
        time.sleep(.02)


def preview(store):
    """An agent item replaced by nothing leaves the conversation."""
    smoke.cli("ask", "preview")
    view = View("attach", "1")
    view.until("a preview that is superseded")
    (store / "release").touch()
    shown = view.until("the final answer")
    assert "superseded" not in shown, shown
    headings = re.findall(r"agent  \d\d:\d\d", shown)
    assert len(headings) == 2, ("a withdrawn item still has a row", shown)
    ready()
    events = [json.loads(row) for row in smoke.cli("events", "1", "--once").splitlines()]
    texts = [e["text"] for e in events if e["event"] == "item" and e["kind"] == "agent"]
    assert texts == ["settled text before the preview", "the final answer"], texts
    shown = smoke.cli("show", "1")
    assert "superseded" not in shown and "agent  \n" not in shown + "\n", shown
    view.send(b"\x15")
    view.detach()
    print("Withdrawn agent preview removed from a live view, a later reader and show OK", flush=True)


def files(store):
    """Items kept in files: nothing cut, both ends, search, and an edit between draws."""
    for i in range(40):
        (store / f"m{i}").write_text(f"message {i} of the fixture\nsecond line of {i}")
    text = long_text()
    (store / "long").write_text(HEADER + text + TRAILER)
    assert len(text) > 3 * 64 * 1024
    (store / "answer").write_text("the recorded answer, first version")
    smoke.cli("ask", "files")
    ready()
    shown = smoke.cli("show", "1")
    assert "[item clipped]" not in shown and "evicted" not in shown, shown[-400:]
    assert "the recorded answer, first version" in shown and "streamed preview" not in shown
    # The export a search reads is the whole item, in order, and only the range.
    rows = [json.loads(row) for row in smoke.cli("export", "1").splitlines()]
    pages = [row["text"] for row in rows if row["id"] == "long"]
    assert len(pages) >= 4 and "".join(reversed(pages)) == text, len(pages)
    assert sum(row["id"].startswith("m") for row in rows) == 40

    view = View("attach", "1")
    shown = view.until("the recorded answer, first version")
    assert "streamed preview" not in shown, shown
    view.send(b"\x1b[5;2~")
    view.until("message 0 of the fixture")
    view.send(b"\x1b[F")
    view.until("the recorded answer, first version")

    def find(marker):
        view.send(b"\x06\x15" + marker.encode())
        view.until("1/1")
        view.send(b"\r")
        view.until("History  1/1")
        view.send(b"\r")
        deadline = time.monotonic() + 5
        while True:
            shown = view.text()
            if marker in shown and "History  1/1" not in shown:
                return shown
            assert time.monotonic() < deadline, (marker, shown)

    shown = find(MIDDLE)
    assert "line 02101 of one long" in shown, shown
    shown = find(LAST)
    assert "message 20 of the fixture" in shown and "TRAILER" not in shown, shown
    shown = find(FIRST)
    assert "line 00003 of one long" in shown, shown
    view.press(b"\x1b[A", b"\x1b[A", b"\x1b[A", b"\x1b[A")
    shown = view.text()
    assert "second line of 19" in shown and "HEADER" not in shown, shown
    assert len(re.findall(r"agent  \d\d:\d\d  · 221.5 KiB", shown)) == 1, shown
    # Page down across the end of the first page. The text carries on.
    boundary = text.encode()[:64 * 1024].count(b"\n") - 1
    view.send(b"\x1b[6~" * 60)
    deadline = time.monotonic() + 10
    while True:
        lines = view.lines()
        shown = [int(n) for n in re.findall(r"line (\d{5}) of one long", "\n".join(lines))]
        if shown and shown[0] < boundary < shown[-1]:
            break
        assert time.monotonic() < deadline and (not shown or shown[-1] < boundary), lines
        view.send(b"\x1b[6~")
    # One message: no heading, time or gap where one page ends and the next begins.
    body = lines[1:1 + len(shown)]
    assert shown == list(range(shown[0], shown[0] + len(shown))) and len(shown) >= 12, lines
    assert all(re.fullmatch(r"  line \d{5} of one long recorded answer kept in a file", row)
               for row in body), lines

    # The file changes between two draws. Same length, then too short.
    view.send(b"\x1b[F")
    view.until("the recorded answer, first version")
    answer = store / "answer"
    answer.write_text("the recorded answer, other version")
    later = time.time() + 5
    os.utime(answer, (later, later))
    view.send(b"\x1b[A")
    shown = view.until("the recorded answer, other version")
    assert "first version" not in shown, shown
    answer.write_text("gone")
    view.send(b"\x1b[B")
    shown = view.until("Cannot read bytes 0..34")
    assert "other version" not in shown and "first version" not in shown, shown
    # A pipe with no writer takes the file's place. The view must not wait on it.
    answer.unlink()
    os.mkfifo(answer)
    view.send(b"\x1b[F")
    view.until("not a regular file")
    view.send(b"still typing")
    view.until("still typing")
    view.send(b"\x15")
    view.detach()
    print("File-backed items: whole text exported, both ends shown, search opened in place, "
          "page end crossed, edit and short file noticed between draws OK", flush=True)


def find(view, marker):
    view.send(b"\x06\x15" + marker.encode())
    view.until("1/1")
    view.send(b"\r")
    view.until("History  1/1")
    view.send(b"\r")
    deadline = time.monotonic() + 5
    while True:
        shown = view.text()
        if marker in shown and "History  1/1" not in shown:
            return shown
        assert time.monotonic() < deadline, (marker, shown)


def mixed(store):
    """Short text items never push out an earlier file item or each other."""
    text = long_text()
    (store / "long").write_text(HEADER + text + TRAILER)
    for first, last in ((0, 513), (513, 4000)):
        if first:
            smoke.cli("send", "1", f"mixed {first} {last}")
        else:
            smoke.cli("ask", f"mixed {first} {last}")
        deadline = time.monotonic() + 20
        while f"plain text message {last - 1:04}" not in (shown := smoke.cli("show", "1")):
            assert time.monotonic() < deadline, shown[-300:]
            time.sleep(.05)
        ready()
        assert "evicted" not in shown and "oldest-plain-text-message" in shown, shown[:300]
        rows = [json.loads(row) for row in smoke.cli("export", "1").splitlines()]
        pages = [row["text"] for row in rows if row["id"] == "long"]
        assert "".join(reversed(pages)) == text, ("the file item left", len(pages), last)
        plain = {row["text"] for row in rows if row["id"].startswith("t")}
        assert plain == {f"plain text message {i:04}" for i in range(last)}, len(plain)
        view = View("attach", "1")
        view.until(f"plain text message {last - 1:04}")
        # Jump to the oldest row, then scroll down into the file item.
        view.send(b"\x1b[5;2~")
        shown = view.until("oldest-plain-text-message")
        assert FIRST in shown and "mixed 0 513" in shown, shown
        view.send(b"\x1b[6~")
        view.until("line 00012 of one long")
        view.send(b"\x1b[F")
        view.until(f"plain text message {last - 1:04}")
        assert "line 02101 of one long" in find(view, MIDDLE)
        find(view, "oldest-plain-text-message")
        assert "plain text message 0000" in find(view, "message 0000")
        view.send(b"\x1b[F\x15")
        view.detach()
    print("One file item then 513 and 4,000 text items: none left, oldest reached by jump, scroll and search OK",
          flush=True)


def stream(store):
    """A reply longer than one item's limit keeps showing its newest text while it streams."""
    lines = [f"streamed line {n:04} of a long reply\n" for n in range(2000)]
    (store / "answer").write_text("".join(lines) + "complete-last-line")
    assert len("".join(lines)) > 2 * 32 * 1024
    smoke.cli("ask", "stream")
    view = View("attach", "1")
    shown = view.until("streamed line 1999 of a long reply")
    assert "[item clipped]" not in shown, shown
    partial = smoke.cli("show", "1")
    assert "streamed line 1999" in partial and "[item clipped]" not in partial, partial[-300:]
    assert "only the newest text is held" in partial and "streamed line 0000" not in partial
    (store / "release").touch()
    shown = view.until("complete-last-line")
    assert "streamed line 1999 of a long reply" in shown, shown
    ready()
    # The complete item replaced the stream and all of it is reachable.
    view.send(b"\x1b[5;2~")
    shown = view.until("streamed line 0000 of a long reply")
    assert "newest text is held" not in shown, shown
    rows = [json.loads(row) for row in smoke.cli("export", "1").splitlines()]
    pages = [row["text"] for row in rows if row["id"] == "answer"]
    assert "".join(reversed(pages)) == "".join(lines) + "complete-last-line", len(pages)
    view.send(b"\x1b[F\x15")
    view.detach()
    print("A reply streamed past the item limit showed its newest text, then was replaced whole OK",
          flush=True)


def refused(store):
    """A range that no file holds is refused at once, however large it claims to be."""
    smoke.cli("ask", "vast")
    deadline = time.monotonic() + 8
    while (state := json.loads(smoke.cli("list", "--json"))["slots"][0]["state"]) != "error":
        assert time.monotonic() < deadline, state
        time.sleep(.02)
    shown = smoke.cli("show", "1")
    assert "provider item needs a regular file that holds start..end" in shown, shown
    print("An item naming no real file is refused at once and the host stays usable OK", flush=True)


def tools(store):
    """A call's output kept in a file: the record names it, the pane reads it by page."""
    text = output_text()
    assert len(text) > 2 * 64 * 1024
    (store / "output").write_text(HEADER + text + TRAILER)
    smoke.cli("ask", "tools")
    ready()
    shown = smoke.cli("show", "1")
    assert "out-first-line" in shown and "[item clipped]" not in shown, shown[-600:]
    assert "details shows all" in shown and "out-last-line" not in shown
    # The export a search reads: the record, then every page of the output.
    rows = [json.loads(row) for row in smoke.cli("export", "1").splitlines()]
    texts = [row["text"] for row in rows if row["id"] == "call-1"]
    assert texts[-1].startswith("Shell  seq 1 5000"), texts[-1][:80]
    # The record's row leaves the output to the pages, so a search finds each line once.
    assert "out-first-line" not in texts[-1] and "seq 1 5000" in texts[-1], texts[-1][:300]
    assert "".join(reversed(texts[:-1])) == text, len(texts)

    view = View("attach", "1")
    view.until("tools done")
    view.press(b"\x17k", b"\x0c")
    shown = view.until("Message details")
    assert "Enter whole output" in shown and "── command ──" in shown, shown
    view.send(b"\r")
    shown = view.until("out-first-line")
    assert "Output  ·  Shell  seq 1 5000" in shown and "HEADER" not in shown, shown
    view.send(b"\x1b[F")
    shown = view.until("out-last-line")
    assert "out 04999 of the kept" in shown and "TRAILER" not in shown, shown
    view.send(b"\x1b[5;2~")
    view.until("out-first-line")
    boundary = text.encode()[:64 * 1024].count(b"\n") - 1
    view.send(b"\x1b[6~" * 80)
    deadline = time.monotonic() + 10
    while True:
        lines = view.lines()
        shown = [int(n) for n in re.findall(r"out (\d{5}) of the kept", "\n".join(lines))]
        if shown and shown[0] < boundary < shown[-1]:
            break
        assert time.monotonic() < deadline and (not shown or shown[-1] < boundary), lines
        view.send(b"\x1b[6~")
    assert shown == list(range(shown[0], shown[0] + len(shown))) and len(shown) >= 18, lines
    view.send(b"\x1b")
    view.until("tools done")
    # Text at the head of the output is in the record's head and in the first page. One hit.
    shown = find(view, "out-first-line")
    if "Output  ·  Shell" in shown:
        view.send(b"\x1b")
    # A search hit deep in the output opens the pane at that line.
    view.send(b"\x06\x15out-needle-in-the-middle")
    view.until("1/1")
    view.send(b"\r")
    view.until("History  1/1")
    view.send(b"\r")
    shown = view.until("out 02501 of the kept")
    assert "Output  ·  Shell" in shown and "out-needle-in-the-middle" in shown, shown
    # The file changes between two draws.
    view.send(b"\x1b[F")
    view.until("out-last-line")
    path = store / "output"
    path.write_text(HEADER + text.replace("out-last-line", "out-LAST-edit") + TRAILER)
    later = time.time() + 5
    os.utime(path, (later, later))
    view.send(b"\x1b[A")
    shown = view.until("out-LAST-edit")
    assert "out-last-line" not in shown, shown
    path.write_text("gone")
    view.send(b"\x1b[B")
    shown = view.until("Cannot read bytes")
    assert "out-LAST-edit" not in shown, shown
    view.send(b"\x1b")
    view.send(b"\x1b[F")
    view.until("tools done")
    view.send(b"\x15")
    view.detach()
    print("Call output kept in a file: exported whole, both ends and a page end shown, "
          "search opened in place, edit noticed between draws OK", flush=True)


def test(cases):
    cases_ = (("preview", preview), ("files", files), ("mixed", mixed), ("stream", stream),
              ("tools", tools), ("refused", refused))
    for name, case in cases_:
        if cases and name not in cases:
            continue
        smoke.directory.mkdir(mode=0o700)
        store = smoke.directory / "store"
        store.mkdir()
        smoke.env.update(ROOST_PROVIDER=str(Path(__file__).resolve()), READS_STORE=str(store))
        try:
            case(store)
        finally:
            import subprocess
            subprocess.run([smoke.binary, "stop", "--force"], cwd=smoke.directory, env=smoke.env,
                           capture_output=True)
            shutil.rmtree(smoke.directory)


if __name__ == "__main__":
    assert __debug__
    test(sys.argv[1:])
