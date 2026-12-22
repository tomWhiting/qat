#!/usr/bin/env python3
"""Tool calls from both providers through the real host and a real terminal.

Scripted providers only. Each makes four calls answered last first, two with
the same name, one failure, a patch, a large result and a call left without
a result. The records are read back through `roost show`, then the terminal
is driven with keys and the pointer at two widths. Run with no argument this
file is a third provider: a plain adapter whose child makes calls of its own."""
import json
import os
import sys


def adapter():
    """Any adapter's events: a child's calls, a repeated ID in a later turn, a failed turn."""
    emit = lambda event, **values: print(json.dumps(dict(event=event, **values)), flush=True)
    if os.environ.get("TOOLS_BUSY"):
        print(json.dumps(dict(version=1, provider="touchstone", capabilities=["send", "resume", "references", "models"])), flush=True)
        for line in sys.stdin:
            m = json.loads(line)
            assert m["op"] == "send"
            run = m["run"]
            if m["text"] == "quiet":
                emit("session", run=run, thread="quiet")
                emit("tool", run=run, id="r1", name="shell", label="Measure the first visible frame",
                     status="completed", output="Frame took 8 ms")
                emit("tool", run=run, id="r2", name="shell", label="Verify the release",
                     status="failed", output="Missing fixture")
                emit("tool", run=run, id="r3", name="follow", label="Review the saved results",
                     status="running", parts=[])
                with open(os.path.join(os.environ["TOOLS_SIGNAL"], "complete")) as gate:
                    gate.read()
                emit("tool", run=run, id="r3", status="completed", output="Found the earlier run")
                emit("item", run=run, id="final", text="Finished reviewing")
            elif m["text"] == "first":
                emit("session", run=run, thread="busy")
                for i in range(24):
                    emit("tool", run=run, id=str(i), name="shell", label="Identify the installed programs, checkout state, folding paths and open project checks.", status="completed")
                with open(os.path.join(os.environ["TOOLS_SIGNAL"], "more")) as gate:
                    gate.read()
                emit("item", run=run, id="later", text="Further progress")
                with open(os.path.join(os.environ["TOOLS_SIGNAL"], "ready")) as gate:
                    gate.read()
            else:
                emit("item", run=run, id="next", text="Received " + m["text"])
            emit("done", run=run)
        return
    print(json.dumps(dict(version=1, provider="external", capabilities=["turns", "tasks"])), flush=True)
    for line in sys.stdin:
        m = json.loads(line)
        if m["op"] != "send":
            raise ValueError(m["op"])
        run = m["run"]
        if m["text"] == "fail":
            emit("tool", run=run, id="y1", name="Lookup", status="running", parts=[])
            emit("error", run=run, text="Provider stopped")
            continue
        if m["text"] == "many":
            many(emit, run)
            continue
        if m["text"] in ("solo", "pair"):
            few(emit, run, m["text"])
            continue
        if m["text"] == "nameless":
            emit("tool", run=run, id="z1", name="Lookup", status="running", parts=[])
            emit("tool", run=run, status="completed", output="whose result")
            continue
        emit("session", run=run, thread="plain")
        emit("tool", run=run, id="x1", name="Lookup", label="find the owner", status="running",
             parts=[["fields", "key: owner"]])
        task = dict(thread="plain", id="a", kind="local_agent", title="Verify", agent="Critic", parent="x1", text="")
        emit("task", status="running", **task)
        child = dict(thread="plain", task="a", parent="x1", by="Critic", kind="tool")
        for call, pattern in (("c1", "fold"), ("c2", "open")):
            emit("child", id=call, name="Grep", status="running", parts=[["command", "grep -n " + pattern]], **child)
        emit("child", id="c1", status="failed", output="no match", parts=[], **child)
        emit("child", thread="plain", task="a", parent="x1", kind="agent", id="t1", text="Child says hi")
        # Text sent as a plain item cannot pose as a record, whatever it holds.
        emit("item", run=run, id="legacy", kind="tool", text="Legacy tool\n\tstatus completed\tcall x1\nposed")
        # A note cannot restate what the host itself records.
        emit("tool", run=run, id="x1", status="completed", output="owner: core",
             notes=[["ms", "7"], ["status", "failed"], ["call", "other"]])
        emit("task", status="completed", **task)
        emit("turn", run="side", origin="provider", thread="plain")
        emit("tool", run="side", id="x1", name="Lookup", label="again", status="running", parts=[])
        emit("tool", run="side", id="x1", status="completed", output="second answer")
        emit("done", run="side")
        emit("item", run=run, id="m1", text="All done")
        emit("done", run=run)


def many(emit, run):
    """A child's forty calls, five more and a late answer once asked, then more small items
    than the host once kept. Each step waits for the test to open it."""
    import os
    wait = lambda name: open(os.path.join(os.environ["TOOLS_SIGNAL"], name)).read()
    emit("session", run=run, thread="plain")
    emit("tool", run=run, id="m0", name="Agent", label="Survey", status="running", parts=[])
    task = dict(thread="plain", id="b", kind="local_agent", title="Survey", agent="Scout", parent="m0", text="")
    emit("task", status="running", **task)
    child = dict(thread="plain", task="b", parent="m0", by="Scout", kind="tool")
    def probe(n, answer=True):
        emit("child", id=f"p{n}", name="Probe", label=f"probe {n}", status="running", parts=[], **child)
        if answer:
            emit("child", id=f"p{n}", status="completed", output=f"finding {n}", **child)
    for n in range(1, 41):
        probe(n, n != 20)
    wait("grow")
    for n in range(41, 46):
        probe(n)
    emit("child", id="p20", status="completed", output="finding 20 arrived late", **child)
    for n in range(int(wait("flood"))):
        emit("item", run=run, id=f"f{n}", text="x")
    emit("task", status="completed", **task)
    emit("tool", run=run, id="m0", status="completed", output="surveyed")
    emit("item", run=run, id="end", text="Many done")
    emit("done", run=run)


