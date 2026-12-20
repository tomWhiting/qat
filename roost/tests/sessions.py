"""A saved page is metadata. Browsing, filtering, opening and resuming are separate acts."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time
from uuid import UUID

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import wait_for_daemon, Terminal, binary, check, cli, directory, env, root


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
    env.update(HOME=str(directory), ROOST_DEVICE_DIR=str(directory/"devices"), CLAUDE_CONFIG_DIR=str(config), ROOST_CLAUDE=str(runner),
               FIXTURE_CLI=str(root/"tests/claude_stream.py"))
    ids = [fixture(config, directory, n) for n in range(1, 33)]
    other = fixture(config, directory/"sibling", 33)
    t = Terminal("browse","claude")
    t.expect(b"Archive 32")
    assert not starts.exists()
    page = json.loads(cli("sessions"))
    assert page["provider"]=="claude" and [r["id"] for r in page["rows"]]==ids[::-1][:30]
    assert page["rows"][0]["updated"] == 1700000032
    assert json.loads(cli("list","--json"))["slots"][0]["updated"] == 0
    older = json.loads(cli("sessions","--cursor",page["next"]))
    assert [r["id"] for r in older["rows"]]==ids[1::-1] and not older["next"]
    cli("sessions","--cursor","oops",ok=False)
    assert other in cli("sessions","--all","Archive 33") and other not in cli("recent")
    assert ids[0] in cli("recent","archive 01")
    assert json.loads(cli("route","codex"))["provider"]=="codex"
    assert json.loads(cli("list","--json"))["provider"]=="claude"
    records = json.loads(cli("--provider","codex","sessions","--all"))["rows"]
    assert {r["id"]:r["updated"] for r in records} == {"saved-7":1735689600, "other-8":0}
    cli("--provider","codex","stop")
    t.send(b"\x0e")
    t.expect(b"Archive 01")
    t.send(b"\x02")
    t.expect(b"Archive 32")
    t.send(b"\tsibling")
    t.expect(b"Archive 33")
    # Only this selected folder. Clearing text must keep the project filter.
    t.send(b"\x14\x15")
    t.expect("sibling · 1".encode())
    # The picker also searches the path. A PID containing "32" makes
    # "Archive 32" match the sibling's Archive 33. Use the exact thread ID.
    t.send(ids[-1].encode())
    t.expect(b"No matches on this page")
    t.send(b"\x14")
    t.expect(b"Archive 32")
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
    # A cold second provider requires an explicit request. Its saved page is
    # listed alongside the live Claude worker without changing either slot.
    t.send(b"\x17l")
    t.expect(b"Archive 32")
    assert [h["provider"] for h in json.loads(cli("device"))["hosts"]]==["claude"]
    t.send(b"\x0c")
    t.expect(b"Saved work")
    # Advance and rewind a pair of distinct, opaque provider cursors.
    t.send(b"\x0e")
    t.expect(b"Rare title")
    t.send(b"\x02")
    t.expect(b"Saved work")
    t.send(b"codex Saved work\r")
    t.expect(b"Recovered work")
    assert int(starts.read_text())==pid
    t.send(b"hold\r")
    t.expect(b"hold")
    def codex(*args):
        return cli("--provider","codex",*args)
    live = json.loads(codex("list","--json"))["slots"]
    assert len(live)==1 and live[0]["updated"]>0
    assert json.loads(cli("list","--json"))["slots"][1]["updated"]>0
    t.send(b"codex draft\x17l")
    t.expect(b"Archive 32")
    t.send(b"claude background\r")
    t.expect(b"my draft")
    assert len(json.loads(cli("list","--json"))["slots"])==2
    t.send(b"\x17l")
    t.expect(b"Saved work")
    t.send(b"codex working saved-7\r")
    t.expect(b"codex draft")
    t.send(b"\x15\x17l")
    t.expect(b"Archive 32")
    t.send(b"claude background\r")
    t.expect(b"my draft")
    t.send(b"\x17l")
    t.expect(b"Saved work")
    t.send(b"codex working\x0f")
    t.expect("│".encode())
    assert json.loads(codex("list","--json"))["slots"][0]["state"]=="working"
    assert json.loads(cli("list","--json"))["slots"][1]["state"]=="background"
    assert int(starts.read_text())==pid
    t.send(b"finish codex\r")
    t.expect(b"Completed finish codex")
    t.send(b"\x17f")
    t.expect(b"\x1b[20;12H")
    # A third host in a different directory also owns slot 1. Tab broadens
    # discovery without launching a second provider there.
    sibling=directory/"sibling"
    sibling.mkdir()
    def remote(*args):
        return subprocess.check_output([binary,*args],cwd=sibling,env=env,text=True,timeout=10).strip()
    try:
        assert remote("ask","remote marker")=="1"
        remote("name","1","Kestrel")
        t.send(b"\x17l")
        t.expect(b"Saved work")
        t.send(b"\tsibling codex")
        t.expect(b"Kestrel")
        t.send(b"\r")
        t.expect(b"Message Kestrel")
        t.send(b"\x17l")
        t.expect(b"Saved threads")
        t.send(b"\tclaude background")
        t.expect(b"live #2")
        t.send(b"\r")
        t.expect(b"my draft")
        assert len(json.loads(cli("device"))["hosts"])==3
        assert len(json.loads(remote("list","--json"))["slots"])==1
    finally:
        if (sibling/".roost/host.sock").exists():
            remote("stop","--force")
    # Changing focus leaves both views intact. A replacement host cannot
    # inherit a pending selection even if it reuses the same slot number.
    t.send(b"\x17l")
    t.expect(b"Saved work")
    t.send(b"codex saved-7")
    t.expect(b"codex saved-7")
    codex("stop")
    assert codex("ask","replacement")=="1"
    t.send(b"\r")
    t.expect(b"Host changed")
    assert len(json.loads(codex("list","--json"))["slots"])==1
    codex("stop","--force")
    # Open the highlighted saved session in another view. No message,
    # additional CLI process or change to the original draft.
    t.send(b"\x17l")
    t.expect(b"Archive 32")
    t.send(ids[-1].encode()+b"\x0f")
    beside = t.expect(b"3/3")
    if b"claude" not in beside:
        t.expect(b"claude")
    assert json.loads(cli("list","--json"))["slots"][2]["thread"]==ids[-1]
    assert int(starts.read_text())==pid
    t.send(b"\x17f")
    t.expect(b"\x1b[20;12H")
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
    print("Mixed sessions, project scopes, paging, live reuse, stale selection, draft and worker retention OK")


if __name__=="__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test()
    finally:
        if (directory/".roost/codex.sock").exists():
            cli("--provider","codex","stop","--force")
        if (directory/".roost/host.sock").exists():
            cli("stop","--force")
        wait_for_daemon(directory/"devices")
        shutil.rmtree(directory)
