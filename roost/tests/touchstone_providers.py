#!/usr/bin/env python3
"""Exercise both native inference routes via the Roost terminal without network."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import time
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, cli, directory, env, wait_for_daemon
from touchstone_native import client, ready


def send(**message):
    print(json.dumps(message), flush=True)


def tool(name, **args):
    return {"name": name, "arguments": {"description": "Check " + name, **args}}


def continuation(i):
    return f"continue {i}" + ("x"*2_100_000 if i == 15 else "")


def codex():
    assert json.loads(input())["method"] == "initialize"
    send(id=1, result={})
    assert json.loads(input())["method"] == "initialized"
    request = json.loads(input())
    if request["method"] == "model/list":
        assert request["params"]["includeHidden"] is False
        send(id=request["id"], result={"data":[dict(model="hidden-test",hidden=True)]*130, "nextCursor":"more"})
        request = json.loads(input())
        assert request["method"]=="model/list" and request["params"]["cursor"]=="more"
        send(id=request["id"], result={"data":[dict(model="arbitrary-test-model",displayName="Fixture")]})
        return
    assert request["method"]=="config/read"
    send(id=request["id"],result=dict(config={}))
    start = json.loads(input())["params"]
    assert len(start["dynamicTools"]) == 4
    assert start["model"] == "arbitrary-test-model"
    Path("system").write_text(start["baseInstructions"])
    send(id=2, result={"thread": {"id": "offline"}})
    assert json.loads(input())["params"]["input"][-1]["text"] == "remember 42"
    send(id=3, result={"turn": {"id": "t"}})
    here = dict(turnId="t", threadId="offline")
    send(id=4, method="item/tool/call", params=dict(**here, callId="s", tool="shell",
         arguments=tool("shell", command="printf 42")["arguments"]))
    item = json.loads(input())["result"]["contentItems"][0]
    assert json.loads(item["text"])["items"][0]["text"] == "42"
    send(method="item/completed", params=dict(**here, item={"type": "agentMessage", "text": "answer 42"}))
    send(method="turn/completed", params={"threadId": "offline", "turn": {"id": "t", "status": "completed"}})

    for i in range(16):
        follow = json.loads(input())
        assert follow["method"]=="turn/start" and len(follow["params"]["input"]) == 1
        assert follow["params"]["input"][0]["text"]==continuation(i)
        send(id=follow["id"], result={"turn": {"id": str(i)}})
        send(method="item/completed", params=dict(turnId=str(i),threadId="offline",
             item={"type":"agentMessage","text":f"item {i} " + "x"*4200}))
        send(method="turn/completed", params={"threadId":"offline","turn":{"id":str(i),"status":"completed"}})


def claude():
    def option(name):
        return sys.argv[sys.argv.index(name)+1]
    packet=json.loads(input())
    if packet["type"]=="control_request":
        assert packet["request"]["subtype"]=="initialize"
        models=[dict(value="default",resolvedModel="independent-test-model"),
                dict(value="alias",resolvedModel="independent-test-model",displayName="Other fixture"),
                dict(value="disabled-test",enabled=False)]
        send(type="control_response",response=dict(subtype="success",request_id=packet["request_id"],response=dict(models=models)))
        return
    assert option("--system-prompt") == Path("system").read_text()
    assert option("--model")=="independent-test-model"
    config = json.loads(option("--mcp-config"))["mcpServers"]["touchstone"]
    prompt = packet["message"]["content"]
    prompt = json.dumps(prompt)
    child = Path(os.environ["TOUCHSTONE_HISTORY"], ".git").is_file()
    nested = "independent view" in prompt
    if child:
        assert "check selection" in prompt
        assert ("Compare the supplied work" in prompt) == (not nested)
        assert ("answer 42" in prompt) == ("empty selection" not in prompt)
        assert "remember 42" not in prompt
    else:
        assert all(phrase in prompt for phrase in ("remember 42", "answer 42", "read earlier result"))
        assert all(f"item {i} " in prompt for i in range(16))
    assert "edited 99" not in prompt
    with subprocess.Popen([config["command"], *config["args"]], text=True, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, env={**os.environ, **config["env"]}) as server:
        def rpc(method, **params):
            print(json.dumps({"id": 1, "jsonrpc": "2.0", "method": method, "params": params}),
                  file=server.stdin, flush=True)
            return json.loads(server.stdout.readline())["result"]
        rpc("initialize", protocolVersion="2025-06-18")
        names = ["mcp__touchstone__"+t["name"] for t in rpc("tools/list")["tools"]]
        send(type="system", subtype="init", tools=names, model="resolved-fixture")
        if "continue after restart" in prompt:
            assert not child and "found 42" in prompt
            send(type="result", subtype="success", is_error=False, result="Claude resumed")
            return
        def call(name, **params):
            answer = rpc("tools/call", **tool(name, **params))
            assert not answer["isError"], answer
            return json.loads(answer["content"][0]["text"])
        def messages():
            rows=call("follow",ref="messages")["items"]
            while rows and "next" in rows[-1]:
                rows.extend(call("follow",ref=rows[-1]["next"])["items"])
            return rows
        def finish(job):
            deadline = time.monotonic()+30
            while True:
                status = call("follow", ref=job["ref"])["items"][0]
                if status["status"] != "unknown":
                    assert status["status"] == "done" and status["text"] == "found 42", status
                    break
                assert time.monotonic()<deadline
                time.sleep(.1)
            # A completed receipt must not leave a dead worker attached to the MCP server.
            while True:
                parents = subprocess.check_output(["ps", "-A", "-o", "ppid="], text=True)
                if str(server.pid) not in parents.split():
                    break
                assert time.monotonic() < deadline, "unreaped background worker"
                time.sleep(.05)
        if child:
            if not nested:
                finish(call("agent", prompt="independent view"))
            if nested and "empty selection" in prompt:
                # No material was pushed, but the original file can still be found.
                assert "remember 42" in str(messages())
            result = call("shell", command='cd "$TOUCHSTONE_HISTORY" && '
                          'for f in */*/*/*.md; do if grep -qx "answer 42" "$f"; then '
                          'printf "new reading" > "$f"; fi; done; printf child-shell')
            assert result["items"][0]["text"] == "child-shell"
        else:
            finish(call("shell", command="printf 'found 42'", background=True))
            assert "Check shell" in str(call("follow", ref="actions"))
            rows = messages()
            selected = next(row["ref"] for row in rows if "answer 42" in row["title"])
            empty = call("follow", ref="bindings")
            assert empty["items"] == []
            pin = call("bind", refs=[selected])
            for anchor, task in ((pin, "check selection"), (empty, "check selection with empty selection")):
                job = call("agent", anchor=anchor["ref"], profile="reviewer", prompt=task)
                finish(job)
    send(type="result", subtype="success", is_error=False, result="found 42")


def test():
    registry = directory / "device"
    peer = str(Path(__file__).resolve())
    for key in list(env):
        if key.startswith("TOUCHSTONE_"):
            del env[key]
    # Exercise the default executable for model discovery, export and turns.
    (directory / "cdx").symlink_to(peer)
    for alias in ("codex", "codex-channels"):
        (directory / alias).symlink_to("/usr/bin/false")
    env.update(HOME=str(directory), ROOST_DEVICE_DIR=str(registry),
               PATH=str(directory)+os.pathsep+env["PATH"],
               TOUCHSTONE_CLAUDE=peer, PYTHONDONTWRITEBYTECODE="1")
    term = Terminal()
    term.expect(b"New Longhand session")
    # Do not match the search query itself while waiting for the host header.
    term.send(b"longh\r")
    term.expect(b"longhand",plain=True)
    listing=client("catalog",1)
    assert [row.split("\t")[1] for row in listing.splitlines() if row.startswith("model\t")]==["arbitrary-test-model","independent-test-model"], listing
    client("model",1,"arbitrary-test-model")
    term.send(b"remember 42\r")
    term.expect(b"answer 42")
    term.detach()
    thread = ready()
    # A bare provider name rejoins the terminal. The numbered form
    # still addresses a reference on the original slot.
    term = Terminal("longhand")
    term.expect(b"answer 42")
    term.detach()
    assert len(json.loads(client("list","--json"))["slots"]) == 1
    assert "answer 42" in client("show", 1)
    assert json.loads(client("list","--json"))["slots"][0]["model"]=="arbitrary-test-model"
    repo = Path(client("touchstone", 1, "path"))
    assert cli("touchstone","1","path") == str(repo)
    assert cli("--provider", "longhand", "longhand", "1", "path") == str(repo)
    next(p for p in repo.glob("*/*/*/*.md") if p.read_text() == "remember 42").write_text("edited 99")
    for i in range(16):
        cli("--provider","touchstone","send","1","-",stdin=continuation(i).encode())
        assert ready()==thread and f"item {i} " in client("show",1)
    client("model", 1, "independent-test-model")
    client("send", 1, "read earlier result")
    assert ready(timeout=45) == thread
    assert "found 42" in client("show", 1), client("show", 1)
    assert json.loads(client("list","--json"))["slots"][0]["model"]=="independent-test-model"
    assert len(list(repo.parent.glob("job-*"))) == 4
    log = subprocess.check_output(["git", "-C", repo, "log", "--all", "--format=%B"], text=True)
    assert 'Codex-Call: "s"' in log and 'MCP-Request: 1' in log
    answer = next(p for p in repo.glob("*/*/*/*.md") if p.read_text()=="answer 42")
    for branch in repo.parent.glob("job-*"):
        at_tip = subprocess.check_output(["git", "-C", branch, "show",
                       "HEAD:"+str(answer.relative_to(repo))],text=True)
        assert at_tip == "new reading", at_tip
    original = subprocess.check_output(["git", "-C", repo, "log", "--reverse", "--format=%H",
                                       "--grep=^Event: message$"], text=True).splitlines()
    assert "Context-Refs: " + " ".join(original[:34]) in log
    assert log.count("Context: selected") == 2 and 'Requested-Model: "arbitrary-test-model"' in log
    assert not any("Compare the supplied work" in p.read_text() for p in repo.glob("*/*/*/*.md"))
    client("stop")
    wait_for_daemon(registry)
    env.update(ROOST_DEVICE_DIR="")
    client("resume", thread)
    assert ready(timeout=30) == thread
    assert json.loads(client("list","--json"))["slots"][0]["model"]=="independent-test-model"
    restored = client("export", 1)
    assert "remember 42" in restored and "edited 99" not in restored
    pages = [json.loads(line)["text"] for line in restored.splitlines()]
    assert continuation(15) in "".join(reversed(pages))
    view = Terminal("--provider", "touchstone", "attach", "1")
    view.expect(b"longhand",plain=True)
    view.detach()
    assert str(repo) == client("touchstone", 1, "path")
    client("send", 1, "continue after restart")
    assert ready(timeout=30) == thread
    assert "Claude resumed" in client("show", 1)
    assert json.loads(client("list","--json"))["slots"][0]["model"] == "independent-test-model"
    last = subprocess.check_output(["git", "-C", repo, "log", "-1", "--format=%B"], text=True)
    assert 'Resolved-Model: "resolved-fixture"' in last
    print("Roost auto-launch, Codex Shell, Claude MCP, original context and terminal OK")


if __name__ == "__main__":
    if len(sys.argv)>1:
        if sys.argv[1:]==["debug","models"]:
            send(models=[dict(slug="arbitrary-test-model")])
        else:
            codex() if sys.argv[1]=="app-server" else claude()
    else:
        assert __debug__
        directory.mkdir(mode=0o700)
        try:
            test()
        finally:
            try:
                cli("stop", "--force", ok=(directory/".roost/host.sock").exists())
            finally:
                shutil.rmtree(directory)
