#!/usr/bin/env python3
"""Bounded offline comparison. Use the checkout's release Roost and a local stdio peer."""
import hashlib
import json
import os
from pathlib import Path
import platform
import statistics
import socket
import subprocess
import sys
import time

here = Path(__file__).resolve()
root = here.parents[3] / "roost"


def clock():
    # This executable and the stdio peer may use different Python versions.
    return time.clock_gettime_ns(time.CLOCK_MONOTONIC)


def peer():
    def emit(**fields):
        print(json.dumps(fields), flush=True)
    for line in sys.stdin:
        req = json.loads(line)
        if "id" not in req:
            continue
        seq = req["id"]
        if req["method"] == "initialize":
            emit(id=seq, result={"scopedText": True})
        elif req["method"] == "thread/start":
            emit(id=seq, result={"thread": {"id": "fixture", "cwd": os.getcwd()}})
        elif req["method"] == "turn/start":
            text = req["params"]["input"][0]["text"]
            if text.startswith("probe-"):
                Path("arrival").write_text(str(clock()))
            turn = "t-" + text
            emit(id=seq, result=dict(turn=dict(id=turn, status="inProgress")))
            for item in [dict(type="userMessage", id="q", content=[dict(type="text", text=text)]),
                         dict(type="agentMessage", id="a", text="answer " + text)]:
                emit(method="item/completed", params=dict(threadId="fixture", turnId=turn, item=item))
            emit(method="turn/completed", params=dict(threadId="fixture", turn=dict(id=turn,status="completed")))
        else:
            raise ValueError(req["method"])


if sys.argv[1:2] == ["--cold"]:
    # The native Roost recording route below predates the move to ts --stdio.
    os.execv(sys.executable, [sys.executable, "-IB", str(here.with_name("cold.py")), *sys.argv[2:]])


if sys.argv[1:] == ["app-server"]:
    peer()
    sys.exit()

sys.path.insert(0, str(root / "tests"))
from protocol import workspace, wait