def few(emit, run, which):
    """A child's group of one that gains a second call, or of two followed by many items."""
    import os
    wait = lambda name: open(os.path.join(os.environ["TOOLS_SIGNAL"], name)).read()
    emit("session", run=run, thread="plain")
    task = dict(thread="plain", id=which, kind="local_agent", title=which, agent="Lone", parent="m0", text="")
    emit("task", status="running", **task)
    child = dict(thread="plain", task=which, parent="m0", by="Lone", kind="tool")
    def probe(ident, label, output):
        emit("child", id=ident, name="Probe", label=label, status="running", parts=[], **child)
        emit("child", id=ident, status="completed", output=output, **child)
    if which == "solo":
        probe("s1", "lone probe", "lone finding")
        wait("join")
        probe("s2", "second probe", "second finding")
    else:
        probe("e1", "edge one", "edge finding one")
        probe("e2", "edge two", "edge finding two")
        for n in range(int(wait("shrink"))):
            emit("item", run=run, id=f"g{n}", text="x")
    wait("finish")
    emit("task", status="completed", **task)
    emit("done", run=run)


def history():
    """The provider's own search of saved history names a hit by its turn and call."""
    import os
    hits = {"no match": ("grep -n fold\nno match", "child-a", "c1"), "finding 33": ("finding 33", "child-b", "p33"),
            "lone finding": ("lone finding", "child-solo", "s1")}
    if os.environ["ROOST_QUERY"] in hits:
        text, turn, call = hits[os.environ["ROOST_QUERY"]]
        print(json.dumps(dict(kind="tool", text=text, thread=os.environ["ROOST_THREAD"], turn=turn, id=call)), flush=True)


if __name__ == "__main__" and len(sys.argv) == 1:
    history() if os.environ.get("ROOST_OPERATION") == "search" else adapter()
    sys.exit(0)

import codecs
import re
import select
import shutil
import sys
import termios
import time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, check, cli, directory, env, root

TOKEN = re.compile(rb"\x1b\[([0-9;?<>]*)([A-Za-z~])|\x1b[()][A-Z0-9]|\x1b[=>]|([^\x1b]+)")
UP, DOWN, FOLD, DETAILS, ESC = b"\x17k", b"\x17j", b"\x1b[15~", b"\x0c", b"\x1b"
OPTION_UP, PAGE_DOWN = b"\x1b[1;3A", b"\x1b[6~"


class Screen:
    """What the terminal shows: cursor moves, erases and printed text."""
    def __init__(self, rows, cols):
        self.size = (rows, cols)
        self.grid = [[" "] * cols for _ in range(rows)]
        self.r = self.c = 0
        self.rest = b""
        self.decoder = codecs.getincrementaldecoder("utf-8")("replace")

    def feed(self, data):
        data = self.rest + data
        cut = data.rfind(b"\x1b")
        self.rest = b""
        if cut >= 0 and not TOKEN.match(data, cut):
            data, self.rest = data[:cut], data[cut:]
        for m in TOKEN.finditer(data):
            args, final, text = m.group(1), m.group(2), m.group(3)
            if text is not None:
                for ch in self.decoder.decode(text):
                    if ch == "\r":
                        self.c = 0
                    elif ch == "\n":
                        self.r = min(self.r + 1, self.size[0] - 1)
                    elif ch >= " ":
                        if self.r < self.size[0] and self.c < self.size[1]:
                            self.grid[self.r][self.c] = ch
                        self.c += 1
            elif final == b"H":
                at = [int(p or 1) for p in (args or b"1;1").split(b";")] + [1]
                self.r, self.c = at[0] - 1, at[1] - 1
            elif final == b"G":  # Overlays restart at an absolute column on this row.
                self.c = max(1, int(args or 1)) - 1
            elif final == b"K" and self.r < self.size[0]:
                row = self.grid[self.r]
                for i in range(self.c if args in (b"", b"0") else 0, len(row)):
                    row[i] = " "
            elif final == b"J":
                self.grid = [[" "] * self.size[1] for _ in range(self.size[0])]


class View(Terminal):
    def __init__(self, *args):
        super().__init__(*args)
        self.screen = Screen(22, 96)

    def lines(self, settle=.25):
        """The screen once the terminal has gone quiet."""
        deadline = time.monotonic() + 5
        while select.select([self.m], [], [], settle)[0]:
            chunk = os.read(self.m, 65536)
            assert chunk, ("terminal closed", self.p.poll(), self.screen.grid[-1])
            assert time.monotonic() < deadline, "terminal never settled"
            self.screen.feed(chunk)
        return ["".join(row).rstrip() for row in self.screen.grid]

    def text(self):
        return "\n".join(self.lines())

    def until(self, needle):
        deadline = time.monotonic() + 5
        while needle not in (shown := self.text()):
            assert time.monotonic() < deadline, (needle, shown)
        return shown

    def press(self, *keys):
        for key in keys:
            self.send(key)
            self.lines()

    def find(self, needle):
        for n, line in enumerate(self.lines(), 1):
            if needle in line:
                return n, line.index(needle) + 1
        raise AssertionError((needle, self.text()))

    def click(self, needle, button=0):
        row, col = self.find(needle)
        self.mouse(col, row, button)
        return self.lines()

    def resize(self, rows, cols):
        self.lines()
        self.screen = Screen(rows, cols)
        termios.tcsetwinsize(self.m, (rows, cols))


