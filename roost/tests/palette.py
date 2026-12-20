"""Drive the command palette over a real, unsent prompt on a private PTY."""
from pathlib import Path
import re
import shutil
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, check, cli, directory, env, root


def layout():
    """Check the actual PTY bytes, including the background on the outline."""
    def panel(term, key):
        term.send(key)
        frame = term.expect("╯".encode())
        # A foreground-only outline has no square of panel fill behind it.
        edge = b"\x1b[0;38;5;245m"
        for corner in "╭╮╰╯":
            assert corner.encode() in frame
        assert edge + "╭".encode() in frame and edge + "╰".encode() in frame
        # The outline, query, selection and body share the terminal background.
        side = re.escape(edge + "│".encode())
        segments = re.findall(side + rb"(.*?)" + side, frame)
        assert segments and all(b"48;" not in row for row in segments), segments[:2]
        assert "\x1b[0;1m› ".encode() in segments[1]
        plain = re.sub(rb"\x1b\[[0-9;]*m", b"", frame).decode()
        rows = re.findall(r"\x1b\[\d+G([╭│╰][^\x1b]*)",plain)
        rows = rows[:next(i+1 for i,row in enumerate(rows) if row.endswith("╯"))]
        assert rows[0] == "╭"+"─"*(len(rows[0])-2)+"╮"
        assert all(len(row)==len(rows[0]) for row in rows),rows
        return rows

    cli("start")
    try:
        t = Terminal("attach")
        page = t.expect(b"\x1b[20;4H\x1b[?25h")
        assert b"? help" in page and b": commands" in page
        assert b"^D detach" not in page and b"0 waiting" not in page
        assert directory.name.encode() in page.split(b"\x1b[22;1H")[-1]
        assert b"\x1b[18;1H" in page and b"\x1b[20;1H" in page
        for row in (19,21):
            content=re.search(rb"\x1b\[" + str(row).encode()+rb";1H(.*?)(?:\x1b\[\d+;1H|$)",page)
            assert not content or not re.sub(rb"\x1b\[[0-9;]*[Km]",b"",content[1]).strip()
        before=cli("show","1")
        commands = panel(t,b":")
        assert re.search(r"Type to search +All Commands +1/\d+",commands[1])
        assert "Switch conversation" in commands[2] and "Ctrl-P" in commands[2]
        assert not any("Esc  Close" in line or "Tab  Category" in line for line in commands)
        t.send(b"\t")
        t.expect(b"Actions")
        t.send(b"\x1b[Z")
        t.expect(b"All Commands")
        t.send(b":a:b")
        t.expect(b":a:b")
        t.send(b"\x1b[59;6u")
        t.expect(b"All Commands")
        t.send(b"\x1b")
        t.expect(b"\x1b[20;8H")
        t.send(b"\x15\x1b[200~:literal\x1b[201~")
        t.expect(b":literal")
        t.send(b"\x15")
        t.expect(b"? help")
        for shortcut in (b"?",b"\x17h",b"/help\r",b"\x1bOP"):
            help_rows=panel(t,shortcut)
            assert len(help_rows)>len(commands) and len(help_rows[0])>len(commands[0])
            assert "Help" in help_rows[1] and "Send a draft" in help_rows[2]
            t.send(b"\x1b")
            t.expect(b"\x1b[20;4H")
        assert cli("show","1")==before
        t.detach()
    finally:
        cli("stop","--force")
    print("Rounded outline, inline search, roomier help, literal colon, Ctrl+: and paste OK")


def palette():
    cli("start")
    try:
        cli("ask", "seed")
        check(1, "Completed seed")
        t = Terminal("attach", "1")
        page = t.expect(b": commands")
        footer = re.sub(rb"\x1b\[[0-9;]*[Km]", b"", page.split(b"\x1b[22;1H")[-1])
        t.mouse(footer.index(b": commands")+2, 22)
        t.expect(b"Type to search")
        t.mouse(1, 1)
        t.expect(b"\x1b[20;4H")
        t.send(b"\x17cvoice mode\r")
        t.expect("✓ local".encode(), plain=True)
        t.send(b"voicecore\r")
        t.expect(b"local dictation", plain=True)
        t.send(b"\x17cvoice mode\r")
        t.expect("✓ VoiceCore".encode(), plain=True)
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
        t.expect(b"Help")
        t.send(b"\x1b")
        t.expect(b"\x1b[20;14H")
        draft = b"held draft"
        for close, suffix in ((b"\x1b", b"!"), (b"\x04", b"?")):
            t.send(b"\x17c")
            t.expect(b"Commands")
            t.send(b"zzzzzz\r")
            t.expect(b"No matches")
            t.send(close)
            t.expect(f"\x1b[20;{4 + len(draft)}H\x1b[?25h".encode())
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
        # Selecting a native call opens its argument field. Paste cannot submit it.
        t.send(b"\x1b[47;5uthread/delete\r")
        t.expect(b"Enter  Run request")
        t.send(b'\x1b[200~{}\r\x19\x1b[201~')
        t.expect(b"Ctrl-U to reset")
        t.send(b"\x15bad\r")
        t.expect(b"Expected a JSON object")
        t.send(b"\x1b")
        t.expect(b"\x1b[20;17H")
        assert cli("show","1") == before
        t.send(b"\x17cmodel\r")
        t.expect(b"fixture-fast")
        t.send(b"fast\r")
        t.expect(b"\x1b[20;17H")
        assert '"nextModel":"fixture-fast"' in cli("settings","1")
        t.send(b"\x17cmodel\r")
        t.expect(b"fixture-fast")
        t.send(b"fast\x1b[C")
        frame=t.expect(b"Model default")
        assert b"Reasoning effort" in frame
        t.send(b"low\r")
        t.expect(b"Setting accepted",plain=True)
        assert '"nextEffort":"low"' in cli("settings","1")
        t.send(b"\x17cskills\r")
        t.expect(b"review-work")
        t.send(b"\r")
        t.expect(b"skill received")
        t.send(b"\x17s")
        t.expect("│".encode())
        t.send(b"\x17c")
        t.expect(b"Type to search")
        termios.tcsetwinsize(t.s, (6, 20))
        t.expect(b"Commands")
        t.send(b"help\r")
        t.expect(b"Help")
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
            t.expect(f"\x1b[20;{4 + len(draft)}H".encode())
            assert draft not in cli("show", "1")
            t.send(b"\r")
            t.expect(f"Reply {draft}".encode(), plain=True)
            before = check(1, f"Reply {draft}")
            worker = re.search(rf"Reply {draft} pid=(\d+) resumed=False model={model}", before)
            assert worker and pid in (None, worker[1]), before
            pid = worker[1]
        t.send(b"/per\r")
        t.expect(b"bypassPermissions")
        t.send(b"bypass\r")
        t.expect(b"Setting accepted", plain=True)
        assert '"permission":"bypassPermissions"' in cli("settings","1")
        t.send(b":permissions\r")
        t.expect(b"Standard behavior", plain=True)
        t.send(b"default\r")
        t.expect(b"Setting accepted", plain=True)
        assert '"permission":"default"' in cli("settings","1")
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
        layout()
        palette()
        claude()
    finally:
        shutil.rmtree(directory)
