#!/usr/bin/env python3
"""A real terminal + local JSON-RPC peer + independent Git inspection."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

fixtures = Path(__file__).resolve().parents[2] / "touchstone" / "fixtures"


def fixture(key):
    return (fixtures / (key + ".md")).read_text()


def emit(**frame):
    print(json.dumps(frame), flush=True)


def peer():
    waiting = None
    for line in sys.stdin:
        request = json.loads(line)
        if "id" not in request:
            continue
        method, ident = request["method"], request["id"]
        params = request.get("params", {})
        if method == "initialize":
            result = {"scopedText": not Path("old").exists()}
        elif method == "thread/resume":
            items = [dict(type="agentMessage", id="a", text=fixture("A"))]
            if Path("resume-tool").exists():
                items = [dict(type="commandExecution", id="x",command="echo x",status="inProgress")]
            if Path("replay").exists():
                items += [dict(type="agentMessage",id=f"s{i}",text=f"recovered {i}") for i in range(4)]
            result = dict(thread=dict(id=params["threadId"], cwd=os.getcwd()), model="fixture",
                          initialTurnsPage={"data": [dict(id="next" if Path("resume-tool").exists() else "old", items=items)]})
        elif method == "thread/sampleText":
            prompt = params["prompt"]
            with open("requests", "a") as log:
                print(json.dumps(params), file=log)
            assert params["threadId"] == "saved-1"
            if "wait here" in prompt:
                waiting = ident
                continue
            key = "B" if "prepare plan" in prompt else "E" if "compete" in prompt else "D"
            result = dict(responseId=f"r{ident}", text=fixture(key), inputTokens=70, cachedInputTokens=40, outputTokens=8)
        elif method == "thread/sample/cancel":
            assert params["requestId"] == waiting
            emit(id=waiting, error={"code": -32603, "message": "sample canceled"})
            waiting = None
            result = {}
        elif method == "turn/start" and params["input"][0]["text"]=="saturate":
            with open("turns","a") as log:
                print("saturate",file=log)
            emit(id=ident,result=dict(turn=dict(id="old",status="inProgress")))
            for n in range(70):
                # Repeated native notifications can outrun durable writes.
                emit(method="item/completed",params=dict(threadId="saved-1",turnId="old",
                     item=dict(type="agentMessage",id=f"s{n%6}",text=f"recovered {n%6}")))
            emit(method="turn/completed",params=dict(threadId="saved-1",turn=dict(id="old",status="completed")))
            continue
        elif method == "turn/start":
            with open("turns","a") as log:
                print(params["input"][0]["text"],file=log)
            assert params["input"][0]["text"] == "continue"
            if not Path("old").exists():
                # An ordinary shell can read the prompt even while Git is blocked.
                repo, = Path(".touchstone/sessions").glob("*/prime")
                assert any(p.read_text()=="continue" for p in repo.glob("*/*/*/*.md"))
            emit(id=ident, result=dict(turn=dict(id="next", status="inProgress")))
            def item(phase, **details):
                emit(method="item/" + phase, params=dict(threadId="saved-1",turnId="next",item=details))
            item("completed",type="userMessage", id="q",content=[dict(type="text",text="continue")])
            for key in ["x","y"]:
                item("started",type="commandExecution",id=key,command="echo "+key)
            for key in ["y","x"]:
                item("completed",type="commandExecution",id=key,command="echo "+key,
                     aggregatedOutput=key+"-result",exitCode=0,status="completed")
            for delta in ["hel","lo"]:
                emit(method="item/agentMessage/delta",params=dict(threadId="saved-1",turnId="next",itemId="b",delta=delta))
            for _ in range(2):
                item("completed",type="agentMessage",id="b",text="hello")
            item("completed",type="agentMessage",id="long",text="x"*33000+"retain me")
            # Push the original out of the 256 KiB presentation with transient notices.
            for _ in range(9):
                emit(method="warning",params=dict(threadId="saved-1",message="."*32768))
            emit(method="item/agentMessage/delta",params=dict(threadId="saved-1",turnId="next",itemId="c",delta="cut short"))
            emit(method="turn/completed", params=dict(threadId="saved-1",
                                                     turn=dict(id="next", status="completed")))
            if waiting is not None:
                for text in ["\nPeak memory was 18 MiB.\n", "late duplicate"]:
                    emit(id=waiting, result=dict(responseId=f"r{waiting}", text=text))
                waiting = None
            continue
        else:
            result = {}
        emit(id=ident, result=result)


if sys.argv[1:] == ["app-server"]:
    peer()
    sys.exit()

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, check, cli, directory, env, wait_for_daemon


def submitted():
    return [json.loads(s)["prompt"] for s in (directory / "requests").read_text().splitlines()]


def ticket(text):
    return text.splitlines()[0].split()[1]


def test():
    env.pop("TOUCHSTONE_HOME",None)
    sessions = directory / ".touchstone/sessions"
    env.update(ROOST_CODEX=str(Path(__file__).resolve()), HOME=str(directory))
    cli("start")
    slot = cli("resume", "saved-1")
    check(slot, "Can we open")

    def ts(*args, **opts):
        return cli("touchstone", slot, *args, **opts)

    def git(*args):
        return subprocess.check_output(["git", "-C", repo, *args]).decode()

    ts("wrong-thread\tkeep", ok=False)
    ts("keep", "99999", ok=False)
    # No selection yet. The original must already exist, independently of a view.
    deadline = time.monotonic() + 6
    while not any(p.read_text()==fixture("A") for p in sessions.glob("*/prime/*/*/*/*.md")):
        assert time.monotonic()<deadline, "no shell-readable reply before selection"
        time.sleep(.03)
    assert not list((directory/".roost").glob(".*.events"))
    cli("stop")
    (directory/"resume-tool").touch()
    cli("start")
    slot=cli("resume","saved-1")
    check(slot,"echo x")
    # Provider no longer has the original. Recover exclusively from this project.
    ts("messages")
    (directory/"resume-tool").unlink()
    cli("stop")
    cli("start")
    slot=cli("resume","saved-1")
    check(slot,"Can we open")
    ts("messages")
    repo, = sessions.glob("*/prime")
    assert not list((directory/".roost").glob("touchstone-*"))
    assert ts("path") == str(repo)
    first, = repo.glob("*/*/*/*.md")
    a = git("log","-1","--format=%H","--",str(first.relative_to(repo))).strip()
    assert git("show", f"{a}:{first.relative_to(repo)}") == fixture("A")
    assert "Role: assistant" in git("log", "-1", "--format=%B",a)
    assert 'Status: snapshot' in git("log","--format=%B")
    before_keep=git("rev-parse","HEAD").strip()
    view = Terminal("attach", slot)
    view.expect(b"Can we open")
    view.send(b"draft still here")
    view.expect(b"draft still here")
    view.send(b"\x1b[<0;3;3M\x1b[<32;13;3M\x1b[<0;13;3m")
    view.expect(b"copy selection")
    view.send(b"\x17ckeep as touchstone\r")
    view.expect(b"Kept")
    assert not (directory/"requests").exists() and git("rev-parse","HEAD").strip()==before_keep
    kept = next(line.split()[0] for line in ts("list").splitlines() if " pinned " in line)
    assert "Can we open" in ts("open",kept) and "every message" not in ts("open",kept)
    view.send(b"\x1b")
    view.expect(b"draft still here")
    view.send(b"\x17ctouchstone history\r")
    view.expect(b"Start agent from pinned", plain=True)
    view.send(b"assign from pinned\r")
    view.expect(b"Describe the task", plain=True)
    view.send(b"prepare plan\r")
    view.expect(b"Review Touchstone", plain=True)
    assert "Can we open\n" in submitted()[0] and "every message" not in submitted()[0], submitted()[0]
    view.send(b"d")
    view.expect(b"Declined")
    view.send(b"\x1b")
    view.expect(b"draft still here")
    repo, = sessions.glob("*/prime")
    assert not list((directory/".roost").glob("touchstone-*"))
    assert ts("path") == str(repo)
    first, = repo.glob("*/*/*/*.md")
    assert first.read_text() == fixture("A")
    view.send(b"\x17ctouchstone history\r")
    view.expect(b"Assign from pinned", plain=True)
    view.send(b"assign from pinned\r")
    view.expect(b"Describe the task", plain=True)
    view.send(b"prepare plan\r")
    view.expect(b"Review Touchstone")
    view.send(b"a")
    view.expect(b"Accepted")
    view.send(b"\x1b")
    view.expect(b"draft still here")
    view.send(b"\x17ctouchstone history\r")
    view.expect(b"Assign from accepted", plain=True)
    before = len(submitted())
    view.send(b"accepted\r")
    view.expect(b"Restoration", plain=True)
    view.send(b"\x1b")
    view.expect(b"draft still here")
    assert len(submitted()) == before
    view.send(b"\x15")
    view.detach()
    doc, = (p for p in repo.glob("*/*/*/*.md") if p!=first)
    assert first.read_text()==fixture("A") and doc.read_text()==fixture("B")
    assignment = next(line.split()[0] for line in ts("list").splitlines() if " accepted " in line)
    b = git("rev-parse", "HEAD").strip()
    # Simulate interruption between publishing acceptance and the job receipt.
    branch = "refs/heads/job-" + assignment
    git("update-ref",branch,git("rev-parse",branch+"^").strip())
    assert "Already accepted" in ts("accept",assignment)
    assert git("rev-parse","HEAD").strip()==b
    assert git("show",b+":"+str(doc.relative_to(repo)))==fixture("B")
    # A view stops waiting. The parent continues and the pending reply survives.
    def pending():
        child = subprocess.Popen([binary, "touchstone", slot, "work", assignment+":15..44", "wait here"],
                                 cwd=directory, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        deadline = time.monotonic() + 6
        while True:
            running = [s.split()[0] for s in ts("list").splitlines() if " running " in s]
            if running and "wait here" in submitted()[-1]:
                return child, running[0]
            assert time.monotonic() < deadline and child.poll() is None

    child, worker = pending()
    def checkout(job):
        listing=git("worktree","list","--porcelain").split("\n\n")
        block=next(x for x in listing if f"branch refs/heads/job-{job}" in x)
        return Path(block.splitlines()[0].removeprefix("worktree "))
    sibling=checkout(worker)
    assert (sibling/doc.relative_to(repo)).read_text()==fixture("B")
    assert subprocess.check_output(["git","-C",sibling,"status","--porcelain"])==b""

    subprocess.run(["git","-C",sibling,"-c","user.name=Fixture","-c","user.email=f@localhost",
                    "-c","core.hooksPath=/dev/null","commit","--allow-empty","-qm","During dispatch"],check=True)
    child.terminate()
    child.wait(timeout=3)
    def idle_save():
        if sys.platform == "darwin":
            deadline = time.monotonic() + 6
            while git("show", f"HEAD:{doc.relative_to(repo)}") != doc.read_text():
                assert time.monotonic() < deadline, "no automatic editor save"
                time.sleep(.05)

    doc.write_text(fixture("C"))
    idle_save()
    lock=repo/".git/index.lock"
    lock.touch()
    cli("send", slot, "continue")
    check(slot,"cut short")
    assert lock.exists()
    assert any(p.read_text()=="continue" for p in repo.glob("*/*/*/*.md"))
    lock.unlink()
    deadline = time.monotonic() + 6
    while " proposed " not in ts("list"):
        assert time.monotonic() < deadline
    assert "Can we open" not in check(slot, "cut short")
    # No history client drives publication.
    deadline=time.monotonic()+7
    while not any(p.read_text()=="cut short" for p in repo.glob("*/*/*/*.md")):
        assert time.monotonic()<deadline, "missing automatic Git history"
        time.sleep(.03)
    messages = ts("messages")
    assert str(first.relative_to(repo)) in messages and "assistant" in messages, messages
    assert sorted(p.read_text() for p in repo.glob("*/*/*/*.md")) == sorted([fixture("A"),fixture("C"),"continue","hello","cut short","x"*33000+"retain me"])
    def path_of(body):
        return str(next(p for p in repo.glob("*/*/*/*.md") if p.read_text()==body).relative_to(repo))
    ts("keep", path_of("cut short"), ok=False)
    ts("keep", "../bad.md", ok=False)
    long = ts("keep", path_of("x"*33000+"retain me")+":33000..33009")
    assert ts("open",ticket(long)).splitlines()[-1]=="retain me"
    c = git("rev-parse", "HEAD").strip()
    events = git("log","--format=%B",b+"..HEAD")
    assert "Event: save" in events and "Delivery: acknowledged" in events
    assert events.count("Role: user") == 1 and "Status: incomplete" in events
    items = [json.loads(line[8:]) for line in events.splitlines() if line.startswith("Native: ")]
    assert [v["id"] for v in reversed(items)] == ["x","y","y","x"]
    assert [v["aggregatedOutput"] for v in items[:2]] == ["x-result","y-result"]
    d = ts("preview", worker)
    e = ts("work", assignment+":15..44", "compete")
    assert doc.read_text() == fixture("C")
    assert (sibling/doc.relative_to(repo)).read_text()==fixture("B")
    assert any("Peak memory" in p.read_text() for p in sibling.glob("*/*/*/*.md"))
    assert checkout(ticket(e))!=sibling
    assert subprocess.check_output(["git","-C",sibling,"status","--porcelain"])==b""

    for prompt in submitted()[-2:]:
        assert b in prompt and "[15..44)" in prompt and fixture("B")[15:44] in prompt
        assert "Preserve timestamps" not in prompt and "prepare plan" not in prompt
    assert "Peak memory" in d and "late duplicate" not in d
    # A plain Git commit in the linked checkout cannot obscure the receipt.
    subprocess.run(["git","-C",sibling,"-c","user.name=Fixture","-c","user.email=f@localhost",
                    "-c","core.hooksPath=/dev/null","commit","--allow-empty","-qm","Independent note"],check=True)
    assert ts("preview",worker)==d
    assert "proposed" in ts("list",worker)
    assert ts("path").strip()==str(repo)
    ref=f"{b}:{doc.relative_to(repo)}:15..44"
    assert ts("open",ref).rstrip().endswith(fixture("B")[15:44].rstrip())
    assert "echo x" in git("log","--format=%s")
    # A real worker returns just one finding. Only the editor checks the box.
    doc.write_text(fixture("C").replace("[ ]","[x]",1))
    ts("append", worker, kept, ok=False)
    ts("append", worker, assignment)
    assert doc.read_text() == fixture("F"), doc.read_text()
    assert git("show", "-s", "--format=%P").strip() != c
    cite = re.search(r"^Source: (.+)$", git("show", "-s", "--format=%B"), re.M)[1]
    assert git("show", cite) == "\nPeak memory was 18 MiB.\n"
    assert fixture("E") in ts("preview",ticket(e))
    assert "compete" not in ts("open",ticket(e))
    more = ts("work",ticket(e),"read proposal")
    assert fixture("E") in submitted()[-1] and "compete" not in submitted()[-1]
    ts("decline",ticket(more))
    # Current is an explicit choice. This captures an editor-style replacement
    # and uses it for this request only. The previous assignment still pins B.
    edited = doc.with_suffix(".new")
    edited.write_text("Today's edit\n")
    edited.replace(doc)
    idle_save()
    now = ts("work", assignment+"@current", "compare")
    assert "Today's edit" in submitted()[-1]
    assert git("show", f"HEAD:{doc.relative_to(repo)}") == doc.read_text()
    ts("decline", ticket(now))
    assert doc.read_text() == "Today's edit\n"
    child, key = pending()
    assert b in submitted()[-1] and "Today's edit" not in submitted()[-1]
    cli("stop", ok=False)
    ts("cancel", key)
    assert child.wait(timeout=5) != 0 and "cancelled" in ts("list")
    child, key = pending()
    cli("stop", "--force")
    child.wait(timeout=5)
    count = len(submitted())
    head = git("rev-parse","HEAD")
    cli("start")
    slot = cli("resume", "saved-1")
    check(slot, "Can we open")
    ts("messages")
    assert head == git("rev-parse","HEAD")
    old = ts("keep", str(first.relative_to(repo))+":0..11")
    assert a in old and ts("open",ticket(old)).splitlines()[-1]=="Can we open"
    assert len(submitted())==count and a in ts("preview",kept)
    assert "response r" in (receipt := ts("preview",assignment)) and "70 in · 40 cached · 8 out" in receipt
    # A different checkout cannot receive the next submission.
    moved=repo.with_suffix(".away")
    repo.rename(moved)
    try:
        cli("send",slot,"do not send me")
        check(slot, "not sent")
        assert "do not send me" in ts("draft")
        assert (directory / "turns").read_text()=="continue\n"
    finally:
        moved.rename(repo)
    cli("stop","--force")
    env["ROOST_CODEX_TOUCHSTONE"] = "off"
    cli("start")
    assert "scoped" not in cli("capabilities").split()
    slot = cli("resume","saved-1")
    check(slot,"Can we open")
    ts("work",kept,"unsupported",ok=False)
    assert "do not send me" in ts("draft")
    cli("stop")
    for mode in ("record","scoped"):
        env["ROOST_CODEX_TOUCHSTONE"]=mode
        cli("start")
        caps=cli("capabilities").split()
        assert ("recording" in caps)==(mode=="record")
        assert ("scoped" in caps)==(mode=="scoped")
        cli("stop")
    del env["ROOST_CODEX_TOUCHSTONE"]
    (directory / "old").touch()
    cli("start")
    slot = cli("resume", "saved-1")
    check(slot, "Can we open")
    assert "unknown" in ts("preview", key)
    assert fixture("E") in ts("preview", ticket(e))
    assert ticket(ts("keep")) and a in ts("preview",kept)
    ts("work",kept,"unsupported",ok=False)
    cli("send", slot, "continue")
    assert len(submitted()) == count
    check(slot,"cut short")
    cli("stop")
    # Stock RPC can also record without any inference capability. Kill only
    # this fixture's foreground host after delivery, while writes are queued.
    env.update(ROOST_CODEX_TOUCHSTONE="on", ROOST_CODEX_CONTEXT="minimal")
    with subprocess.Popen([binary,"serve"],cwd=directory,env=env) as process:
        try:
            deadline = time.monotonic()+4
            while not (directory/".roost/host.sock").exists():
                assert process.poll() is None and time.monotonic()<deadline
                time.sleep(.01)
            caps = cli("capabilities").split()
            assert "recording" in caps and "scoped" not in caps
            slot = cli("resume","saved-1")
            check(slot,"Can we open")
            ts("messages")
            gaps = git("log","--format=%B").count("Recording: interrupted")
            cli("send",slot,"saturate")
            check(slot,"recovered 5")
            assert any(p.read_text()=="saturate" for p in repo.glob("*/*/*/*.md"))
        finally:
            process.kill()
    (directory/"replay").touch()
    cli("start")
    slot = cli("resume","saved-1")
    check(slot,"recovered 3")
    assert ts("messages").startswith(str(repo))
    check(slot,"History may have gaps")
    assert git("log","--format=%B").count("Recording: interrupted")==gaps+1
    assert (directory/"turns").read_text().splitlines().count("saturate")==1
    pin = ticket(ts("keep"))
    assert "recovered 3" in ts("open",pin)
    assert "response r" in (receipt := ts("preview",assignment)) and "70 in · 40 cached · 8 out" in receipt
    recovered=sorted(p.read_text() for p in repo.glob("*/*/*/*.md") if p.read_text().startswith("recovered"))
    assert recovered==[f"recovered {i}" for i in range(len(recovered))] and 4<=len(recovered)<=6, recovered
    assert "Can we open" in ts("open",kept)
    before = git("rev-parse","HEAD")
    multiple = ticket(ts("keep","1:0..3,2:0..9"))
    assert ts("open",multiple).endswith("Can\nrecovered")
    assert git("rev-parse","HEAD")==before
    assert len(submitted())==count
    cli("stop")
    # Same account and project through the device daemon under a new runtime profile.
    env.update(ROOST_DEVICE_DIR=str(directory/"registry"),ROOST_CODEX_CONTEXT="inherit")
    cli("start")
    assert "managed" in cli("capabilities").split()
    slot=cli("resume","saved-1")
    check(slot,"recovered 3")
    assert ts("messages").startswith(str(repo)) and "Can we open" in ts("open",kept)
    assert "History may have gaps" not in cli("show",slot)
    cli("stop")
    wait_for_daemon(directory/"registry")
    env.update(ROOST_IDENTITY="unrelated",ROOST_DEVICE_DIR="")
    cli("start")
    slot=cli("resume","saved-1")
    check(slot,"recovered 3")
    assert not ts("messages").startswith(str(repo))
    ts("open",kept,ok=False)
    # Simulate a previous installation, using only the isolated second identity.
    other = Path(ts("path"))
    cli("stop")
    old = directory / ".roost" / ("touchstone-" + other.parent.name)
    other.rename(old)
    cli("start")
    slot = cli("resume", "saved-1")
    check(slot, "recovered 3")
    assert ts("messages").startswith(str(old)) and not other.exists()
    print("Touchstone selection, review, scoped B after C, Git F, independent E and restart OK")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test()
    finally:
        try:
            cli("stop", "--force")
        finally:
            shutil.rmtree(directory)