CASES = dict(
    codex=dict(
        first="8 tools · 1 failed · 1 no result · 6 Shell, 1 Edit, 1 docs / search",
        state="8 tools · 1 failed · 1 no result",
        rows=["Shell  git diff --stat | tail -5", "Shell  git log --oneline | head -3",
              "Shell · failed  git status --short | wc -l", "Shell  read README.md", "Edit  src/lib.rs",
              "docs / search  query: fold", "Shell  seq 1 20000", "Shell · no result  sleep 600"],
        opened=["$ git diff --stat | tail -5", "cwd: /project", "lorien/docs/design.md  | 14 ++-", "5 files changed"],
        failed=("Shell · failed  git status --short | wc -l", ["$ git status --short | wc -l", "cwd: /project",
                "wc: stdin: read: Bad file descriptor", "failed · exit 2"]),
        edit=("Edit  src/lib.rs", ["src/lib.rs", "@@ -7,1 +7,2 @@", "-let a = 1;", "+let a = 2;", "+let b = 3;"]),
        data=("docs / search  query: fold", ["query: fold", "filters.kind[0]: guide", "hits[0].title: Fold", "hits[0].score: 3",
                                             "", "[also in text]", "hits[0].title: Fold", "hits[0].score: 3", "cached: true"],
              '{"content": [{"type": "text"', "readOnlyHint: true"),
        later="8 tools", call="sh-a", raw=None, big="Shell  seq 1 20000",
    ),
    claude=dict(
        first="4 tools · 1 failed · 3 Bash, 1 Read",
        state="4 tools · 1 failed",
        rows=["Bash  Summarise size of uncommitted changes", "Bash  Show recent commits",
              "Bash · failed  Count changed files", "Read  roost/README.md · lines 1–20"],
        opened=["$ git diff --stat | tail -5", "lorien/docs/design.md  | 14 ++-", "5 files changed"],
        failed=("Bash · failed  Count changed files", ["$ git status --short | wc -l", "Exit code 1",
                "wc: stdin: read: Bad file descriptor", "failed"]),
        edit=("Edit  src/lib.rs", ["src/lib.rs", "@@ -7,1 +7,2 @@", "-let a = 1;", "+let a = 2;", "+let b = 3;",
                                   "The file src/lib.rs has been updated."]),
        data=("notes / save  path: notes/a.md", ["path: notes/a.md", "content: # Title", "description: Save a note",
                                                  "saved: true", "id: 7", "tags[0]: a"], '{"saved": true, "id": 7',
              "server: notes"),
        later="6 tools · 1 no result · 1 Edit, 2 Bash", call="call-a",
        raw='{"command": "git diff --stat | tail -5", "description": "Summarise', big="Bash  seq 1 20000",
    ),
)


def records(name, case):
    """What the host holds: one record per call, in call order, each with its own result."""
    history = check(1, "All done")
    # A record that ends with a section ends with its newline. A result may hold a blank line,
    # so an entry starts only where a kind and a title do.
    entries = [e.lstrip("\n") for e in re.split(r"\n\n(?=\n?[a-z]+  \S)", history)]
    facts = lambda entry: (entry.split("\n") + [""])[1].split("\t")
    calls = [next(f[5:] for f in facts(e) if f.startswith("call ")) for e in entries if "call " in "".join(facts(e))]
    record = lambda call: next(e for e in entries if "call " + call in facts(e))
    assert len(calls) == len(set(calls)), calls
    if name == "codex":
        assert calls == ["sh-a", "sh-b", "sh-c", "sh-d", "patch", "mcp", "sh-big", "sh-lost"], calls
        # A late copy of the start, with nothing in it, took nothing away. What else the item
        # carried is kept for inspection.
        assert record("sh-a") == ("command  Shell  git diff --stat | tail -5\n"
            "\tstatus completed\tcall sh-a\texit 0\tms 12\tpart command 1\tpart fields 1\tpart raw-detail 2\n"
            "git diff --stat | tail -5\ncwd: /project\ncommandActions: []\nprocessId: 412\n"
            " lorien/docs/design.md  | 14 ++-\n 5 files changed"), record("sh-a")
        # Output streamed before the command finished is replaced by the whole, not repeated,
        # and a piece arriving after the answer is not added to it.
        assert record("sh-b").endswith("processId: 412\n9ddcf1a Apply Roost menu choices on Enter")
        # Codex says what this command is for. The command itself is one row down.
        assert record("sh-d").startswith("command  Shell  read README.md\n") and "\ncat roost/README.md\n" in record("sh-d")
        assert "\tstatus failed\tcall sh-c\texit 2\t" in record("sh-c")
        # The patch as last revised and applied, once. The first proposal arriving again changes nothing.
        patch = record("patch")
        assert patch.startswith("files  Edit  src/lib.rs\n\tstatus completed\tcall patch\tpart path 1\tpart diff 4\n"), patch
        assert patch.endswith("src/lib.rs\n@@ -7,1 +7,2 @@\n-let a = 1;\n+let a = 2;\n+let b = 3;")
        mcp = record("mcp")
        # The server's structured answer comes first. Its text says something more, so that is
        # listed after it. The result as returned and the rest of the item, with what the
        # result carried beside its content, are kept for inspection.
        assert mcp.startswith("tool  docs / search  query: fold\n\tstatus completed\tcall mcp\tresult fields\tms 40"
                              "\tpart fields 2\tpart raw 1\tpart raw-result 1\tpart raw-detail 2\n"), mcp
        assert mcp.endswith('"structuredContent": {"hits": [{"title": "Fold", "score": 3}]}, "_meta": {"took": 4}}\n'
                            "readOnlyHint: true\nresult._meta.took: 4\n"
                            "hits[0].title: Fold\nhits[0].score: 3\n\n"
                            "[also in text]\nhits[0].title: Fold\nhits[0].score: 3\ncached: true"), mcp
        assert "\tstatus no-result\tcall sh-lost\t" in record("sh-lost")
        big = record("sh-big")
    else:
        assert calls == ["call-a", "call-b", "call-c", "call-d", "call-e", "call-f", "call-g", "call-h", "call-i",
                         "call-zzz"], calls
        assert record("call-a") == ("tool  Bash  Summarise size of uncommitted changes\n"
            "\tstatus completed\tcall call-a\tpart command 1\tpart raw 1\n"
            "git diff --stat | tail -5\n"
            '{"command": "git diff --stat | tail -5", "description": "Summarise size of uncommitted changes"}\n'
            " lorien/docs/design.md  | 14 ++-\n 5 files changed"), record("call-a")
        assert "\tstatus failed\tcall call-c\t" in record("call-c") and record("call-c").endswith("Bad file descriptor")
        assert record("call-d").startswith("tool  Read  roost/README.md · lines 1–20\n\tstatus completed\t")
        # The proposal is replaced by the patch Claude applied. Neither is lost or doubled.
        edit = record("call-e")
        assert "\tstatus completed\tcall call-e\tpart path 1\tpart diff 4\tpart raw-detail 3\tpart raw 1\n" in edit, edit
        assert "\nfilePath: src/lib.rs\noriginalFile: " in edit and "… (900 bytes)\nuserModified: false\n" in edit
        assert edit.count("+let b = 3;") == 1 and "@@ -7,1 +7,2 @@" in edit and edit.endswith("has been updated.")
        assert '"old_string": "let a = 1;"' in edit
        assert "\tstatus no-result\tcall call-g\t" in record("call-g") and "filters.limit: 3" in record("call-g")
        # An MCP tool's answer is listed by name. A command that printed JSON printed JSON.
        saved = record("call-h")
        assert "\tresult fields\t" in saved and "\tpart raw-result 1\tpart raw-detail 2\n" in saved, saved
        assert saved.endswith('{"saved": true, "id": 7, "tags": ["a"]}\nserver: notes\ndurationMs: 12\n'
                              "saved: true\nid: 7\ntags[0]: a"), saved
        assert "part diff" not in saved and "status completed" in saved
        assert record("call-i").endswith('interrupted: false\n{"a": 1}') and "result fields" not in record("call-i")
        assert record("call-zzz") == "tool  Result\n\tunpaired call\tstatus completed\tcall call-zzz\nstray", record("call-zzz")
        big = record("call-f")
    # A large result is kept to the item limit and says it was cut.
    assert 30_000 < len(big) < 33_000 and big.endswith("\n… [item clipped]") and "\n1\n2\n3\n" in big, len(big)
    # No call or result is recorded twice, and none under a made-up key.
    assert history.count("Summarise size") <= 2 and "call result." not in history
    return history


