"""Exercise the real bindings file, helper and terminal without opening an editor."""
from pathlib import Path
import os
import shutil
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, check, cli, directory, env


def test():
    home = directory / "home with spaces"
    home.mkdir()
    path = home / ".roost-keys"
    editor = directory / "fixture editor"
    editor.write_text('#!/bin/sh\n[ "$#" = 1 ] && printf "%s" "$1" > "$HOME/opened"\n')
    editor.chmod(0o700)
    env.update(ROOST_BOTTOM="keys", HOME=str(home), ROOST_KEYS_EDITOR=str(editor))
    cli("start")
    try:
        t = Terminal("attach")
        t.expect(b"^W c Commands")
        termios.tcsetwinsize(t.s, (22, 150))
        assert not path.exists()
        # Only a paused leader needs a menu. Esc consumes the leader alone.
        t.send(b" ")
        menu = t.expect(b"b Branch", plain=True)
        assert b"Agents" in menu and b"Dictate" in menu, menu[-800:]
        t.send(b"\x1b")
        t.expect(b"\x1b[20;4H\x1b[?25h")
        t.send(b"?leader")
        t.expect(b"Space a", plain=True)
        t.send(b"\x1b")
        t.expect(b"\x1b[20;4H\x1b[?25h")
        t.send(b" f")
        t.expect(b"Conversations")
        t.send(b"\x1b")
        t.expect(b"Message agent")
        t.send(b" n-text")  # No notes browser: retain the ordinary leading space.
        t.expect(b" n-text", plain=True)
        t.send(b"\x15")
        t.send(b"  d")
        t.expect(b"\x1b[20;6H\x1b[?25h")  # one literal space then d
        t.send(b"\x15 x a")
        t.expect(b" x a", plain=True)
        t.send(b"\x15 \x1b[200~ d a b\x1b[201~")
        t.expect(b" d a b", plain=True)
        t.send(b"\x15")
        t.send("café".encode())
        t.expect("café".encode(), plain=True)
        t.send(b"\x17cedit keybindings\r")
        t.expect(b"Opened keybindings")
        assert (home / "opened").read_text() == str(path)
        assert "# Option-Left = word-left" in path.read_text()
        assert not path.stat().st_mode & 0o077
        active = "Leader = ;\nCtrl-W z = help\nEnter = newline\nCtrl-Q = send\n"
        path.write_text(active)
        t.send(b"\x17creload keybindings\r")
        frame=t.expect(b"^W z help",plain=True)
        assert b"^W z help" in frame and b"F1 help" not in frame, frame[-450:]
        t.send(b"\x13;f")  # stash, then the new leader
        t.expect(b"Conversations")
        t.send(b"\x1b")
        t.expect(b"Message agent")
        t.send(b" d-leader-changed")
        t.expect(b" d-leader-changed", plain=True)
        t.send(b"\x15\x13")
        t.expect("café".encode(), plain=True)
        t.send(b"\x17zstash")
        t.expect(b"Recover a saved draft",plain=True)
        t.send(b"\x15send")
        t.expect(b"Ctrl-Q = send",plain=True)
        t.send(b"\x1b")
        t.expect(b"\x1b[20;8H\x1b[?25h")
        t.send(b"\x17ckeyboard shortcuts")
        t.expect(b"Ctrl-W z", plain=True)
        t.send(b"\x1b")
        t.expect(b"\x1b[20;8H\x1b[?25h")
        for invalid, message in (
            ("Leader = a", b"invalid leader"),
            ("Enter = send\nCtrl-M = clear", b"duplicate or overlapping chord"),
            ("x" * 65537, b"exceeds 64 KiB"),
        ):
            path.write_text(invalid)
            t.send(b"\x17creload keybindings\r")
            t.expect(message, plain=True)
            t.send(b"\x17z")
            t.expect(b"Send a draft or steer",plain=True)
            t.send(b"send")
            t.expect(b"Ctrl-Q = send",plain=True)
            t.send(b"\x1b")
            t.expect("café".encode(), plain=True)
        path.unlink()
        os.mkfifo(path)
        t.send(b"\x17creload keybindings\r")
        t.expect(b"Expected a regular bindings file", plain=True)
        # Option-left, Option-right, Option-delete and legacy Escape-b/f.
        t.send("\r東京 birds".encode())
        t.expect("東京 birds".encode(), plain=True)
        t.send(b"\x1b[1;3D\x1b[1;3C\x1b\x7f\x1bb\x1bf!\x11")
        sent = check(1, "Completed café")
        assert "café\n東京!" in sent and "birds" not in sent, sent
        t.detach()
        print("Leader, literal input, paste, edit, reload, conflict recovery, live shortcuts and Unicode word editing OK")
    finally:
        cli("stop", "--force")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test()
    finally:
        shutil.rmtree(directory)
