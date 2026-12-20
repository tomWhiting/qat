#!/usr/bin/env python3
"""The client releases each provider step only after seeing it through ts --stdio."""
import fcntl
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile


def emit(**row):
    print(json.dumps(row), flush=True)


def wait(name):
    with open(name) as gate:
        signal.alarm(6)
        fcntl.flock(gate, fcntl.LOCK_SH)
        signal.alarm(0)


args = dict(description="Read the sample", command="python3 peer shell")
# Both the update and the correcting item can cross a scalar or JSON escape.
intro = "Checking…" + '🦖"\\\n' * 9000
answer = 'Sample: "42"\n'


# The tool result is a JSON receipt for the model and a file for the reader.
prompt = 'Question "π"\\\n' * 23999 + r"\uD800" + "x" * 9
reply = 'Answer "λ"\\\n' * 3600


def recorded(call):
    history = Path(os.environ["TOUCHSTONE_HISTORY"])
    if history.name.startswith("job-"):
        return reply
    first = call("list", "follow", ref="messages")["items"][0]["ref"]
    row = call("question", "follow", ref=first)["items"][0]
    assert row["text"] == prompt
    job = call("start", "agent", prompt="write sample")["ref"]
    signal.alarm(15)
    for i in range(100):
        result = call(f"poll-{i}", "follow", ref=job)["items"][0]
        if result["status"] != "unknown":
            break
    signal.alarm(0)
    assert result["text"] == reply
    item = call("reply", "follow", ref=result["result"])["items"][0]
    assert item["text"] == reply
    both = call("both", "follow", ref=[first, job])["items"]
    assert [row["text"] for row in both] == [prompt, reply]
    wait("display")
    (history / row["path"]).write_text(prompt.replace("Q", "X"))
    assert call("edited", "follow", ref=first)["items"][0]["text"] == prompt
    return answer


def codex():
    def request(method, **result):
        packet = json.loads(input())
        assert packet["method"] == method, packet
        if "id" in packet:
            emit(id=packet["id"], result=result)
        return packet.get("params")

    request("initialize")
    request("initialized")
    request("config/read", config={})
    request("thread/start", thread=dict(id="th"))
    request("turn/start", turn=dict(id="one"))
    here = dict(threadId="th", turnId="one")

    def text(key, phase, body, gate):
        item = dict(type="agentMessage", id=key, phase=phase, text="")
        emit(method="item/started", params=dict(**here, item=item))
        emit(method="item/agentMessage/delta", params=dict(**here, itemId=key, delta=body[:5]))
        wait(gate)
        emit(method="item/agentMessage/delta", params=dict(**here, itemId=key, delta=body[5:]))
        emit(method="item/completed", params=dict(**here, item=dict(item, text=body)))

    def call(key, name, **kw):
        arguments = {"description": key, **kw}
        emit(id=42, method="item/tool/call", params=dict(**here, tool=name, callId=key, arguments=arguments))
        result = json.loads(input())["result"]
        assert result["success"], result
        return json.loads(result["contentItems"][0]["text"])

    if Path("display").exists():
        item = dict(type="agentMessage", id="a", phase="final_answer", text=recorded(call))
        emit(method="item/completed", params=dict(**here, item=item))
    else:
        text("c", "commentary", intro, "comment")
        assert call("call7", "shell", **args)["items"][0]["text"] == "42\n"
        wait("result")
        text("a", "final_answer", answer, "answer")
    emit(method="turn/completed", params=dict(threadId="th", turn=dict(id="one", status="completed")))