def terminal(name, case):
    cli("new")
    view = View("attach", "1")
    shown = view.until("All done")
    lines = view.lines()
    # One row per group: the agent, its time and the counts. No fold label,
    # no envelope and no stored header reaches the transcript.
    head = next(line for line in lines if case["first"] in line)
    assert re.fullmatch(r"  ▸ agent  \d\d:\d\d  " + re.escape(case["first"]), head), head
    assert "folded" not in shown and '{"' not in shown and "status " not in shown and "\tcall" not in shown
    assert not any(row in shown for row in case["rows"]), shown
    assert sum("you  " in line for line in lines) == 1 and sum(" agent  " in line for line in lines) >= 2

    # Pointer: the heading opens the group, a call's row opens that call alone.
    view.click(case["first"])
    shown = view.text()
    assert "› ▾ agent  " in shown and all("    ▸ " + row in shown for row in case["rows"]), shown
    assert not any(detail in shown for detail in case["opened"])
    view.click(case["rows"][0])
    shown = view.text()
    at = [n for n, line in enumerate(shown.split("\n")) if "▾ " + case["rows"][0] in line]
    assert len(at) == 1, shown
    body = shown.split("\n")[at[0] + 1:at[0] + 1 + len(case["opened"])]
    assert [line.strip() for line in body] == case["opened"], body
    assert all("▸ " + row in shown for row in case["rows"][1:3]), shown
    assert '{"' not in shown and "part " not in shown

    # The whole record is one key away: identifiers, facts and the arguments as sent.
    view.press(DETAILS)
    details = view.until("Message details")
    assert f"Item     {case['call']}" in details and f"call     {case['call']}" in details, details
    assert "status   completed" in details and "── command ──" in details
    if case["raw"]:
        view.press(b"\x1b[B" * 8)
        assert "── raw ──" in view.text() and case["raw"] in view.text(), view.text()
    view.press(ESC)
    view.until("▾ " + case["rows"][0])
    # Copy takes the call as the host holds it, with what the transcript leaves out.
    view.press(b"\x19")
    view.until("Copied")
    copied = json.loads((directory / "copy.json").read_text())["text"]
    assert "\n\tstatus completed\tcall " + case["call"] + "\t" in copied and case["opened"][0][2:] in copied, copied
    assert not case["raw"] or case["raw"] in copied

    # Closing the call and the group restores the single row.
    view.click("▾ " + case["rows"][0])
    assert case["opened"][0] not in view.text()
    view.click(case["first"])
    shown = view.text()
    assert "› ▸ agent  " in shown and case["rows"][1] not in shown, shown
    view.press(ESC)

    # Keyboard: walk up to the group, open it, step to the failed call and open that.
    steps = 1 if name == "codex" else 2
    view.press(*[UP] * steps)
    assert any(line.startswith("› ▸ agent") and case["first"] in line for line in view.lines()), view.text()
    view.press(FOLD)
    assert "› ▾ agent" in view.text()
    view.press(DOWN, DOWN, b"\x17j")
    title, lines = case["failed"]
    assert any(line.strip().startswith("› ▸ " + title) for line in view.lines()), view.text()
    view.press(FOLD)
    shown = view.text().split("\n")
    at = next(n for n, line in enumerate(shown) if line.strip().startswith("› ▾ " + title))
    assert [line.strip() for line in shown[at + 1:at + 1 + len(lines)]] == lines + [], shown[at:at + 6]
    assert "› ▾ agent" not in "\n".join(shown), "one marker at a time"

    # A narrow pane keeps what was open and loses no text. Its heading gives up the time
    # before it gives up what failed.
    view.resize(22, 44)
    narrow = view.until(lines[-2][:30])
    assert "▾ " + title[:20] in narrow and "folded" not in narrow, narrow
    view.press(b"\x1b[5~")
    above = view.until(case["state"])
    # The time stays only where the state still fits beside it.
    timed = re.search(r"▾ agent  \d\d:\d\d  " + re.escape(case["state"]), above)
    assert bool(timed) == (len(case["state"]) <= 26) and "▾ agent  " in above, above
    view.press(PAGE_DOWN)
    view.resize(22, 96)
    wide = view.until(lines[-2])
    assert "▾ " + title in wide

    # Another slot and back: the group and the call are as they were left.
    view.press(b"\t")
    view.until("2/2")
    view.press(b"\x1b[Z")
    back = view.until("1/2")
    assert "▾ " + title in back and lines[-2] in back and "▸ " + case["rows"][1] in back, back
    assert "▸ " + case["rows"][0] in back

    # An edit reads as a patch with its file. A long result opens where it was asked for.
    view.press(ESC, FOLD, FOLD)
    assert case["first"] in view.text() and case["rows"][0] not in view.text()
    title, lines = case["edit"]
    view.click(case["later"])
    view.click("▸ " + title)
    plain = lambda: [line.strip().removeprefix("› ") for line in view.lines()]
    shown = plain()
    assert "▾ " + title in shown, shown
    at = shown.index("▾ " + title)
    assert shown[at + 1:at + 1 + len(lines)] == lines, shown[at:at + 8]
    view.click("▾ " + title)
    view.click("▸ " + case["big"])
    shown = plain()
    assert "▾ " + case["big"] in shown, shown
    at = shown.index("▾ " + case["big"])
    assert shown[at + 1] == "$ seq 1 20000" and "1" in shown[at + 2:at + 4] and "2" in shown, shown[at:at + 6]
    assert sum("seq 1 20000" in line for line in shown if not line.startswith("Message")) == 2
    # The transcript shows both ends of a long result and says how much lies between.
    for _ in range(4):
        if "more lines · open details for all" in view.text():
            break
        view.press(PAGE_DOWN)
    shown = plain()
    at = next(n for n, line in enumerate(shown) if "more lines · open details for all" in line)
    assert shown[at - 1] == "40" and re.fullmatch(r"… \d+ more lines · open details for all", shown[at]), shown[at - 2:at + 2]
    # The call is still the chosen one, so the key closes it from wherever the pane has moved.
    view.press(b"\x1b[F", FOLD)
    view.until("▸ " + case["big"])

    # A structured result reads as named values. The result as returned is one key away.
    title, lines, returned, beside = case["data"]
    view.click("▸ " + title)
    shown = plain()
    at = shown.index("▾ " + title)
    assert shown[at + 1:at + 1 + len(lines)] == lines and '{"' not in "\n".join(shown), shown[at:at + 8]
    view.press(DETAILS)
    view.until("Message details")
    # The result as returned and what else the provider said each have their own section.
    for heading, text in (("── raw-result ──", returned), ("── raw-detail ──", beside)):
        for _ in range(8):
            if heading in view.text() and text in view.text():
                break
            view.press(b"\x1b[B" * 4)
        assert heading in view.text() and text in view.text(), (heading, view.text())
    view.press(ESC, b"\x1b[F")
    view.detach()


