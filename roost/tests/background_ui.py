"""One warmed slot, one real adapter, scripted Claude, no model or credentials."""
import json
import os
import shutil
import sys
import time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, check, cli, directory, env, root


def test():
    log = directory / "launches"
    env.update(HOME=str(directory), CLAUDE_CONFIG_DIR=str(directory / "config"),
               ROOST_PROVIDER=str(binary.with_name("roost-claude")),
               ROOST_CLAUDE=str(root / "tests/claude_stream.py"),
               ROOST_CLAUDE_WARM="1", FIXTURE_LAUNCHES=str(log))
    cli("start")
    try:
        # No worker for the browser's initial blank display slot.
        view = Terminal("browse")
        view.expect(b"Saved threads")
        view.send(b"\x1b")
        view.expect(b"1/1")
        assert not log.exists()
        cli("catalog","1")
        assert "listing hooks-off" in log.read_text() and "session" not in log.read_text()
        assert cli("new")=="2"
        deadline=time.monotonic()+4
        while json.loads(cli("settings","2"))["model"]!="sonnet":
            assert time.monotonic()<deadline,log.read_text()
            time.sleep(.02)
        sessions=[s for s in log.read_text().splitlines() if "session" in s]
        assert len(sessions)==1
        cli("permission","2","plan")
        cli("send","2","state")
        assert "mode=plan" in check(2,"pid="+sessions[0].split()[0])
        view.send(b"/go 2\r")
        view.expect(b"State state")
        cli("model","2","haiku")
        view.expect("claude-sonnet → haiku".encode(),plain=True)
        assert json.loads(cli("settings","2"))["resolved"]=="claude-sonnet"
        view.send(b"spawn\r")
        view.expect(b"Follow-up without a prompt")
        settings = json.loads(cli("settings","2"))
        assert settings["resolved"]=="claude-haiku" and not settings["nextModel"], settings
        history = cli("show","2")
        assert "Provider follow-up" in history and "Started a helper" in history
        assert "Child finding" in history and "child-1" in history
        assert "Child finding" not in cli("show","1")
        view.send(b"hold this\x17csubagents\r")
        view.expect(b"Child finding",plain=True)
        view.send(b"\x1b")
        view.expect(b"hold this")
        view.send(b"\x15/subagents\r")
        view.expect(b"parent agent-call",plain=True)
        view.send(b"\x1b")
        assert cli("show","2")==history
        assert len(log.read_text().splitlines())==2
        view.detach()
        cli("send","2","queued approval")
        token = check(2,"/deny ").split("/deny ")[-1].split()[0]
        cli("reply","2","allow "+token)
        picked = check(2,"Picked up")
        assert "Own allow" in picked
        cli("reply","2","allow "+token,ok=False)
        print("Cold browsing, new slot warm reuse, child reports, follow-ups and private task picker OK")
    finally:
        cli("stop","--force")


if __name__=="__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test()
    finally:
        shutil.rmtree(directory)
