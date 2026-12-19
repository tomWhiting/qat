#!/usr/bin/env python3
"""A stand-in backend names files and byte ranges. Roost reads them by position.

Run all cases, or name one: preview, files, mixed, stream, tools, refused, fence, far, left, line.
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


def fenced_text():
    """A code fence open across the first page end, and another across the last that ends the item.

    Returns the text and the number of the first line of code in the second page."""
    lines, size = ["fence-first-line", ""], 18

    def add(line):
        nonlocal size
        lines.append(line)
        size += len(line) + 1

    while size < 64 * 1024 - 2000:
        add(f"prose {len(lines):05} before the code")
    add("\x60\x60\x60python")
    n = 0
    while size < 64 * 1024 + 3000:
        add(f"code_{n:05} = {n}  # a line of code")
        n += 1
    add("\x60\x60\x60")
    while size < 3 * 64 * 1024 - 1500:
        add(f"prose {len(lines):05} after the code")
    add("~~~text")
    while size < 3 * 64 * 1024 + 1500:
        add(f"tail {len(lines):05} kept as it is")
    lines += ["fence-last-line", "~~~"]
    text = "\n".join(lines)
    # A page ends at the first line start past its nominal end.
    return text, int(text.encode()[64 * 1024:].split(b"\n")[1][5:10])


def far_text():
    """A fence that opens just past 64 MiB, crosses a page end and ends the item.

    Returns the text and the number of the first line of code in the page after the opener's."""
    edge = 1026 * 64 * 1024
    prose = "".join(f"{f'prose {n:08} far before the code':<63}\n" for n in range((edge - 640) // 64))
    code = [f"far_{n:05} = {n}  # code far into the item" for n in range(120)]
    text = prose + "\n".join(["\x60\x60\x60python", *code, "far-last-line", "\x60\x60\x60"])
    return text, int(text[edge:edge + 200].split("\n")[1][4:9])


def cpu(binary):
    """Processor seconds used so far by this binary's views."""
    import subprocess
    rows = subprocess.run(["ps", "-axo", "time=,command="], capture_output=True, text=True).stdout
    total = 0.0
    for row in rows.splitlines():
        time_, _, command = row.strip().partition(" ")
        if command.strip().startswith(f"{binary} attach"):
            minutes, _, seconds = time_.rpartition(":")
            total += 60 * int(minutes.rpartition(":")[2] or 0) + float(seconds)
    return total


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
        elif op["text"] in ("fence", "far", "vast-holes"):
            kept(op["text"], "fenced")
        elif op["text"] == "line":
            item("before", text="short text before the long line")
            try:
                # One event of 17 MiB on one line, then more that must not be read.
                item("huge", text="x" * (17 << 20))
                item("after", text="text after the long line")
                emit(event="done", run=run)
            except BrokenPipeError:
                os._exit(0)
            continue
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


def fence(store):
    """A code fence open where a 64 KiB page ends is one box, however its pages are reached."""
    text, across = fenced_text()
    assert len(text) > 3 * 64 * 1024 and 40 < across < 70, across
    (store / "fenced").write_text(text)
    smoke.cli("ask", "fence")
    ready()
    view = View("attach", "1")
    # Straight to the end of the item: its last page begins inside the second fence.
    view.until("fence-last-line")
    rows = view.lines()
    at = rows.index("  │ fence-last-line")
    assert rows[at + 1] == "  ╰─" and at >= 12, rows
    assert all(re.fullmatch(r"  │ tail \d{5} kept as it is", row) for row in rows[1:at]), rows

    def code(rows):
        """The lines of code on screen, each beside the rail of its fence."""
        shown = [row for row in rows if "code_" in row]
        numbers = [int(row[9:14]) for row in shown]
        assert shown == [f"  │ code_{n:05} = {n}  # a line of code" for n in numbers], rows
        assert numbers == list(range(numbers[0], numbers[0] + len(numbers))), rows
        return numbers

    # From a search hit just past the first page end, with nothing before it laid out.
    find(view, f"code_{across + 3:05}")
    hit = view.lines()
    assert across + 3 in code(hit), hit
    # Reading down from the top, across the page end.
    view.send(b"\x1b[5;2~")
    view.until("fence-first-line")
    view.send(b"\x1b[6~" * (text[:text.index("\x60\x60\x60python")].count("\n") // 20 - 4))
    deadline = time.monotonic() + 15
    while True:
        rows = view.lines()
        shown = code(rows) if any("code_" in row for row in rows) else []
        if shown and shown[0] + 3 < across < shown[-1] - 3:
            break
        assert time.monotonic() < deadline and not any("after the code" in row for row in rows), rows
        # A page down while the page end is off screen, then a row at a time.
        view.send(b"\x1b[B" * 4 if shown and shown[-1] >= across - 3 else b"\x1b[6~")
    assert len(shown) >= 12, rows
    # The same line is the same row whichever way it was reached.
    same = f"  │ code_{across + 3:05} = {across + 3}  # a line of code"
    assert same in hit, hit
    view.send(b"\x1b[6~" * 6)
    view.until("  ╰─")
    view.send(b"\x1b[F\x15")
    view.detach()
    print("A fence open across a page end: one box at the end, from a search hit and reading down OK",
          flush=True)


def far(store):
    """Past 64 MiB a fence is still one box: at the end reached cold, and reading down from a hit."""
    text, across = far_text()
    assert len(text) > 1026 * 64 * 1024 and 5 < across < 30, across
    (store / "fenced").write_text(text)
    smoke.cli("ask", "far")
    ready()
    view = View("attach", "1")
    # Straight to the end. The page is plain until 1,026 pages before it have been walked.
    view.until("  ╰─")
    rows = view.lines()
    at = rows.index("  │ far-last-line")
    assert rows[at + 1] == "  ╰─" and at >= 12, rows
    assert all(re.fullmatch(r"  │ far_\d{5} = \d+  # code far into the item", row) for row in rows[1:at]), rows
    # Nothing is left to walk, so the view waits and uses no processor.
    before = cpu(smoke.binary)
    time.sleep(.5)
    assert cpu(smoke.binary) - before < .1, "the view went on working with nothing to walk"
    # From a hit in the opener's page, then down across the page end.
    find(view, "far_00002")
    deadline = time.monotonic() + 10
    while True:
        rows = view.lines()
        shown = [row for row in rows if "far_" in row]
        numbers = [int(row[8:13]) for row in shown]
        assert shown == [f"  │ far_{n:05} = {n}  # code far into the item" for n in numbers], rows
        assert numbers == list(range(numbers[0], numbers[0] + len(numbers))), rows
        if numbers[0] + 3 < across < numbers[-1] - 3:
            break
        assert time.monotonic() < deadline and numbers[-1] < across + 16, rows
        view.send(b"\x1b[B" * 4)
    view.send(b"\x1b[F\x15")
    view.detach()
    print("A fence past 64 MiB: one box at the end reached cold and reading down, idle afterwards OK",
          flush=True)


def left(store):
    """A walk towards a page stops once the page has left the screen, and is taken up again on return."""
    size = 2 << 30
    tail = "\n\x60\x60\x60python\n" + "x = 1\n" * 30 + "left-last-line\n\x60\x60\x60"
    with open(store / "fenced", "wb") as file:
        # A sparse file: 2 GiB of holes between the first line and the fence.
        file.write(b"left-first-line\n")
        file.seek(size - len(tail))
        file.write(tail.encode())
    smoke.cli("ask", "vast-holes")
    ready()
    view = View("attach", "1")
    # The end is shown plain at once, while 32,767 pages before it are still to walk.
    shown = view.until("left-last-line")
    assert "│ left-last-line" not in shown, "the walk was over before the view could leave"
    view.send(b"\x1b[5;2~")
    view.until("left-first-line")
    before = cpu(smoke.binary)
    time.sleep(.5)
    used = cpu(smoke.binary) - before
    assert used < .1, f"the walk went on for a page off screen: {used:.2f} s of processor in 0.5 s"
    # Back at the end the walk goes on from where it stopped, then the view is idle again.
    view.send(b"\x1b[F")
    deadline = time.monotonic() + 30
    while "  │ left-last-line" not in (rows := view.lines()):
        assert time.monotonic() < deadline, rows
    assert rows[rows.index("  │ left-last-line") + 1] == "  ╰─", rows
    before = cpu(smoke.binary)
    time.sleep(.5)
    assert cpu(smoke.binary) - before < .1, "the view went on working with nothing to walk"
    view.send(b"\x15")
    view.detach()
    print("A walk for a page that left the screen stopped, and went on when the page came back OK",
          flush=True)


def line(store):
    """An adapter line over the 16 MiB limit is refused, not read whole, and one error says so."""
    smoke.cli("ask", "line")
    deadline = time.monotonic() + 15
    while (state := json.loads(smoke.cli("list", "--json"))["slots"][0]["state"]) not in ("error", "ready"):
        assert time.monotonic() < deadline, state
        time.sleep(.02)
    shown = smoke.cli("show", "1")
    assert state == "error", ("a line over the limit was taken as an event", state, shown[-200:])
    assert shown.count("Provider line exceeds 16 MiB") == 1, shown[-400:]
    assert "short text before the long line" in shown and "text after the long line" not in shown
    # The host still answers and a view shows the one error.
    assert json.loads(smoke.cli("list", "--json"))["offline"] == "Provider line exceeds 16 MiB"
    view = View("attach", "1")
    shown = view.until("Provider line exceeds 16 MiB")
    assert "short text before the long line" in shown, shown
    view.send(b"\x15")
    view.detach()
    print("An adapter line over 16 MiB is refused with one error and the host stays usable OK", flush=True)


def tools(store):
    """A call's output kept in a file: the record names it, the pane reads it by page."""
    text = output_text()
    assert len(text) > 2 * 64 * 1024
    (store / "output").write_text(HEADER + text + TRAILER)
    smoke.cli("ask", "tools")
    ready()
    shown = smoke.cli("show", "1")
    assert "out-first-line" in shown and "[item clipped]" not in shown, shown[-600:]
    note = f"… [the first 4096 of {len(text.encode())} bytes · open details and press Enter for all]"
    assert note in shown and "out-last-line" not in shown, shown[-300:]
    # The export a search reads: the record, then every page of the output.
    rows = [json.loads(row) for row in smoke.cli("export", "1").splitlines()]
    texts = [row["text"] for row in rows if row["id"] == "call-1"]
    assert texts[-1].startswith("Shell  seq 1 5000"), texts[-1][:80]
    # The record's row leaves the output to the pages, so a search finds each line once.
    assert "out-first-line" not in texts[-1] and "seq 1 5000" in texts[-1], texts[-1][:300]
    assert "".join(reversed(texts[:-1])) == text, len(texts)

    view = View("attach", "1")
    view.until("tools done")
    # Opened in place, the call shows the head and ends with the line that says how to see the rest.
    view.press(b"\x17k", b"\x1b[15~", b"\x1b[F")
    rows = [row.strip() for row in view.lines()]
    at = next((n for n, row in enumerate(rows) if row.startswith("… [the first 4096 of")), None)
    assert at is not None and rows[at] == note, rows
    assert re.match(r"out \d{5} of the kept|out 0", rows[at - 1]) and not rows[at + 1], rows[at - 2:at + 3]
    view.press(b"\x1b[15~", b"\x0c")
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
              ("tools", tools), ("refused", refused), ("fence", fence), ("far", far), ("left", left), ("line", line))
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