def run(name):
    cli("start")
    try:
        cli("new")
        cli("send", "1", "tools")
        before = records(name, CASES[name])
        if name == "codex":
            # The room keeps 32 KiB of a result. The provider's own history has the rest,
            # reached by the call's turn and ID.
            thread = json.loads(cli("list", "--json"))["slots"][0]["thread"]
            whole = cli("get", "1", "sh-big", "turn-" + thread)
            assert whole.startswith("Shell  seq 1 20000\n\tstatus completed\tcall sh-big\t"), whole[:120]
            assert whole.endswith("\n19999\n20000") and "[item clipped]" not in whole and len(whole) > 100_000
        terminal(name, CASES[name])
        # Looking changed nothing the host holds.
        assert cli("show", "1") == before
    finally:
        cli("stop", "--force")


def plain():
    """A provider nobody named: the host attributes, scopes and settles calls by what events state."""
    cli("start")
    try:
        cli("new")
        cli("send", "1", "tools")
        history = check(1, "All done")
        entries = [e.lstrip("\n") for e in history.split("\n\n")]
        held = lambda needle: [e for e in entries if needle in e]
        assert held("call x1") == [
            "tool  Lookup  find the owner\n\tstatus completed\tcall x1\tms 7\tpart fields 1\nkey: owner\nowner: core",
            # Stored as text. The tab that would have made it a record is gone.
            "tool  Legacy tool\n status completed\tcall x1\nposed",
            # The same ID in a later turn is another call.
            "tool  Lookup  again\n\tstatus completed\tcall x1\nsecond answer"], held("call x1")
        assert held("call c1") == ["tool  Grep  grep -n fold\n\tstatus failed\tcall c1\tby Critic\tparent x1"
                                   "\tpart command 1\ngrep -n fold\nno match"], held("call c1")
        # The child finished without answering its second call.
        assert held("call c2")[0].split("\n")[1] == "\tstatus no-result\tcall c2\tby Critic\tparent x1\tpart command 1"
        assert "Child says hi" in history
        view = View("attach", "1")
        shown = view.until("All done")
        lines = [line.strip() for line in view.lines()]
        own = [n for n, line in enumerate(lines) if re.fullmatch(r"▸ agent  \d\d:\d\d  Lookup  find the owner", line)]
        theirs = [n for n, line in enumerate(lines)
                  if re.fullmatch(r"▸ ↳ Critic  \d\d:\d\d  2 tools · 1 failed · 1 no result · 2 Grep", line)]
        # The parent's call and the child's two are separate rows, each under its own name.
        assert len(own) == 1 and len(theirs) == 1 and own[0] < theirs[0], shown
        assert any(re.fullmatch(r"▸ agent  \d\d:\d\d  Legacy tool", line) for line in lines), shown
        assert "folded" not in shown and "status" not in shown and "parent x1" not in shown
        view.click("↳ Critic")
        opened = view.text()
        assert "▸ Grep · failed  grep -n fold" in opened and "▸ Grep · no result  grep -n open" in opened, opened
        view.click("↳ Critic")
        view.press(ESC)
        # A search hit inside a closed group opens that call and no other.
        view.press(b"\x06no match")
        view.until("1/1")
        view.press(b"\r")
        view.until("Item c1")
        view.press(b"\r")
        found = view.until("› ▾ Grep · failed  grep -n fold")
        assert "    no match" in found and "▸ Grep · no result  grep -n open" in found, found
        # Copying the call gives the record as held, identifiers included.
        view.press(b"\x19")
        view.until("Copied")
        copied = json.loads((directory / "copy.json").read_text())["text"]
        assert "tool  " + copied == held("call c1")[0], copied
        view.detach()
        cli("send", "1", "fail")
        failed = check(1, "Provider stopped")
        assert "tool  Lookup\n\tstatus no-result\tcall y1" in failed, failed[-400:]
        # A result that names no call is refused. It is never given to the nearest one.
        cli("send", "1", "nameless")
        refused = check(1, "provider tool event needs an id")
        assert "whose result" not in refused and "\tstatus no-result\tcall z1\n" in refused, refused[-400:]
    finally:
        cli("stop", "--force")


