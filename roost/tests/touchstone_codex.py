"""Retired. An optional offline run with a built codex-app-server and local Responses peer.

It exercised recording, scoped work and worktree agents on a directly driven
Codex conversation. Roost no longer contains them. Kept unchanged below as
the record cited by the decisions ledger, it refuses to run.
"""
import json
import subprocess
import time
import select
from pathlib import Path
import sys
import threading
from http.server import ThreadingHTTPServer

sys.path.insert(0, str(Path(__file__).resolve().parent))
from context_codex import Local
from protocol import workspace, wait


def ephemeral(work, app_server):
    """Exercise the stock RPC alternative under the same private fixture profile."""
    env = dict(PATH="/usr/bin:/bin", HOME=str(work.parent), CODEX_HOME=str(work.parent/".codex"),
               NO_PROXY="127.0.0.1", LANG="en_US.UTF-8")
    with subprocess.Popen([app_server], cwd=work, env=env, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,bufsize=0) as proc:
        def call(method,params,number):
            frame = dict(method=method,params=params)
            if number is not None:
                frame["id"]=number
            proc.stdin.write((json.dumps(frame)+"\n").encode())
            if number is None:
                return
            deadline=time.monotonic()+12
            while time.monotonic()<deadline and select.select([proc.stdout],[],[],12)[0]:
                reply=json.loads(proc.stdout.readline())
                assert "error" not in reply,reply
                if number==3:
                    if reply.get("method")=="turn/completed":
                        assert reply["params"]["turn"]["status"]=="completed"
                        return
                elif reply.get("id")==number:
                    return reply["result"]
            raise TimeoutError(method)
        try:
            call("initialize",dict(clientInfo=dict(name="fixture",version="0.1"),
                                 capabilities=dict(experimentalApi=True)),1)
            call("initialized",{},None)
            thread=call("thread/start",dict(ephemeral=True,environments=[],dynamicTools=[],
                           sandbox="read-only",approvalPolicy="never"),2)["thread"]
            call("turn/start",dict(threadId=thread["id"],input=[dict(type="text",text="task-only-marker")]),3)
        finally:
            proc.kill()


