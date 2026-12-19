#!/usr/bin/env python3
"""A stand-in backend names files and byte ranges. Roost reads them by position.

Run all cases, or name one: preview, files, mixed, stream, tools, refused,
late, shelf.
"""
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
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

    emit(version=1, provider="reads", capabilities=["resume", "references"])
    (store / "host.pid").write_text(str(os.getppid()))
    for line in sys.stdin:
        op = json.loads(line)
        if op["op"] == "reference":
            # What a view asked to keep, as the backend is told it.
            with open(store / "kept", "a") as kept_:
                kept_.write(line)
            emit(event="control", run=op["run"], result="Kept")
            continue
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
        elif op["text"] == "late":
            # A long turn. A draft and a call are sent early and change
            # after six hundred later items have pushed them out of sight.
            item("early", text="an early answer that stays as it is")
            item("draft", text="draft, first version")
            emit(event="tool", run=run, id="call-late", kind="command", name="Shell",
                 label="sleep 600", status="running", parts=[["command", "sleep 600"]])
            emit(event="tool", run=run, id="call-never", kind="command", name="Shell",
                 label="never answered", status="running", parts=[["command", "wait"]])
            for i in range(600):
                item(f"f{i}", text=f"filler message {i:04}")
            item("mark", text="everything before the release is sent")
            while not (store / "release").exists():
                time.sleep(.005)
            item("draft", text="draft, final version")
            emit(event="tool", run=run, id="call-late", status="completed", output="late-result-text")
            item("after", text="sent after the late changes")
        elif op["text"].startswith("fill "):
            for i in range(int(op["text"].split()[1])):
                item(f"s{i}", text=f"shelf message {i:04}")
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


def rows_of(key):
    """Where the host's own numbering puts an item: its rows in the events of a fresh host view."""
    rows = [json.loads(row) for row in smoke.cli("export", "1").splitlines()]
    assert any(row["id"] == key for row in rows), key
    # The export names items as the backend does. The host numbers them in
    # order: the prompt is 1, and each item after it one more.
    order = []
    for row in reversed(rows):
        if not order or order[-1] != row["id"]:
            order.append(row["id"])
    return [{"local": order.index(key) + 1}]


def across(view, last):
    """From the oldest row, page down to the newest. Every message is shown on the way."""
    view.send(b"\x1b[5;2~")
    view.until("oldest-plain-text-message")
    seen, low, stalled, screen = set(), -1, 0, ""
    deadline = time.monotonic() + 120
    while len(seen) < last:
        assert time.monotonic() < deadline, (len(seen), low)
        view.send(b"\x1b[6~")
        # One key, one page: wait for the page to be drawn, however busy
        # the machine, so that none is passed unread.
        drawn, before = time.monotonic() + 2, screen
        while (screen := "\n".join(view.lines(.01))) == before and time.monotonic() < drawn:
            pass
        screen = "\n".join(view.lines(.01))
        shown = [int(n) for n in re.findall(r"plain text message (\d{4})", screen)]
        if shown:
            # Reading only goes forward, and what is shown runs on.
            assert min(shown) >= low - 1, (shown, low)
            low = max(low, min(shown))
        # A page that stays as it was is the end, reached too soon.
        stalled = 0 if screen != before else stalled + 1
        assert stalled < 3, ("scrolling stopped", sorted(set(range(last)) - seen)[:5], screen)
        seen.update(shown)
    assert seen == set(range(last)), sorted(set(range(last)) - seen)[:10]
    assert "Reading history" not in view.until(f"plain text message {last - 1:04}")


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
        # The host holds a window of 512 entries. A reader that is sent the
        # window alone is told how many came before and who reaches them.
        entries = 3 + last + (2 if first else 1) - 1
        told = (f"[{entries - 512} earlier entries are not shown here · "
                "the terminal view and the export reach them]")
        shown = smoke.cli("show", "1")
        assert "evicted" not in shown and shown.splitlines()[1] == told, shown[:300]
        assert "oldest-plain-text-message" not in shown
        events = [json.loads(row) for row in smoke.cli("events", "1", "--once").splitlines()]
        items = [e for e in events if e["event"] == "item"]
        assert len(items) == 513 and items[0]["kind"] == "system" and items[0]["text"] == told, items[0]
        assert events[0]["evicted"] is False and events[0]["first"] == items[0]["local"], events[0]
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
        if first:
            # Keep on the old message the search opened and chose.
            view.send(b"\x17ckeep as touchstone\r")
            view.until("Kept")
            asked = json.loads((store / "kept").read_text().splitlines()[-1])
            assert asked["selection"] == [{"run": asked["selection"][0]["run"], "id": "t0",
                                           "text": "plain text message 0000"}], asked
            # And on a passage of the long message, by its place in it.
            long = next(e["local"] for e in rows_of("long"))
            at = text.encode().index(MIDDLE.encode())
            reply = smoke.cli("touchstone", "1", "keep", f"{long}:{at}..{at + len(MIDDLE)}")
            asked = json.loads((store / "kept").read_text().splitlines()[-1])
            assert reply == "Kept" and len(asked["selection"]) == 1, (reply, asked)
            chosen = asked["selection"][0]
            assert (chosen["id"], chosen["start"], chosen["end"]) == ("long", at, at + len(MIDDLE))
            assert "text" not in chosen, chosen
            view.send(b"\x1b")
            across(view, last)
        view.send(b"\x1b[F\x15")
        view.detach()
    # A second reader attaches while nothing is held for it, follows, and
    # reaches the oldest entry by itself.
    view = View("attach", "1")
    view.until("plain text message 3999")
    view.send(b"\x1b[5;2~")
    view.until("oldest-plain-text-message")
    view.send(b"\x15")
    view.detach()
    print("One file item then 513 and 4,000 text items: window of 512 held, none lost, oldest reached "
          "by jump, every message crossed by scrolling, search and Keep on old messages OK", flush=True)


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