def claude():
    def stream(kind, **event):
        emit(type="stream_event", event=dict(type=kind, **event))

    def assistant(key, block):
        emit(type="assistant", message=dict(id=key, content=[block]))

    def text(key, body, gate):
        stream("message_start", message=dict(id=key))
        stream("content_block_start", index=0, content_block=dict(type="text", text=""))
        stream("content_block_delta", index=0, delta=dict(type="text_delta", text=body[:5]))
        wait(gate)
        assert "--include-partial-messages" in sys.argv
        stream("content_block_delta", index=0, delta=dict(type="text_delta", text=body[5:]))
        stream("content_block_stop", index=0)
        assistant(key, dict(type="text", text=body))

    json.loads(input())
    config = json.loads(sys.argv[sys.argv.index("--mcp-config")+1])["mcpServers"]["touchstone"]
    emit(type="system", subtype="init", tools=sys.argv[sys.argv.index("--allowedTools")+1].split(","))
    def call(key, name, **kw):
        arguments = {"description": key, **kw}
        assistant("m1", dict(type="tool_use", id=key, name="mcp__touchstone__"+name, input=arguments))
        packet = dict(jsonrpc="2.0", method="tools/call", id=89, params=dict(name=name, arguments=arguments))
        data = subprocess.check_output([config["command"], *config["args"]], input=json.dumps(packet)+"\n",
                                       text=True, env={**os.environ, **config["env"]}, timeout=10)
        result = json.loads(data)["result"]
        assert not result["isError"], result
        emit(type="user", message=dict(content=[dict(type="tool_result", tool_use_id=key,
                                                    content=result["content"], is_error=False)]))
        receipt = result["content"][0]["text"]
        if key == "question":
            # A lone surrogate is not a literal backslash and five letters.
            invalid = receipt.replace(r"\\uD800", r"\uD800")
            assert invalid != receipt
            emit(type="user", message=dict(content=[dict(type="tool_result", tool_use_id="malformed",
                                                        content=invalid, is_error=False)]))
        return json.loads(receipt)

    if Path("display").exists():
        emit(type="result", subtype="success", result=recorded(call), is_error=False)
        return
    stream("content_block_delta", index=0, delta=dict(type="thinking_delta", thinking="hidden"))
    emit(type="assistant", parent_tool_use_id="child", message=dict(content=[dict(type="text", text="nested")]))
    text("m1", intro, "comment")
    tool = dict(type="tool_use", id="call7", name="mcp__touchstone__shell", input={})
    stream("content_block_start", index=1, content_block=tool)
    assert call("call7", "shell", **args)["items"][0]["text"] == "42\n"
    wait("result")
    text("m2", answer, "answer")
    emit(type="result", subtype="success", result=answer, is_error=False)