def large():
    """One large group through a search jump, growth, a late answer and the loss of its first calls."""
    cli("start")
    try:
        for name in ("grow", "flood"):
            os.mkfifo(directory / name)
        cli("new")
        cli("send", "1", "many")
        view = View("attach", "1")
        view.until("40 tools · 1 running · 40 Probe")
        # Option-Up is the composer's. In a two-line draft it moves the caret and chooses no row.
        view.press(b"one", b"\x0f", b"two", OPTION_UP, b"X")
        shown = view.until("oneX")
        assert "›" not in shown, shown
        view.press(b"\x15")
        # A hit far down a closed group: the matching call is what the pane shows, not the
        # group's heading thirty-three rows above it.
        view.press(b"\x06finding 33")
        view.until("1/1")
        view.press(b"\r")
        view.until("Item p33")
        view.press(b"\r")
        found = view.until("› ▾ Probe  probe 33")
        assert "    finding 33" in found and "▸ Probe  probe 34" in found and "↳ Scout" not in found, found
        # Step up to the call still waiting and open it. It stays open, chosen and in place
        # as the group grows and its answer arrives.
        view.send(UP * 13)
        view.press(FOLD)
        view.until("› ▾ Probe · running  probe 20")
        (directory / "grow").write_text("go")
        grown = view.until("finding 20 arrived late")
        assert "› ▾ Probe  probe 20" in grown and "running" not in grown, grown
        # Send more items than the 512 the host holds. The first calls leave that window for the
        # host's file of earlier entries. Nothing leaves the conversation or this reader's view.
        items = [line for line in cli("events", "1", "--once").splitlines() if '"text"' in line]
        (directory / "flood").write_text(str(512 - len(items) + 8))
        # Its details stay open as the items arrive.
        view.press(DETAILS)
        assert "Item     p20" in view.until("Message details")
        history = check(1, "Many done")
        held = [int(n) for n in re.findall(r"\tcall p(\d+)\t", history)]
        assert held[0] > 1 and held == list(range(held[0], 46)) and "evicted" not in history, held
        assert re.search(r"\n\[\d+ earlier entries are not shown here · the terminal view and the export "
                         r"reach them\]\n", history), history[:300]
        exported = cli("export", "1")
        assert all(exported.count(f"\\tcall p{n}\\t") == 1 for n in range(1, 46)), len(exported)
        still = view.until("Item     p20")
        assert "finding 20 arrived late" in still and "Item evicted" not in still, still
        view.press(ESC)
        # The reader's place and the chosen call are as they were.
        after = view.until("finding 20 arrived late")
        assert after.split("\n")[1:4] == grown.split("\n")[1:4], (grown, after)
        view.press(DETAILS)
        assert "Item     p20" in view.until("Message details")
        view.press(ESC)
        for _ in range(8):
            if "↳ Scout" in view.text():
                break
            view.press(b"\x1b[5~")
        shown = view.text()
        first = 1
        left = 46 - first
        assert re.search(rf"▾ ↳ Scout  \d\d:\d\d  {left} tools · {left} Probe", shown), shown
        assert f"▸ Probe  probe {first}" in shown and f"probe {first - 1}\n" not in shown + "\n", shown
        # The call opened by the search is still open further down.
        view.send(DOWN * 13)
        assert "› ▾ Probe  probe 33" in view.until("    finding 33")
        view.detach()
    finally:
        cli("stop", "--force")
        for name in ("grow", "flood"):
            (directory / name).unlink(missing_ok=True)


