#!/usr/bin/env python3
"""Tool calls from both providers through the real host and a real terminal.

Scripted providers only. Each makes four calls answered last first, two with
the same name, one failure, a patch, a large result and a call left without
a result. The records are read back through `roost show`, then the terminal
is driven with keys and the pointer at two widths. Run with no argument this
file is a third provider: a plain adapter whose child makes calls of its own."""
import json
import sys


def adapter():
    """Any adapter's events: a child's calls, a repeated ID in a later turn, a failed turn."""
    emit = lambda event, **values: print(json.dumps(dict(event=event, **values)), flush=True)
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


def history():
    """The provider's own search of saved history names a hit by its turn and call."""
    import os
    if os.environ["ROOST_QUERY"] == "no match":
        print(json.dumps(dict(kind="tool", text="grep -n fold\nno match", thread=os.environ["ROOST_THREAD"],
                              turn="child-a", id="c1")), flush=True)


if __name__ == "__main__" and len(sys.argv) == 1:
    import os
    history() if os.environ.get("ROOST_OPERATION") == "search" else adapter()
    sys.exit(0)

import os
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
UP, DOWN, FOLD, DETAILS, ESC = b"\x1b[1;3A", b"\x1b[1;3B", b"\x1b[15~", b"\x0c", b"\x1b"


class Screen:
    """What the terminal shows: cursor moves, erases and printed text."""
    def __init__(self, rows, cols):
        self.size = (rows, cols)
        self.grid = [[" "] * cols for _ in range(rows)]
        self.r = self.c = 0
        self.rest = b""

    def feed(self, data):
        data = self.rest + data
        cut = data.rfind(b"\x1b")
        self.rest = b""
        if cut >= 0 and not TOKEN.match(data, cut):
            data, self.rest = data[:cut], data[cut:]
        for m in TOKEN.finditer(data):
            args, final, text = m.group(1), m.group(2), m.group(3)
            if text is not None:
                for ch in text.decode("utf8", "replace"):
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
        while select.select([self.m], [], [], settle)[0]:
            self.screen.feed(os.read(self.m, 65536))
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
        first="8 tools · 6 Shell, 1 Edit, 1 docs / search  · 1 failed  · 1 no result",
        rows=["Shell  git diff --stat | tail -5", "Shell  git log --oneline | head -3",
              "Shell  git status --short | wc -l  · failed", "Shell  cat roost/README.md", "Edit  src/lib.rs",
              "docs / search  query: fold", "Shell  seq 1 20000", "Shell  sleep 600  · no result"],
        opened=["$ git diff --stat | tail -5", "cwd: /project", "lorien/docs/design.md  | 14 ++-", "5 files changed"],
        failed=("Shell  git status --short | wc -l", ["$ git status --short | wc -l", "cwd: /project",
                "wc: stdin: read: Bad file descriptor", "failed · exit 2"]),
        edit=("Edit  src/lib.rs", ["src/lib.rs", "@@ -7,1 +7,2 @@", "-let a = 1;", "+let a = 2;", "+let b = 3;"]),
        call="sh-a", raw=None, big="Shell  seq 1 20000",
    ),
    claude=dict(
        first="4 tools · 3 Bash, 1 Read  · 1 failed",
        rows=["Bash  Summarise size of uncommitted changes", "Bash  Show recent commits",
              "Bash  Count changed files  · failed", "Read  roost/README.md · lines 1–20"],
        opened=["$ git diff --stat | tail -5", "lorien/docs/design.md  | 14 ++-", "5 files changed"],
        failed=("Bash  Count changed files", ["$ git status --short | wc -l", "Exit code 1",
                "wc: stdin: read: Bad file descriptor", "failed"]),
        edit=("Edit  src/lib.rs", ["src/lib.rs", "@@ -7,1 +7,2 @@", "-let a = 1;", "+let a = 2;", "+let b = 3;",
                                   "The file src/lib.rs has been updated."]),
        call="call-a", raw='{"command": "git diff --stat | tail -5", "description": "Summarise', big="Bash  seq 1 20000",
    ),
)