def run(size, mode, indexed=False):
    with workspace(binary, ROOST_CODEX=str(here), ROOST_DEVICE_DIR="",
                   ROOST_CODEX_TOUCHSTONE=mode) as (work, cli):
        cli("ask","init")
        wait(cli,"ready")
        if mode == "on":
            repo = Path(cli("touchstone",1,"messages").splitlines()[0])
            cli("stop")
            def git(*args, data=None):
                return subprocess.check_output(["git",*args], input=data, cwd=repo,
                                               env=dict(PATH=os.defpath,HOME=str(work)))
            parent = git("rev-parse","main").decode().strip()
            seed = bytearray()
            for n in range(size):
                path = f"2020/01/{1+n//128:02}/00{n//60%60:02}{n%60:02}.md"
                msg = f"Seed\n\nEvent: message\nBody: {path}\nRole: user\nObservation: seed-{n}\n"
                seed.extend((f"commit refs/heads/main\nmark :{n+1}\ncommitter Fixture <x@test> {1700000000+n} +0000\n"
                             f"data {len(msg)}\n{msg}\nfrom {parent}\nM 100644 inline {path}\ndata 256\n{n:0255}\n\n"
                             f"reset refs/touchstone/messages/{path}\nfrom :{n+1}\n\n").encode())
                if indexed:
                    seed.extend(f"reset refs/touchstone/seen/seed-{n}/id\nfrom :{n+1}\n\n".encode())
                parent=f":{n+1}"
            git("fast-import","--quiet",data=seed)
            git("read-tree","--reset","-u","main")
            assert len(git("ls-files").splitlines()) == size+2
            # Reopen the same native ID through a new process.
            cli("ask","reopen")
            wait(cli,"ready")
            assert Path(cli("touchstone",1,"messages").splitlines()[0]) == repo
        first, settled = [], []
        for n in range(3):
            start = clock()
            cli("send",1,str(n))
            wait(cli,"ready")
            assert "answer "+str(n) in cli("show",1)
            first.append((clock()-start)//1000000)
            if mode == "on":
                cli("touchstone",1,"messages")
            settled.append((clock()-start)//1000000)
        pid = cli("start").split()[1]
        rss = subprocess.check_output(["ps","-o","rss=","-p",pid],text=True).strip()
        def cpu():
            return subprocess.check_output(["ps","-o","time=","-p",pid],text=True).strip()
        start_cpu = cpu()
        time.sleep(1)
        print("idle CPU",start_cpu,"to",cpu())
        if mode == "on":
            print("checkout KiB",subprocess.check_output(["du","-sk",repo],text=True).split()[0])
            # Populate the assignment browser only after the comparable turn measurements.
            count=min(1025,size)
            parent=git("rev-parse","main").decode().strip()
            jobs=bytearray()
            for n in range(count):
                branch = f"job-{n:024x}"
                path="2020/01/01/000000.md"
                msg=f"Record metadata\n\nEvent: metadata\n\n{branch}\tpinned\t{path}\t{parent}\t\t\nInput: {parent}:{path}\n"
                jobs.extend((f"commit refs/heads/{branch}\ncommitter Fixture <x@test> {1700000000+n} +0000\n"
                             f"data {len(msg)}\n{msg}\nfrom {parent}\n\n").encode())
            git("fast-import","--quiet",data=jobs)
            browse=[]
            for _ in range(3):
                start=clock()
                page=cli("touchstone",1,"list")
                browse.append((clock()-start)//1000000)
                assert page.count(" pinned ")==16 and f"{count-1:024x}" in page
            assert cli("touchstone",1,"open",f"{0:024x}").endswith("0"*255)
            print(count,"branches listing ms",browse)
        cli("stop")
        if mode == "on":
            assert len(git("ls-files").splitlines()) == size+10
            assert git("status","--porcelain")==b""
            assert all((repo / p).read_text() for p in git("ls-files").decode().splitlines()[-6:])
        print(size,mode,"visible ms",first,"settled ms",settled,"host KiB",rss,flush=True)


def submit(exe,mode,grow=False):
    # Include host dispatch, durable publication, stdio and peer decoding.
    # Keep process startup and polling out of this measurement.
    with workspace(exe,ROOST_CODEX=str(here),ROOST_DEVICE_DIR="",ROOST_CODEX_TOUCHSTONE=mode) as (work,cli):
        cli("ask","warm")
        wait(cli,"ready")
        if mode=="on" and not grow:
            cli("touchstone",1,"messages")
        def publish():
            start=clock()
            repo=Path(cli("touchstone",1,"messages").splitlines()[0])
            return repo,round((clock()-start)/1e6,3)
        times=[]
        exports=[]
        for n in range(32 if grow else 7):
            data=f"send\t1\tprobe-{n}".encode()
            with socket.socket(socket.AF_UNIX) as conn:
                conn.settimeout(4)
                previous=Path.cwd()
                try:
                    os.chdir(work)
                    conn.connect(".roost/host.sock")
                finally:
                    os.chdir(previous)
                start=clock()
                conn.sendall(len(data).to_bytes(4,"big")+data)
                size=int.from_bytes(conn.recv(4,socket.MSG_WAITALL),"big")
                assert size and not conn.recv(size,socket.MSG_WAITALL).startswith(b"!")
            wait(cli,"ready")
            assert f"answer probe-{n}" in cli("show",1)
            times.append(round((int((work/"arrival").read_text())-start)/1e6,3))
            if mode=="on" and not grow:
                # Same settled initial state for every send.
                repo,elapsed=publish()
                exports.append(elapsed)
                assert any(p.read_text()==f"answer probe-{n}" for p in repo.glob("*/*/*/*.md"))
        pid = cli("start").split()[1]
        rss = subprocess.check_output(["ps","-o","rss=","-p",pid],text=True).strip()
        print("post-turn host KiB",rss)
        assert min(times)>0
        print(exe,mode,"socket to peer ms",times,"median",statistics.median(times),flush=True)
        if exports:
            print("post-response history wait and list ms",exports,"median",statistics.median(exports),flush=True)
        if grow:
            repo,elapsed=publish()
            bodies={p.read_text() for p in repo.glob("*/*/*/*.md")}
            assert all(f"answer probe-{n}" in bodies for n in range(32))
            print("first/last 8 medians",statistics.median(times[:8]),statistics.median(times[-8:]),
                  "history wait and list ms",elapsed)


if __name__ == "__main__":
    binary = root/"target/release/roost"
    print(platform.platform(),hashlib.sha256(binary.read_bytes()).hexdigest(),flush=True)
    if sys.argv[1:2]==["--submit"]:
        submit(binary,"off")
        for reference in sys.argv[2:]:
            submit(Path(reference).resolve(),"on")
        submit(binary,"on")
        sys.exit()
    if sys.argv[1:]==["--small"]:
        for size in (16,128):
            run(size,"on")
        sys.exit()
    if sys.argv[1:]==["--growth"]:
        submit(binary,"on",grow=True)
        sys.exit()
    if sys.argv[1:]==["--indexed"]:
        run(2048,"on",indexed=True)
        sys.exit()
    for size, order in [(16,("off","on")),(2048,("on","off"))]:
        for mode in order:
            run(size,mode)