def single():
    """A group of one is its call: found by search, folded by key, joined by a second call, and
    a group of two that stays whole as many more items arrive."""
    names = ("join", "shrink", "finish")
    cli("start")
    try:
        for name in names:
            os.mkfifo(directory / name)
        cli("new")
        cli("send", "1", "solo")
        view = View("attach", "1")
        lone = r"↳ Lone  \d\d:\d\d  Probe  lone probe"
        view.until("Probe  lone probe")
        assert re.search("  ▸ " + lone, view.text()), view.text()
        # A search hit in a group of one chooses the row there is, and opens it.
        view.press(b"\x06lone finding")
        view.until("1/1")
        view.press(b"\r")
        view.until("Item s1")
        view.press(b"\r")
        found = view.until("lone finding")
        assert re.search("› ▾ " + lone, found), found
        # The key folds what is chosen, and unfolds it.
        view.press(FOLD)
        closed = view.until("› ▸ ↳ Lone")
        assert "lone finding" not in closed, closed
        view.press(FOLD)
        view.until("lone finding")
        # Stepping leaves it for the row above and comes back to it.
        view.press(UP)
        away = view.until("› ▸ agent")
        assert re.search("  ▾ " + lone, away), away
        view.press(DOWN)
        view.until("› ▾ ↳ Lone")
        # A second call joins. The first stays open, the group stays chosen, and the key now
        # folds the group.
        (directory / "join").write_text("go")
        joined = view.until("2 tools · 2 Probe")
        joined = view.until("▸ Probe  second probe")
        assert re.search(r"› ▾ ↳ Lone  \d\d:\d\d  2 tools · 2 Probe", joined), joined
        assert "  ▾ Probe  lone probe" in joined and "    lone finding" in joined, joined
        view.press(FOLD)
        folded = view.until("› ▸ ↳ Lone")
        assert "Probe  lone probe" not in folded and "second probe" not in folded, folded
        (directory / "finish").write_text("go")
        check(1, "completed · Lone · solo")

        # A group of two, open, with its first call chosen and both closed.
        cli("send", "1", "pair")
        view.until("2 tools · 2 Probe")
        view.press(ESC, UP, FOLD)
        view.until("▸ Probe  edge two")
        view.press(DOWN)
        view.until("› ▸ Probe  edge one")
        # Read from further up, so the pane stays with the oldest rows as newer ones arrive.
        view.resize(12, 80)
        view.press(b"\x1b[5~")
        view.until("Reading history")
        # Inspect the first call and leave its details open.
        view.press(DETAILS)
        assert "Item     e1" in view.until("Message details")
        # More items arrive than the 512 the host holds. The first call leaves that window for
        # the host's file of earlier entries, and nothing leaves the conversation.
        items = [json.loads(line) for line in cli("events", "1", "--once").splitlines() if '"text"' in line]
        keep = next(n for n, item in enumerate(items) if item["id"] == "e2")
        count = 512 - len(items) + keep
        (directory / "shrink").write_text(str(count))
        deadline = time.monotonic() + 8
        while f'"id":"g{count - 1}"' not in cli("events", "1", "--once").replace(" ", ""):
            assert time.monotonic() < deadline, "the later items did not arrive"
        history = cli("show", "1")
        assert "\tcall e1\t" not in history and "\tcall e2\t" in history and "evicted" not in history
        assert f"[{keep} earlier entries are not shown here · the terminal view and the export reach them]" \
            in history, history[:300]
        exported = cli("export", "1")
        assert exported.count("\\tcall e1\\t") == 1 and exported.count("\\tcall e2\\t") == 1, len(exported)
        # The inspected call is still there and still the one shown.
        still = view.until("Item     e1")
        assert "Item evicted" not in still, still
        view.press(ESC)
        (directory / "finish").write_text("go")
        view.detach()
    finally:
        cli("stop", "--force")
        for name in names:
            (directory / name).unlink(missing_ok=True)


def busy():
    """Keep a tall group pinned, then return to live output by sending during a turn."""
    env["TOOLS_BUSY"] = "1"
    cli("start")
    try:
        for name in ("more", "ready"):
            os.mkfifo(directory / name)
        cli("ask", "first")
        view = View("attach", "1")
        view.until("24 tools")
        view.resize(22, 87)
        view.click("24 tools")
        opened = view.until("Reading history")
        assert "project checks." in opened, opened
        (directory / "more").write_text("go")
        pinned = view.until("New output")
        assert "End to follow · working" in pinned and "Further progress" not in pinned, pinned
        view.press(b"\x1b[F")
        assert "New output" not in view.until("Further progress")
        view.press(b"\x1b[5~")
        view.click("Reading history")
        view.until("Further progress")
        view.press(b"\x1b[5~")
        view.until("Reading history")
        view.press(b"second\r")
        live = view.until("1 queued")
        assert "Further progress" in live and "New output" not in live, live
        (directory / "ready").write_text("go")
        done = view.until("Received second")
        assert "1 queued" not in done, done
        view.detach()
    finally:
        cli("stop", "--force")
        del env["TOOLS_BUSY"]
        for name in ("more", "ready"):
            (directory / name).unlink(missing_ok=True)