def records(name, case):
    """What the host holds: one record per call, in call order, each with its own result."""
    history = check(1, "All done")
    # A record that ends with a section ends with its newline.
    entries = [e.lstrip("\n") for e in history.split("\n\n")]
    facts = lambda entry: (entry.split("\n") + [""])[1].split("\t")
    calls = [next(f[5:] for f in facts(e) if f.startswith("call ")) for e in entries if "call " in "".join(facts(e))]
    record = lambda call: next(e for e in entries if "call " + call in facts(e))
    assert len(calls) == len(set(calls)), calls
    if name == "codex":
        assert calls == ["sh-a", "sh-b", "sh-c", "sh-d", "patch", "mcp", "sh-big", "sh-lost"], calls
        assert record("sh-a") == ("command  Shell  git diff --stat | tail -5\n"
            "\tstatus completed\tcall sh-a\texit 0\tms 12\tpart command 1\tpart fields 1\n"
            "git diff --stat | tail -5\ncwd: /project\n lorien/docs/design.md  | 14 ++-\n 5 files changed"), record("sh-a")
        # Output streamed before the command finished is replaced by the whole, not repeated.
        assert record("sh-b").endswith("cwd: /project\n9ddcf1a Apply Roost menu choices on Enter")
        assert "\tstatus failed\tcall sh-c\texit 2\t" in record("sh-c")
        # The patch as last revised and applied, once.
        patch = record("patch")
        assert patch.startswith("files  Edit  src/lib.rs\n\tstatus completed\tcall patch\tpart path 1\tpart diff 4\n"), patch
        assert patch.endswith("src/lib.rs\n@@ -7,1 +7,2 @@\n-let a = 1;\n+let a = 2;\n+let b = 3;")
        mcp = record("mcp")
        assert mcp.startswith("tool  docs / search  query: fold\n\tstatus completed\tcall mcp\tms 40\tpart fields 2\tpart raw 1\n"), mcp
        assert mcp.endswith('query: fold\nfilters.kind[0]: guide\n{"query": "fold", "filters": {"kind": ["guide"]}}\n'
                            "hits[0].title: Fold\nhits[0].score: 3"), mcp
        assert "\tstatus no-result\tcall sh-lost\t" in record("sh-lost")
        big = record("sh-big")
    else:
        assert calls == ["call-a", "call-b", "call-c", "call-d", "call-e", "call-f", "call-g", "call-zzz"], calls
        assert record("call-a") == ("tool  Bash  Summarise size of uncommitted changes\n"
            "\tstatus completed\tcall call-a\tpart command 1\tpart raw 1\n"
            "git diff --stat | tail -5\n"
            '{"command": "git diff --stat | tail -5", "description": "Summarise size of uncommitted changes"}\n'
            " lorien/docs/design.md  | 14 ++-\n 5 files changed"), record("call-a")
        assert "\tstatus failed\tcall call-c\t" in record("call-c") and record("call-c").endswith("Bad file descriptor")
        assert record("call-d").startswith("tool  Read  roost/README.md · lines 1–20\n\tstatus completed\t")
        # The proposal is replaced by the patch Claude applied. Neither is lost or doubled.
        edit = record("call-e")
        assert "\tstatus completed\tcall call-e\tpart path 1\tpart diff 4\tpart raw 1\n" in edit, edit
        assert edit.count("+let b = 3;") == 1 and "@@ -7,1 +7,2 @@" in edit and edit.endswith("has been updated.")
        assert '"old_string": "let a = 1;"' in edit
        assert "\tstatus no-result\tcall call-g\t" in record("call-g") and "filters.limit: 3" in record("call-g")
        assert record("call-zzz") == "tool  Result\n\tunpaired call\tstatus completed\tcall call-zzz\nstray", record("call-zzz")
        big = record("call-f")
    # A large result is kept to the item limit and says it was cut.
    assert 30_000 < len(big) < 33_000 and big.endswith("\n… [item clipped]") and "\n1\n2\n3\n" in big, len(big)
    # No call or result is recorded twice, and none under a made-up key.
    assert history.count("Summarise size") <= 2 and "result." not in history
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
    assert not any(row.split("  ·")[0] in shown for row in case["rows"]), shown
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

    # A narrow pane keeps what was open and loses no text.
    view.resize(22, 44)
    narrow = view.until(lines[-2][:30])
    assert "▾ " + title[:20] in narrow and "folded" not in narrow, narrow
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
    if name == "claude":
        second = view.find("1 Edit, 1 Bash")[0]
        view.mouse(4, second)
        view.lines()
    else:
        view.click(case["first"])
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
    view.press(b"\x1b[F")
    view.detach()


def run(name):
    cli("start")
    try:
        cli("new")
        cli("send", "1", "tools")
        before = records(name, CASES[name])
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
                  if re.fullmatch(r"▸ ↳ Critic  \d\d:\d\d  2 tools · 2 Grep  · 1 failed  · 1 no result", line)]
        # The parent's call and the child's two are separate rows, each under its own name.
        assert len(own) == 1 and len(theirs) == 1 and own[0] < theirs[0], shown
        assert any(re.fullmatch(r"▸ agent  \d\d:\d\d  Legacy tool", line) for line in lines), shown
        assert "folded" not in shown and "status" not in shown and "parent x1" not in shown
        view.click("↳ Critic")
        opened = view.text()
        assert "▸ Grep  grep -n fold  · failed" in opened and "▸ Grep  grep -n open  · no result" in opened, opened
        view.click("↳ Critic")
        view.press(ESC)
        # A search hit inside a closed group opens that call and no other.
        view.press(b"\x06no match")
        view.until("1/1")
        view.press(b"\r")
        view.until("Item c1")
        view.press(b"\r")
        found = view.until("› ▾ Grep  grep -n fold  · failed")
        assert "    no match" in found and "▸ Grep  grep -n open  · no result" in found, found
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


def test():
    env.update(ROOST_PROVIDER=str(Path(__file__).resolve()))
    plain()
    del env["ROOST_PROVIDER"]
    run("codex")
    env.update(HOME=str(directory), CLAUDE_CONFIG_DIR=str(directory / "config"),
               ROOST_PROVIDER=str(binary.with_name("roost-claude")),
               ROOST_CLAUDE=str(root / "tests/claude_stream.py"))
    run("claude")
    print("Tool calls grouped by caller, paired by call ID, opened by key and pointer, "
          "patches, limits, search, copy, child attribution, missing and unpaired results on three providers OK")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        (directory / "copy").symlink_to(root / "tests/helper.py")
        env["ROOST_COPY"] = str(directory / "copy")
        test()
    finally:
        shutil.rmtree(directory)
