"""A saved page is metadata. Browsing, filtering, opening and resuming are separate acts."""
import json
import os
from pathlib import Path
import re
import shutil
import sys
import time
from uuid import UUID

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, check, cli, directory, env, root


def fixture(config, project, n):
    sid = str(UUID(int=n))
    folder = config / "projects" / re.sub(r"[^a-zA-Z0-9]", "-", str(project))
    folder.mkdir(parents=True, exist_ok=True)
    record = folder / (sid + ".jsonl")
    rows = [dict(type="user", sessionId=sid, cwd=str(project),
                 message=dict(role="user", content=f"Planning notes {n}")),
            dict(type="custom-title", sessionId=sid, customTitle=f"Archive {n:02}")]
    record.write_text("".join(json.dumps(r)+"\n" for r in rows))
    os.utime(record, (1700000000+n,)*2)
    return sid


def test():
    config = directory / ".claude"
    starts = directory / "launches"
    runner = directory / "run"
    runner.write_text('#!/bin/sh\necho "$$" >> "$HOME/launches"\nexec "$FIXTURE_CLI" "$@"\n')
    runner.chmod(0o700)
    env.update(HOME=str(directory), CLAUDE_CONFIG_DIR=str(config), ROOST_CLAUDE=str(runner),
               FIXTURE_CLI=str(root/"tests/claude_stream.py"))
    ids = [fixture(config, directory, n) for n in range(1, 33)]
    other = fixture(config, directory/"sibling", 33)
    t = Terminal("browse","claude")
    t.expect(b"Archive 32")
    assert not starts.exists()
    page = json.loads(cli("sessions"))
    assert page["provider"]=="claude" and [r["id"] for r in page["rows"]]==ids[::-1][:30]
    older = json.loads(cli("sessions","--cursor",page["next"]))
    assert [r["id"] for r in older["rows"]]==ids[1::-1] and not older["next"]
    cli("sessions","--cursor","oops",ok=False)
    assert other in cli("sessions","--all","Archive 33") and other not in cli("recent")
    assert ids[0] in cli("recent","archive 01")
    assert json.loads(cli("route","codex"))["provider"]=="codex"
    assert json.loads(cli("list","--json"))["provider"]=="claude"
    cli("--provider","codex","stop")
    t.send(b"\x0e")
    t.expect(b"Archive 01")
    t.send(b"\x02")
    t.expect(b"Archive 32")
    t.send(b"\tsibling")
    t.expect(b"Archive 33")
    t.send(b"\x15Archive 01\x06")
    t.expect(b"Archive 01")
    t.send(b"\r")
    t.expect(b"resumes on next send")
    assert not starts.exists()
    assert json.loads(cli("list","--json"))["slots"][1]["thread"]==ids[0]
    t.send(b"background\r")
    check(2,"Reply background")
    pid = int(starts.read_text())
    t.expect(b"Reply background")
    t.send(b"my draft\x10")
    t.expect(b"Conversations")
    t.send(b"\x06")
    t.expect(b"Saved threads")
    t.send(b"\x10")
    t.expect(b"Conversations")
    t.send(b"\x1b")
    t.expect(b"my draft")
    t.send(b"\x17l")
    t.expect(b"Archive 32")
    t.send(b"Archive 01\x06")
    t.expect(b"live #2")
    t.send(b"\r")
    t.expect(b"my draft")
    assert len(json.loads(cli("list","--json"))["slots"])==2
    # Open the highlighted saved session in another view. No message,
    # additional CLI process or change to the original draft.
    t.send(b"\x17l")
    t.expect(b"Archive 32")
    t.send(b"Archive 32\x0f")
    t.expect("│".encode())
    assert json.loads(cli("list","--json"))["slots"][2]["thread"]==ids[-1]
    assert int(starts.read_text())==pid
    t.send(b"\x17f")
    t.expect(b"\x1b[21;12H")
    t.send(b"\x15")
    t.detach()
    cli("stop",ok=False)
    assert json.loads(cli("list","--json"))["slots"][1]["state"]=="background"
    cli("send","2","again")
    assert f"Reply again pid={pid} resumed=True" in check(2,"Reply again")
    assert int(starts.read_text())==pid
    cli("send","2","finish background")
    check(2,"Reply finish background")
    deadline=time.monotonic()+4
    while json.loads(cli("list","--json"))["slots"][1]["state"]!="ready":
        assert time.monotonic()<deadline
        time.sleep(.02)
    cli("stop")
    print("Claude cold browser, two scopes, paging, live reuse, first send, draft and process retention OK")


if __name__=="__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test()
    finally:
        if (directory/".roost/host.sock").exists():
            cli("stop","--force")
        shutil.rmtree(directory)
