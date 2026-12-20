#!/usr/bin/env python3
"""Cold ts --stdio. Time the first actual answer, then drain and verify the history.

Run record.py --cold [--plain] [binary ...]. The default PATH shim counts
Git invocations including background work. Use --plain for wall time without
the cost of instrumenting each Git process. Each trial uses a fresh project.
"""
import json
from pathlib import Path
import sys
import time


def clock():
    return time.clock_gettime_ns(time.CLOCK_MONOTONIC)


def peer():
    def emit(**packet):
        print(json.dumps(packet), flush=True)

    def request(method):
        packet = json.loads(input())
        assert packet["method"] == method, packet
        return packet

    emit(id=request("initialize")["id"], result={})
    request("initialized")
    emit(id=request("config/read")["id"], result={"config": {}})
    emit(id=request("thread/start")["id"], result={"thread": {"id": "fixture"}})
    turn = request("turn/start")
    received = clock()
    with Path("trace").open("a") as trace:
        print(received, file=trace, flush=True)
        parts = turn["params"]["input"]
        Path("input").write_text(json.dumps(parts))
        emit(id=turn["id"], result={"turn": {"id": "one"}})
        item = dict(type="agentMessage", id="a", text="answer " + parts[-1]["text"])
        # Deliberately no deltas. A preview cannot hide a blocked final answer.
        print(clock(), file=trace, flush=True)
        emit(method="item/completed", params=dict(threadId="fixture", turnId="one", item=item))
        emit(method="turn/completed", params=dict(threadId="fixture", turn=dict(id="one", status="completed")))


if sys.argv[1:2] == ["debug"]:
    print('{"models":[{"slug":"fixture"}]}')
    sys.exit()
if sys.argv[1:2] == ["app-server"]:
    peer()
    sys.exit()


import hashlib
import os
import platform
import resource
import signal
import subprocess
import tempfile


here = Path(__file__).resolve()
target = here.parents[2] / "target"


def cpu():
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    return usage.ru_utime + usage.ru_stime


def turn(binary, work, text, thread=""):
    env = dict(PATH=f"{work}:/usr/bin:/bin", HOME=str(work), TOUCHSTONE_HOME=str(work/"home"),
               TOUCHSTONE_PROVIDER="codex", TOUCHSTONE_CODEX=str(work/"peer"), TRACE=str(work/"trace"))
    packet = json.dumps(dict(op="send", run=text, text=text, thread=thread))
    (work/"trace").write_text("")
    used = cpu()
    with (work/"trace").open("a") as trace, subprocess.Popen(
            [binary, "--stdio"], cwd=work, env=env, text=True,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE) as ts:
        signal.signal(signal.SIGALRM, lambda *_: ts.kill())
        signal.alarm(600)
        assert json.loads(ts.stdout.readline())["provider"] == "touchstone"
        start = clock()
        print(packet, file=ts.stdin, flush=True)
        ts.stdin.close()
        visible = session = None
        for line in ts.stdout:
            row = json.loads(line)
            assert row["event"] != "error", row
            if row["event"] == "session":
                session = row["thread"]
            if row.get("id") == "answer":
                assert row["text"] == "answer " + text and visible is None
                visible = clock()
                print("visible", file=trace, flush=True)
            if row["event"] == "done":
                break
        else:
            raise AssertionError("no completion")
        _, status, usage = os.wait4(ts.pid, 0)
        ts.returncode = os.waitstatus_to_exitcode(status)
        assert ts.returncode == 0
        settled = clock()
        signal.alarm(0)
    assert session and (not thread or session == thread)
    marks = (work/"trace").read_text().splitlines()
    before, after, shown = [i for i, mark in enumerate(marks) if mark != "git"]
    received, answered = int(marks[before]), int(marks[after])
    assert marks[shown] == "visible" and start < received < answered < visible < settled
    result = dict(
        send_ms=round((received-start)/1e6, 3), answer_ms=round((visible-answered)/1e6, 3),
        peak_kib=round(usage.ru_maxrss/(1024 if sys.platform == "darwin" else 1)),
        settled_ms=round((settled-start)/1e6, 3), cpu_ms=round((cpu()-used)*1000, 3))
    if (work/"git").exists():
        assert "git" in marks, "history was committed without passing through the Git shim"
        result.update(send_git=before, answer_git=shown-after-1, total_git=marks.count("git"))
    return session, result