def late(store):
    """An entry that changes after it has left the window is shown once, in its final form."""
    smoke.cli("ask", "late")
    view = View("attach", "1")
    view.until("everything before the release is sent")
    # A reader goes back to the oldest entries while the turn still runs.
    view.send(b"\x1b[5;2~")
    shown = view.until("draft, first version")
    assert "an early answer that stays" in shown and "2 tools · 2 running" in shown, shown
    rows = [json.loads(row) for row in smoke.cli("export", "1").splitlines()]
    assert [row["text"] for row in rows if row["id"] == "draft"] == ["draft, first version"]
    # The turn is still running, so nothing of it can be kept yet.
    reply = smoke.cli("touchstone", "1", "keep", "3", ok=False)
    assert reply == "", reply
    (store / "release").touch()
    ready()
    # The reader is still on the oldest piece. What was replaced has left it.
    deadline = time.monotonic() + 5
    while "draft, first version" in (shown := view.text()) or "running" in shown:
        assert time.monotonic() < deadline, shown
    assert "an early answer that stays" in shown and "Reading history" in shown, shown
    assert "draft" not in shown and "sleep 600" not in shown, shown
    # Every reader gets one version of each, the final one.
    rows = [json.loads(row) for row in smoke.cli("export", "1").splitlines()]
    assert [row["text"] for row in rows if row["id"] == "draft"] == ["draft, final version"]
    calls = [row["text"] for row in rows if row["id"] == "call-late"]
    assert len(calls) == 1 and "late-result-text" in calls[0] and "\tstatus completed" in calls[0], calls
    never = [row["text"] for row in rows if row["id"] == "call-never"]
    assert len(never) == 1 and "\tstatus no-result" in never[0], never
    assert len(rows) == 1 + 4 + 601 + 1, len(rows)
    view.send(b"\x1b[F")
    shown = view.until("sent after the late changes")
    assert shown.count("draft, final version") == 1 and "first version" not in shown, shown
    # Search finds the final form alone and opens it. Keep sends that form.
    view.send(b"\x06\x15draft, f")
    view.until("1/1")
    view.send(b"\x1b")
    assert "draft, final version" in find(view, "draft, final")
    view.send(b"\x17ckeep as touchstone\r")
    view.until("Kept")
    asked = json.loads((store / "kept").read_text().splitlines()[-1])
    assert [part["text"] for part in asked["selection"]] == ["draft, final version"], asked
    # The number the draft had before it changed names nothing now.
    old = subprocess.run([smoke.binary, "touchstone", "1", "keep", "3"], cwd=smoke.directory,
                         env=smoke.env, capture_output=True, timeout=10)
    assert old.returncode != 0 and b"Conversation or selection changed" in old.stderr, old
    assert smoke.cli("touchstone", "1", "keep", "2") == "Kept"
    asked = json.loads((store / "kept").read_text().splitlines()[-1])
    assert [part["text"] for part in asked["selection"]] == ["an early answer that stays as it is"]
    view.send(b"\x1b\x1b[F\x15")
    view.detach()
    print("A draft and a call changed after leaving the window: one final version in a held piece, "
          "the export, search and Keep; an unanswered call marked at the turn's end OK", flush=True)