def check(binary, app_server):
    with ThreadingHTTPServer(("127.0.0.1", 0), Local) as server, workspace(
            binary, ROOST_CODEX="./app-server-fixture", ROOST_DEVICE_DIR="",
            LOCAL_APP_SERVER=str(app_server)) as (work, cli):
        wrapper = work / "app-server-fixture"
        wrapper.write_text('#!/bin/sh\n[ "$1" = app-server ] || exit 1\nexec "$LOCAL_APP_SERVER"\n')
        wrapper.chmod(0o700)
        (work.parent / ".codex/config.toml").write_text(f"""
model="gpt-5.5"
model_provider="fixture"
approval_policy="on-request"
sandbox_mode="read-only"
check_for_update_on_startup=false
[model_providers.fixture]
name="Touchstone local fixture"
base_url="http://127.0.0.1:{server.server_port}/v1"
wire_api="responses"
requires_openai_auth=false
supports_websockets=false
request_max_retries=0
stream_max_retries=0
""")
        server.calls = []
        thread = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": .05}, daemon=True)
        thread.start()
        try:
            cli("ask", "parent-only-marker")
            wait(cli, "ready")
            assert "scoped" in cli("capabilities").split()
            before = cli("show", 1)
            assert "OK" in before, before[:300]
            pin = cli("touchstone",1,"keep").split()[1]
            result = cli("touchstone",1,"work",pin,"task-only-marker")
            assert result.startswith("Review ") and "\nOK\n" in result, result[:300]
            assert cli("show", 1) == before
            cli("send", 1, "parent-continues")
            wait(cli, "ready")
            cli("touchstone",1,"messages")
            repo, = (work.parent / ".touchstone/sessions").glob("*/prime")
            bodies = sorted(p.read_text() for p in repo.glob("*/*/*/*.md"))
            assert bodies == ["OK","OK","parent-continues","parent-only-marker"], bodies
            parent, child, later = server.calls
            assert not child.get("tools"), child.get("tools")
            assert "parent-only-marker" not in json.dumps(child)
            assert "task-only-marker" in json.dumps(child)
            assert "task-only-marker" not in json.dumps([parent, later])
            assert "parent-continues" in json.dumps(later)
            tid = wait(cli, "ready")["thread"]
            cli("stop")
            cli("start")
            cli("resume", tid)
            wait(cli, "ready")
            listing = cli("touchstone",1,"messages")
            after = sorted(p.read_text() for p in repo.glob("*/*/*/*.md"))
            assert after == bodies and listing.startswith(str(repo)) and "error" not in cli("show",1), (after, listing, cli("show",1)[:600])
            assert len(server.calls) == 3
            def git(path,*args):
                return subprocess.check_output(["git","-C",path,*args],text=True).strip()
            original=git(repo,"rev-parse","HEAD")
            server.shell_probe=True
            launch=cli("touchstone",1,"agent",pin,"--from","HEAD","interactive-marker")
            job=launch.split()[1]
            directory=Path(launch.splitlines()[1])
            assert directory.name=="job-"+job
            def ready_worker():
                deadline=time.monotonic()+12
                while time.monotonic()<deadline:
                    worker=json.loads(cli("list","--json"))["slots"][1]
                    if worker["state"]=="ready" and worker["thread"]:
                        return worker
                    time.sleep(.05)
                raise AssertionError((worker,cli("show",2)[:500]))
            worker=ready_worker()
            assert worker["cwd"]==str(directory),worker
            assert cli("touchstone",2,"messages").startswith(str(directory))
            assert "interactive-marker" in json.dumps(server.calls[-1])
            assert "parent-continues" not in json.dumps(server.calls[-1])
            outputs=[str(i.get("output")) for i in server.calls[-1]["input"] if i.get("call_id")=="call_probe" and i.get("type")=="function_call_output"]
            assert len(outputs)==1 and str(directory) in outputs[0] and "\n"+directory.name in outputs[0],outputs
            assert server.calls[-1]["tools"]
            assert git(directory,"merge-base","HEAD","main")==original
            assert git(repo,"rev-parse","HEAD")==original
            assert git(directory,"status","--porcelain")==""
            assert "OK" in cli("show",2)
            assert "interactive" in cli("touchstone",1,"list",job)
            messages=git(directory,"log","--format=%s",original+"..HEAD")
            assert "assistant · OK" in messages,messages
            # A linked checkout has a .git file. The lock lives in its private Git directory.
            lock=Path(git(directory,"rev-parse","--absolute-git-dir"))/"index.lock"
            lock.touch(exist_ok=False)
            try:
                cli("send",2,"worker follow-up")
                ready_worker()
                time.sleep(.35)  # Hold beyond the ordinary commit, inside the two-second lock grace.
                assert any(p.read_text()=="worker follow-up" for p in directory.glob("*/*/*/*.md"))
            finally:
                lock.unlink()
            page=cli("touchstone",2,"messages")
            assert "worker follow-up" in page,page[:320]
            assert git(repo,"rev-parse","HEAD")==original
            ref=next(line.split()[0] for line in page.splitlines() if "worker follow-up" in line)
            assert "worker follow-up" in cli("touchstone",1,"open",ref)
            cli("stop")
            cli("start")
            cli("resume",tid)
            wait(cli,"ready")
            cli("resume",worker["thread"])
            ready_worker()
            assert cli("touchstone",2,"messages").startswith(str(directory))
            assert "History may have gaps" not in cli("show",2)
            print("Interactive Codex worker, linked history, selected context, independent origin and restart OK")
            ephemeral(work,app_server)
            assert len(server.calls)==7
            tools = server.calls[-1].get("tools",[])
            print("Ordinary ephemeral thread advertised",len(tools),"tools")
            print("Real Roost → Codex app server → local Responses · three requests, child isolated, zero tools")
        finally:
            server.shutdown()
            thread.join(timeout=1)


if __name__ == "__main__":
    raise SystemExit("Retired with the direct Codex recorder. See docs/decisions.md D96 "
                     "and tests/touchstone.py for the refusal that replaced it.")
    assert __debug__
    check(*(Path(arg).resolve(strict=True) for arg in sys.argv[1:]))
