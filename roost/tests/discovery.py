"""Drive discovery and setting changes from a terminal without a model account."""
import shutil
import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from smoke import Terminal, directory, cli, check

def test():
    cli("start")
    try:
        cli("ask", "seed")
        check(1,"Completed seed")
        t=Terminal("attach","1")
        t.expect(b"1/1")
        t.send(b"\x1b[<35;2;1M")
        t.expect(b"\x1b[4;7m")
        t.send(b"?")
        t.expect(b"Type to filter")
        t.send(b"stash")
        t.expect(b"Recover a saved draft")
        t.send(b"\x1b")
        t.expect(b"\x1b[20;4H")
        t.send(b"??")
        t.expect(b"\x1b[20;5H")
        t.send(b"\x15/rev")
        t.expect(b"Inspect current work",plain=True)
        t.send(b"iew-work check\r")
        t.expect(b"skill received")
        t.send(b"keep this\x17creview-work")
        t.expect(b"/review-work",plain=True)
        t.send(b"\x1b[C")
        t.expect(b"Optional instructions")
        t.send(b"\x1b")
        t.expect(b"\x1b[20;13H")
        t.send(b"!")
        t.expect(b"keep this!")
        # The slash menu accepts a prefix. No completion Enter, no effort dialog.
        t.send(b"\x15/mo\r")
        t.expect(b"Fast fixture", plain=True)
        t.send(b"fast\r")
        t.expect(b"Setting accepted",plain=True)
        assert '"nextModel":"fixture-fast"' in cli("settings","1")
        t.send(b"/per\r")
        t.expect(b"untrusted")
        assert '"permission":"on-request"' in cli("settings","1")
        t.send(b"untrusted\r")
        t.expect(b"Setting accepted")
        assert '"permission":"untrusted"' in cli("settings","1")
        t.send(b"/eff\r")
        t.expect(b"Model default")
        t.send(b"low\r")
        t.expect(b"Setting accepted")
        assert '"nextEffort":"low"' in cli("settings","1")
        t.send(b"/no-such-command\r")
        t.expect(b"Unknown command")
        assert "no-such-command" not in cli("show","1")
        t.send(b"\x15")
        t.detach()
    finally:
        cli("stop","--force")
    print("Typed slash skills, direct palette entries, permission review and rejection OK")

if __name__=="__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test()
    finally:
        shutil.rmtree(directory)