def shelf(store):
    """The files of earlier entries are private, cleared after a kill and removed at a stop."""
    roost = smoke.directory / ".roost"

    def shelves():
        return sorted(path for path in roost.iterdir() if path.name.endswith(".earlier"))

    smoke.cli("ask", "fill 2000")
    ready()
    held, = shelves()
    assert held.name.count(".") >= 2, held.name
    names = sorted(path.name for path in held.iterdir())
    assert names == ["1", "1.keys", "roost-shelf"], names
    assert held.stat().st_mode & 0o777 == 0o700
    assert all(path.stat().st_mode & 0o777 == 0o600 for path in held.iterdir())
    assert b"shelf message 0000" in (held / "1").read_bytes()
    # A directory under the name a shelf once had, and files in the shelf
    # that are not Roost's, belong to someone else.
    other = roost / (held.name.split(".")[0] + ".earlier")
    other.mkdir()
    (other / "notes.txt").write_text("a user's notes")
    (other / "1").write_text("a user's file")
    (held / "notes.txt").write_text("not a record")
    (held / "0001").write_text("nor this")
    # A reader is on the oldest entries when the host is killed.
    view = View("attach", "1")
    view.until("shelf message 1999")
    view.send(b"\x1b[5;2~")
    view.until("shelf message 0000")
    os.kill(int((store / "host.pid").read_text()), signal.SIGKILL)
    view.until("Host closed")
    view.send(b"\x1b[6~")
    assert "shelf message 00" in view.text()
    assert (held / "1").exists(), "a killed host removed its files"
    # The next host removes what the killed one left, and nothing else.
    smoke.cli("ask", "fill 3")
    ready()
    names = sorted(path.name for path in held.iterdir())
    assert names == ["0001", "notes.txt", "roost-shelf"], names
    # The old reader keeps what it holds and can still move within it. It
    # cannot read on, and shows no part of another conversation instead.
    shown = view.text()
    assert "shelf message 00" in shown, shown
    view.send(b"\x1b[6~" * 80)
    shown = view.text()
    held_to = max(int(n) for n in re.findall(r"shelf message (\d{4})", shown))
    assert 20 < held_to < 1000 and "Host closed" in shown and "fill 3" not in shown, shown
    view.send(b"\x1b[6~" * 5)
    assert f"shelf message {held_to:04}" in view.text()
    view.send(b"\x1b[5~" * 3)
    shown = view.text()
    back = [int(n) for n in re.findall(r"shelf message (\d{4})", shown)]
    assert back and max(back) < held_to and "Host closed" in shown, shown
    view.detach()
    assert "shelf message 0002" in smoke.cli("show", "1")
    smoke.cli("send", "1", "fill 700")
    deadline = time.monotonic() + 10
    while not (held / "1").exists():
        assert time.monotonic() < deadline
    view = View("attach", "1")
    view.until("shelf message 0699")
    view.send(b"\x1b[5;2~")
    view.until("fill 3")
    subprocess.run([smoke.binary, "stop", "--force"], cwd=smoke.directory, env=smoke.env,
                   capture_output=True)
    view.until("Host closed")
    view.detach()
    # A stopped host leaves only what was not its own.
    assert sorted(path.name for path in held.iterdir()) == ["0001", "notes.txt"]
    assert (other / "notes.txt").read_text() == "a user's notes"
    assert (other / "1").read_text() == "a user's file"
    # What is left is not a shelf any more. The next host says so and keeps
    # every entry in memory, with nothing in the directory changed.
    smoke.cli("ask", "fill 700")
    ready()
    shown = smoke.cli("show", "1")
    assert "is not a directory Roost made" in shown and "earlier entries are not shown" not in shown
    assert "shelf message 0000" in shown and "shelf message 0699" in shown
    assert sorted(path.name for path in held.iterdir()) == ["0001", "notes.txt"]
    print("Earlier entries: private files, a killed host's cleared at the next start, a stopped host's "
          "removed, other files and directories untouched, a reader outlives both OK", flush=True)


def test(cases):
    cases_ = (("preview", preview), ("files", files), ("mixed", mixed), ("stream", stream),
              ("tools", tools), ("refused", refused), ("late", late), ("shelf", shelf))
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
            subprocess.run([smoke.binary, "stop", "--force"], cwd=smoke.directory, env=smoke.env,
                           capture_output=True)
            shutil.rmtree(smoke.directory)


if __name__ == "__main__":
    assert __debug__
    test(sys.argv[1:])
