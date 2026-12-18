"""Review, copy and decide a specific request without handing a draft to the provider."""
import json
from pathlib import Path
import shutil
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, check, cli, directory, env, root


def codex():
    cli("start")
    try:
        cli("ask", "review")
        cli("ask", "review")
        first, second = [check(i, "/deny ").split("/deny ")[1].split()[0] for i in (1, 2)]
        t = Terminal("attach", "1")
        page = t.expect(b"^W c Commands")
        assert b'"threadId"' not in page and b"echo example" in page, page
        t.send(b"draft")
        t.expect(b"draft")
        t.mouse(7, 20)
        review = t.expect(b"A Allow once")
        assert b"echo example" in review and b"/example" in review
        t.send(b"\x19")
        t.expect(b"Copied")
        assert json.loads((directory/"copy.json").read_text())["text"] == "echo example"
        t.send(b"\x0c")
        t.expect(b'"threadId"')
        t.send(b"\x19")
        t.expect(b"Copied")
        raw = json.loads((directory/"copy.json").read_text())["text"]
        assert json.loads(raw)["command"] == "echo example"
        t.send(b"\x0c")
        t.expect(b"echo example")
        t.send(b"a")
        t.expect(b"Confirm allow")
        cli("reply", "1", "deny", first)
        t.expect(b"Result decline")
        t.send(b"\r")
        t.expect(b"Request closed")
        t.send(b"\x1b")
        t.expect(b"draft")
        assert json.loads(cli("list", "--json"))["slots"][1]["request"] == int(second)
        t.send(b"\x07")
        t.expect(b"A Allow once")
        termios.tcsetwinsize(t.s, (8, 20))
        t.expect(b"D Deny")
        t.mouse(18, 8)
        t.expect(b"Confirm deny")
        t.mouse(18, 8)
        check(2, "Result decline")
        termios.tcsetwinsize(t.s, (22, 96))
        t.expect(b"Result decline")
        t.send(b"\x1d")
        t.expect(b"draft")
        t.send(b"\x15")
        cli("ask", "review")
        third = check(3, "/allow ").split("/allow ")[1].split()[0]
        t.expect(b"1 waiting")
        t.send(b"\x07")
        t.expect(b"A Allow once")
        t.send(b"a")
        t.expect(b"Confirm allow")
        cli("interrupt", "3")
        t.expect(b"Interrupted")
        t.send(b"\r")
        t.expect(b"Request closed")
        t.send(b"\x1b")
        t.expect(b"Message ")
        t.detach()
        assert "draft" not in cli("show", "1")
        cli("reply", "2", "allow", second, ok=False)
        cli("reply", "3", "allow", third, ok=False)
    finally:
        cli("stop", "--force")


def claude():
    env.update(ROOST_PROVIDER=str(binary.with_name("roost-claude")),
               ROOST_CLAUDE=str(root/"tests/claude_stream.py"))
    cli("start")
    try:
        cli("ask", "approve")
        check(1, "/allow ")
        t = Terminal("attach", "1")
        t.expect(b"1/1")
        t.send(b"\x07")
        panel = t.expect(b"A Allow once")
        assert b"Read" in panel and b"book" in panel, panel
        t.send(b"a")
        t.expect(b"Confirm allow")
        t.send(b"\r")
        t.expect(b"Approval sent")
        assert check(1, "agent  allow").count("Approval sent") == 1
        t.detach()
    finally:
        cli("stop", "--force")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        (directory/"copy").symlink_to(root/"tests/helper.py")
        env["ROOST_COPY"] = str(directory/"copy")
        codex()
        claude()
    finally:
        shutil.rmtree(directory)
    print("Approval review, raw and action copy, stale reply, mouse and keyboard OK")