def check_files(binary, root, env):
    with (root/"display").open("w") as gate, subprocess.Popen(
        [binary, "--stdio"], cwd=root, env=env, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as ts:
        fcntl.flock(gate, fcntl.LOCK_EX)
        print(json.dumps(dict(op="send", run="r1", text=prompt)), file=ts.stdin, flush=True)
        ts.stdin.close()
        seen = set()
        assert json.loads(ts.stdout.readline())["provider"] == "touchstone"
        try:
            for line in ts.stdout:
                event = json.loads(line)
                assert event["event"] != "error", str(event)[:200]
                if event["event"] == "done":
                    break
                if event["event"] != "tool" or event["status"] == "running":
                    continue
                key = event["id"]
                if key in ("question", "reply") or (key.startswith("poll-") and "notes" in event):
                    data = (prompt if key == "question" else reply).encode()
                    assert "file" in event and "output" not in event, (key, list(event), len(line))
                    assert event["start"] == 0 and event["end"] == len(data)
                    assert Path(event["file"]).read_bytes() == data
                    seen.add("poll" if key.startswith("poll-") else key)
                    if key == "reply":
                        gate.close()
                elif key in ("both", "edited", "malformed"):
                    assert "file" not in event
                    seen.add(key)
            else:
                raise AssertionError("no completion")
        finally:
            gate.close()
        assert ts.wait(timeout=10) == 0
        expected = {"question", "poll", "reply", "both", "edited"}
        if env["TOUCHSTONE_PROVIDER"] == "claude":
            expected.add("malformed")
        assert seen == expected, seen


def client(binary, provider, root, files=False):
    peer = root / "peer"
    peer.write_bytes(Path(__file__).read_bytes())
    peer.chmod(0o700)
    env = dict(PATH="/usr/bin:/bin", HOME=str(root), TOUCHSTONE_HOME=str(root/"home"),
               TOUCHSTONE_PROVIDER=provider, TOUCHSTONE_CODEX=str(peer), TOUCHSTONE_CLAUDE=str(peer))
    if files:
        return check_files(binary, root, env)
    gates = {}
    for name in ("comment", "shell", "result", "answer"):
        gates[name] = (root/name).open("w")
        fcntl.flock(gates[name], fcntl.LOCK_EX)
    request = dict(op="send", run="r1", text="read sample")
    with subprocess.Popen([binary, "--stdio"], cwd=root, env=env, text=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as ts:
        print(json.dumps(request), file=ts.stdin, flush=True)
        ts.stdin.close()
        assert json.loads(ts.stdout.readline())["provider"] == "touchstone"
        session = json.loads(ts.stdout.readline())
        assert session["event"] == "session"
        items, stages = {}, list(gates)
        try:
            for line in ts.stdout:
                event = json.loads(line)
                assert len(line.encode()) < 65536, ("unsplit preview", len(line.encode()))
                assert "hidden" not in line and "nested" not in line, event
                assert event["run"] == "r1", event
                kind = event["event"]
                if kind == "settings":
                    continue
                if kind == "done":
                    assert not stages
                    break
                assert kind != "error", (provider, "waiting for", stages, event)
                key = event["id"]
                if kind == "tool":
                    assert key == "call7" and items["commentary-1"] == intro, event
                    if event["status"] == "running":
                        if event.get("label") != args["description"]:
                            continue
                        assert event["name"].lower() == "shell"
                        assert event["parts"] == [["command", args["command"]]]
                        stage = "shell"
                    else:
                        assert event["status"] == "completed" and event["output"] == "42\n", event
                        assert event["notes"] == [["exit", "0"]], event
                        stage = "result"
                else:
                    assert event["kind"] == "agent" and kind in ("delta", "item"), event
                    items[key] = (items.get(key, "") if kind == "delta" else "") + event["text"]
                    if kind != "delta" or event["text"] not in (intro[:5], answer[:5]):
                        continue
                    stage = "comment" if event["text"] == intro[:5] else "answer"
                assert stages and stage == stages.pop(0), event
                gates[stage].close()
            else:
                raise AssertionError("no completion")
        finally:
            for gate in gates.values():
                gate.close()
        assert ts.wait(timeout=10) == 0
        expected = {"commentary-1": intro, "answer": answer}
        if provider == "claude":
            expected["commentary-2"] = ""  # unphased preview superseded by answer
        assert items == expected, items

    repo = root/"home"/"sessions"/session["thread"]/"prime"
    assert sorted(p.read_text() for p in repo.glob("*/*/*/*.md")) == sorted([request["text"], answer])
    replay = subprocess.check_output([binary, "--stdio"], cwd=root, env=env, text=True,
                                     input=json.dumps(dict(request, thread=session["thread"]))+"\n", timeout=10)
    rows = [json.loads(line) for line in replay.splitlines()][1:]
    assert [row["event"] for row in rows] == ["session", "item", "done"], rows
    assert rows[1]["id"] == "answer" and rows[1]["text"] == answer


if sys.argv[1] == "debug":
    emit(models=[dict(slug="fixture")])
elif sys.argv[1] == "app-server":
    codex()
elif sys.argv[1] == "--print":
    claude()
elif sys.argv[1] == "shell":
    wait("shell")
    print("42")
else:
    with tempfile.TemporaryDirectory(dir=Path("../target").resolve()) as directory:
        client(*sys.argv[1:3], Path(directory), sys.argv[3:] == ["files"])