def default_layout():
    """The normal layout fits the same pane. Results come from the view, not another send."""
    env["TOOLS_BUSY"] = "1"
    cli("start")
    try:
        os.mkfifo(directory / "complete")
        cli("ask", "quiet")
        env["ROOST_LAYOUT"] = "classic"
        original = View("attach", "1")
        original.until("3 tools")
        original.press(b"original draft")
        del env["ROOST_LAYOUT"]
        view = View("attach", "1")
        screen = view.until("Review the saved results")
        assert screen.lstrip().startswith("● working") and "1 active" not in screen, screen
        assert "3 tools · 1 failed · 1 running" in screen and "^W b results" in screen, screen
        assert "seen " in screen.splitlines()[0] and "seen " not in original.lines()[0], screen
        assert "running · Review the saved results" in screen.splitlines()[0], screen
        assert "running ·" not in original.lines()[0]
        view.press(b" t")
        view.until("Measure the first visible frame")
        view.press(FOLD)
        assert "Measure the first visible frame" not in view.text()
        view.press(b"/away\r")
        view.until("Away · /away to return")
        view.resize(16, 20)
        narrow = view.until("● working")
        assert narrow.lstrip().startswith("● working") and "Dictate   results" in narrow, narrow
        assert "seen" not in narrow.splitlines()[0]
        view.resize(16, 82)
        view.press(b"unsent draft")
        view.click("^W b results")
        shown = view.until("Missing fixture")
        assert "failed  Verify the release" in shown and "unsent draft" in shown, shown
        assert "Call 2/3" in shown and "────" in shown, shown
        view.press(b"\x17b")
        previous = view.until("Frame took 8 ms")
        assert "Measure the first visible frame  · shell" in previous, previous
        view.press(DETAILS)
        view.until("Item     r1")
        view.press(ESC, b"\x17b")
        view.until("No earlier result")
        view.resize(10, 56)
        view.press(b"\x1b[5~")
        history = view.until("Reading history")
        assert "running · Review" in history.splitlines()[0], history
        (directory / "complete").write_text("go")
        pinned = view.until("○ ready")
        assert "New output" in pinned and "unsent draft" in pinned, pinned
        assert "running ·" not in pinned.splitlines()[0], pinned
        view.press(b"\x1b[F")
        assert "seen " not in view.until("Finished reviewing").splitlines()[0]
        view.resize(22, 96)
        row, col = view.find("Finished reviewing")
        view.send(f"\x1b[<0;{col};{row}M\x1b[<32;{col+7};{row}M\x1b[<0;{col+7};{row}m".encode())
        actions = view.until("^Y copy").splitlines()[-1]
        assert "F2 read" in actions, actions
        view.click("^Y copy")
        view.until("Copied")
        assert json.loads((directory / "copy.json").read_text())["text"] == "Finished"
        view.click("F2 read")
        view.until("Speech finished")
        assert json.loads((directory / "tts.json").read_text())["text"] == "Finished"
        view.press(ESC)
        assert "^Y copy" not in view.lines()[-1]
        view.press(b"\x17caway\r")
        summary = view.until("1 finished")
        assert "unsent draft" in summary and "to return" not in summary, summary
        view.press(b"\x17caway\r")
        view.until("Away · /away to return")
        view.press(b"\x17caway\r")
        view.until("No slot changes")
        classic = original.until("Finished reviewing")
        assert "original draft" in classic and "Missing fixture" not in classic, classic
        original.press(b"\x15")
        original.detach()
        view.press(ESC, b"\x17b")
        view.until("Found the earlier run")
        assert "Received" not in cli("show", "1")
        view.press(b"\x15")
        view.detach()
    finally:
        cli("stop", "--force")
        env["ROOST_LAYOUT"] = "classic"
        del env["TOOLS_BUSY"]
        (directory / "complete").unlink(missing_ok=True)


def away_roster():
    """Only changed slots count; a pre-existing ready one is not a completion."""
    cli("start")
    try:
        cli("ask", "hold")
        cli("ask", "already")
        check(2, "Completed already")
        view = View("attach", "1")
        view.until("working")
        view.press(b"/away\r")
        view.until("Away · /away to return")
        cli("send", "1", "finish")
        check(1, "Completed finish")
        cli("ask", "fail")
        check(3, "Fixture failure")
        cli("ask", "review")
        view.until("1 waiting")
        view.press(b"/away\r")
        view.until("Away · 1 finished · 1 needs input · 1 failed")
        view.detach()
    finally:
        cli("stop", "--force")


def test():
    # A PTY read may split either the positioning sequence or a UTF-8 cell.
    for split in range(1, 15):
        panel = Screen(1, 7)
        frame = "abcdefg\x1b[2G│xyz│".encode()
        panel.feed(frame[:split])
        panel.feed(frame[split:])
        assert "".join(panel.grid[0]) == "a│xyz│g", (split, panel.grid)
    env.update(ROOST_PROVIDER=str(Path(__file__).resolve()), TOOLS_SIGNAL=str(directory))
    (directory / "tts").symlink_to(root / "tests/helper.py")
    env["ROOST_TTS"] = str(directory / "tts")
    default_layout()
    del env["ROOST_TTS"]
    busy()
    plain()
    single()
    large()
    del env["ROOST_PROVIDER"]
    away_roster()
    run("codex")
    env.update(HOME=str(directory), CLAUDE_CONFIG_DIR=str(directory / "config"),
               ROOST_PROVIDER=str(binary.with_name("roost-claude")),
               ROOST_CLAUDE=str(root / "tests/claude_stream.py"))
    run("claude")
    print("Tool calls grouped by caller, paired by call ID, opened by key and pointer, patches, structured "
          "results, limits, stale events, search, retention, copy, child attribution, missing and unpaired "
          "results on three providers OK")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        (directory / "copy").symlink_to(root / "tests/helper.py")
        env["ROOST_COPY"] = str(directory / "copy")
        test()
    finally:
        shutil.rmtree(directory)
