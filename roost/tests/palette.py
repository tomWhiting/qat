"""Drive the command palette over a real, unsent prompt on a private PTY."""
from pathlib import Path
import re
import shutil
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, check, cli, directory, env, root


def palette():
    cli("start")
    try:
        cli("ask", "seed")
        check(1, "Completed seed")
        t = Terminal("attach", "1")
        t.expect(b"^W c Commands")
        t.mouse(76, 22)
        t.expect(b"Type to search")
        t.mouse(1, 1)
        t.expect(b"\x1b[21;4H")
        t.send(b"\x17cvoice mode\r")
        t.expect("✓ local".encode(), plain=True)
        t.send(b"voicecore\r")
        t.expect(b"local dictation", plain=True)
        t.send(b"\x17cvoice mode\r")
        t.expect("✓ voicecore".encode(), plain=True)
        t.send(b"local\r")
        t.expect(b"Local helpers", plain=True)
        t.send(b"held draft")
        t.expect(b"held draft")
        t.send(b"\x17c")
        t.expect(b"Commands")
        for query, label in (
            (b"new", b"New conversation"),
            (b"switch", b"Switch conversation"),
            (b"resume", b"Resume saved session"),
            (b"find", b"Find in conversation"),
            (b"help", b"Keyboard shortcuts"),
        ):
            # Force a fresh result row even when the unfiltered list had it.
            t.send(b"\x15zzzzzz")
            t.expect(b"No matches")
            t.send(b"\x15" + query)
            frame = t.expect(label, plain=True)
        # Click the matching row, independent of the palette's vertical offset.
        plain = re.sub(rb"\x1b\[[0-9;]*m", b"", frame)
        row = re.findall(rb"\x1b\[(\d+);1H", plain.split(label)[0])[-1]
        t.mouse(30, int(row))
        t.expect(b"Roost    /    keys")
        t.send(b"\x1b")
        t.expect(b"held draft")
        draft = b"held draft"
        for close, suffix in ((b"\x1b", b"!"), (b"\x04", b"?")):
            t.send(b"\x17c")
            t.expect(b"Commands")
            t.send(b"zzzzzz\r")
            t.expect(b"No matches")
            t.send(close)
            t.expect(f"\x1b[21;{4 + len(draft)}H\x1b[?25h".encode())
            t.send(suffix)
            draft += suffix
            t.expect(draft)
        # Moving the query caret or releasing the mouse must not retarget Enter.
        t.send(b"\x17crename")
        t.expect(b"Change my display name")
        t.mouse(30, 6, 65)
        t.expect(b"2/2")
        t.send(b"\x1b[D\r")
        t.expect(b"Enter a new name")
        t.send(b"Rowan\r")
        t.expect(b"Rowan")
        assert "Rowan" not in cli("list", "--json"), "renamed the agent instead of the user"
        t.send(b"\x17crename agent")
        t.expect(b"Rename agent")
        t.send(b"\rFinch\r")
        t.expect(b"Message Finch")
        t.send(b".")
        t.expect(b"held draft!?.")
        assert "held draft" not in cli("show", "1")
        before = cli("show", "1")
        t.send(b"\x1flist saved threads\r")
        t.expect(b"saved-7", plain=True)
        t.send(b"\x1b")
        t.expect(b"held draft!?.")
        # A pasted newline cannot start a call, and Enter cannot confirm a write.
        t.send(b"\x1b[47;5uthread/delete\r")
        t.expect(b"Ctrl-Y  Confirm")
        t.send(b'\x1b[200~{}\r\x19\x1b[201~')
        t.expect(b"Ctrl-U to reset")
        t.send(b"\x15bad\r\x19")
        t.expect(b"Expected a JSON object")
        t.send(b"\x1b")
        t.expect(b"\x1b[21;17H")
        assert cli("show","1") == before
        t.send(b"\x17cmodel\r")
        t.expect(b"fixture-fast")
        t.send(b"fast\r")
        frame=t.expect(b"Model default")
        assert b"Reasoning effort" in frame
        t.send(b"low\r")
        t.expect(b"Setting accepted",plain=True)
        assert '"nextEffort":"low"' in cli("settings","1")
        t.send(b"\x17cskills\r")
        t.expect(b"review-work")
        t.send(b"\r")
        t.expect(b"Optional instructions")
        t.send(b"check\r")
        t.expect(b"skill received")
        t.send(b"\x17s")
        t.expect("│".encode())
        t.send(b"\x17c")
        t.expect(b"Type to search")
        termios.tcsetwinsize(t.s, (6, 20))
        t.expect(b"Commands")
        t.send(b"help\r")
        t.expect(b"Roost    /    keys")
        t.send(b"\x1b")
        t.expect(b"held draft!?.")
        t.send(b"\x15")
        t.detach()
    finally:
        cli("stop", "--force")
    print("Palette search, click, dismissal and rename preserve the unsent draft OK")


def claude():
    env.update(ROOST_TOP="model slot", ROOST_PROVIDER=str(binary.with_name("roost-claude")),
               ROOST_CLAUDE=str(root/"tests/claude_stream.py"))
    cli("start")
    try:
        t = Terminal("attach")
        t.expect(b"1/1")
        pid = None
        for draft, model in (("hello", "haiku"), ("again", "sonnet")):
            # The first choice precedes any message. The second goes to the
            # running worker and must change its next turn without restarting.
            t.send(draft.encode())
            t.expect(draft.encode())
            if pid is None:
                t.mouse(4, 1)
            else:
                t.send(b"\x17cmodel\r")
            t.expect(model.encode(), plain=True)
            t.send(model.encode() + b"\r")
            t.expect(f"\x1b[21;{4 + len(draft)}H".encode())
            assert draft not in cli("show", "1")
            t.send(b"\r")
            t.expect(f"Reply {draft}".encode(), plain=True)
            before = check(1, f"Reply {draft}")
            worker = re.search(rf"Reply {draft} pid=(\d+) resumed=False model={model}", before)
            assert worker and pid in (None, worker[1]), before
            pid = worker[1]
        t.send(b"\x17ccontext")
        t.expect(b"Show context usage")
        t.send(b"\r")
        t.expect(b'"tokens": 123', plain=True)
        t.send(b"\x1b")
        t.expect(b"1/1")
        assert cli("show", "1") == before
        t.detach()
        cli("model", "1", "unavailable")
        cli("send", "1", "withheld-model-prompt")
        assert "Reply withheld-model-prompt" not in check(1, "message not sent")
        cli("model", "1", "haiku")
        cli("send", "1", "recovered")
        assert f"Reply recovered pid={pid} resumed=False model=haiku" in check(1, "Reply recovered")
    finally:
        cli("stop", "--force")
    print("Claude draft and live model choices reuse one worker, context lookup stays out of chat OK")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        palette()
        claude()
    finally:
        shutil.rmtree(directory)