def run(binary, size, work, plain):
    peer = work/"peer"
    peer.write_bytes(here.read_bytes())
    peer.chmod(0o700)
    if not plain:
        wrapper = work/"git"
        wrapper.write_text('#!/bin/sh\necho git >> "$TRACE"\nexec /usr/bin/git "$@"\n')
        wrapper.chmod(0o700)
    thread, _ = turn(binary, work, "initial")
    repo = work/"home"/"sessions"/thread/"prime"

    def git(*args, data=None):
        return subprocess.check_output(["git", *args], cwd=repo, input=data, text=True,
                                       env=dict(PATH="/usr/bin:/bin", HOME=str(work)))

    parent = git("rev-parse", "main").strip()
    rows = [("user", "initial"), ("assistant", "answer initial")]
    seed = []
    for n in range(size-2):
        path = f"2020/01/{1+n//128:02}/00{n//60%60:02}{n%60:02}.md"
        role = "assistant" if n % 2 else "user"
        body = f"{n:0255}\n"
        rows.append((role, body))
        msg = f"Seed\n\nEvent: message\nBody: {path}\nRole: {role}\nObservation: seed-{n}\n"
        seed.append(f"commit refs/heads/main\nmark :{n+1}\ncommitter Fixture <x@test> {1700000000+n} +0000\n"
                    f"data {len(msg)}\n{msg}\nfrom {parent}\nM 100644 inline {path}\ndata 256\n{body}\n"
                    f"reset refs/touchstone/messages/{path}\nfrom :{n+1}\n\n"
                    f"reset refs/touchstone/seen/seed-{n}/id\nfrom :{n+1}\n\n")
        parent = f":{n+1}"
    git("fast-import", "--quiet", data="".join(seed))
    git("read-tree", "--reset", "-u", "main")
    git("gc", "--quiet", "--no-detach")
    ids = git("rev-list", "--reverse", "main").splitlines()[1:]
    assert len(ids) == size
    _, result = turn(binary, work, "probe", thread)
    context, prompt = json.loads((work/"input").read_text())
    assert context["type"] == "text" and prompt == dict(type="text", text="probe")
    lines = context["text"].splitlines()
    assert lines[0] == "Context" and lines[-3:] == ["", "", "Current request"]
    assert [json.loads(line) for line in lines[1:-3]] == [
        dict(ref=revision, role=role, text=body) for revision, (role, body) in zip(ids, rows)]
    assert git("rev-list", "--count", f"{ids[-1]}..main") == "2\n"
    for rev, role, body in [("main^", "user", "probe"), ("main", "assistant", "answer probe")]:
        event = git("log", "-1", "--format=%B", rev).splitlines()
        assert "Event: message" in event and "Role: " + role in event
        path, = [line[6:] for line in event if line.startswith("Body: ")]
        assert git("show", f"{rev}:{path}") == (repo/path).read_text() == body
    assert git("status", "--porcelain") == ""
    # Time verification separately with the same input and warm caches.
    log = git("log", "--first-parent", "--raw", "-t", "--no-renames", "--no-abbrev", "-z",
              "--format=%H%x00%T", "--grep=^Event: message$", ids[-1]).split("\0")
    # Each dated path has year, month and day trees and one body.
    assert len(log) == 10 * size + 1
    verify = "".join(log[i] + "\n" + log[i+1] + "\n" +
                     "".join(row.split()[3] + "\n" for row in log[i+2:i+10:2])
                     for i in range(0, 10 * size, 10))
    assert len(verify.splitlines()) == 6*size
    checks = []
    for _ in range(3):
        start = clock()
        git("rev-list", "--objects", "--verify-objects", "--quiet", "--max-count=0", "--stdin", data=verify)
        checks.append(round((clock()-start)/1e6, 3))
    result["verify_ms"] = checks
    print(binary.name, size, result, flush=True)


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plain", action="store_true", help="time without the Git shim")
    parser.add_argument("binaries", nargs="*", type=Path, default=[target/"release"/"ts"])
    args = parser.parse_args()
    binaries = [binary.resolve() for binary in args.binaries]
    print(platform.platform(), subprocess.check_output(["git", "--version"], text=True).strip())
    for binary in binaries:
        print(binary, hashlib.sha256(binary.read_bytes()).hexdigest(), flush=True)
    for size in (16, 2048):
        for binary in binaries:
            with tempfile.TemporaryDirectory(dir=target) as work:
                run(binary, size, Path(work), args.plain)
        binaries.reverse()
