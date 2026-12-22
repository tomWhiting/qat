#!/usr/bin/env python3
"""The Claude CLI and the Responses HTTP peer are offline. Run ts and MCP for real."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def peer(claude):
    def option(flag):
        return sys.argv[sys.argv.index(flag) + 1]

    if claude:
        content = json.loads(input())["message"]["content"]
        parts = content if isinstance(content, list) else [dict(text=content)]
        model = option("--model") if "--model" in sys.argv else None
        tools = option("--allowedTools").split(",") if "--allowedTools" in sys.argv else []
        if not tools:
            assert "--mcp-config" not in sys.argv and option("--disallowedTools") == "*"
        system = option("--system-prompt")
    else:
        post = json.load(sys.stdin)
        model, system, tools = post["model"], post["instructions"], post.get("tools", [])
        last = post["input"][-1]
        parts = last.get("content", [])

    texts = [p["text"] for p in parts]
    prompt = texts[-1] if texts else "receipt"
    record = dict(provider="claude" if claude else "responses", model=model, tools=tools,
                  system=system, texts=texts)
    Path(prompt if prompt in ("delegate", "resume", "receipt") else "child").write_text(json.dumps(record))
    answer = "private answer"
    if prompt == "delegate":
        args = json.loads(Path("assignment").read_text())
        if claude:
            mcp = json.loads(option("--mcp-config"))["mcpServers"]["touchstone"]
            call = dict(jsonrpc="2.0", method="tools/call", id=1, params=dict(name="agent", arguments=args))
            data = subprocess.check_output([mcp["command"], *mcp["args"]], env={**os.environ, **mcp["env"]},
                                           input=json.dumps(call)+"\n", text=True, timeout=10)
            answer = json.loads(data)["result"]["content"][0]["text"]
        else:
            item = dict(type="function_call", id="fc_1", call_id="call_1", name="agent",
                        arguments=json.dumps(args), status="completed")
    elif prompt == "receipt":
        answer = last["output"]
    elif prompt == "resume":
        answer = "resumed"
    if claude:
        print(json.dumps(dict(type="system", subtype="init", tools=tools)))
        print(json.dumps(dict(type="result", subtype="success", is_error=False, result=answer)))
    else:
        if prompt != "delegate":
            item = dict(type="message", id="msg", role="assistant", status="completed",
                        content=[dict(type="output_text", text=answer, annotations=[])])
        response = dict(id="resp_1", model=model, status="completed", output=[item])
        print("data:", json.dumps(dict(type="response.completed", response=response)), end="\n\n")


def check(ts, parent, root):
    exe = root / "peer"
    exe.write_text(f"#!{sys.executable} -IB\n" + Path(__file__).read_text())
    exe.chmod(0o700)
    env = dict(HOME=str(root), PATH="/usr/bin:/bin", TOUCHSTONE_CLAUDE=str(exe),
               TOUCHSTONE_CODEX="/bin/false", TOUCHSTONE_PROVIDER=parent, TOUCHSTONE_MODEL="original")
    if parent != "codex":
        env.update(TOUCHSTONE_RESPONSES_FIXTURE=str(exe))
        session = root / ".touchstone/chatgpt/session.json"
        session.parent.mkdir(parents=True)
        session.write_text(json.dumps(dict(access="fixture-access", scope="chatgpt.tokens.use.direct", expires=4102444800)))
        session.chmod(0o600)

    def run(*args, data=None):
        return subprocess.check_output([ts, *args], cwd=root, env=env, text=True, timeout=15,
                                       **(dict(stdin=subprocess.DEVNULL) if data is None else dict(input=data)))

    history = Path(run("init").strip())
    env["TOUCHSTONE_HISTORY"] = str(history)
    selected = json.loads(run("shell", json.dumps(dict(description="pin", command="printf 'π  '"))))
    child = "responses" if parent == "claude" else "claude"
    args = dict(description="review", prompt="check", anchor=selected["ref"], profile="reader", provider=child)
    profiles = root / ".touchstone/profiles"
    profiles.mkdir(parents=True)

    def turn(text):
        request = dict(op="send", thread=history.parent.name, run=text, text=text)
        frames = list(map(json.loads, run("--stdio", data=json.dumps(request)+"\n").splitlines()))
        assert frames[-1]["event"] == "done", frames
        return next(row["text"] for row in frames if row.get("event") == "item")

    if parent == "codex":
        env["TOUCHSTONE_PROFILE_TOOLS"] = "[]"
        (profiles/"reader.md").write_text("private instructions")
        job = json.loads(run("agent", json.dumps(args)))
    else:
        (profiles/"reader.md").write_text("---\ntools: []\n---\nprivate instructions")
        args["model"] = "special"
        (root/"assignment").write_text(json.dumps(args))
        job = json.loads(turn("delegate"))
    deadline = time.monotonic() + 15
    while job["status"] == "unknown":
        assert time.monotonic() < deadline, job
        job = json.loads(run("follow", json.dumps(dict(description="wait", ref=job["ref"]))))["items"][0]
    assert job["status"] == "done" and job["text"] == "private answer", job
    request = json.loads((root/"child").read_text())
    assert request["provider"] == child and request["model"] == args.get("model"), request
    assert not request["tools"]
    row, = selected["items"]
    exact = json.dumps(row, ensure_ascii=False, separators=(",", ":"))
    assert request["texts"] == [f"Context\n{exact}\n\n\nCurrent request\n", "private instructions\n\n---\n\ncheck"]
    if parent != "codex":
        del env["TOUCHSTONE_MODEL"], env["TOUCHSTONE_PROVIDER"]
        assert turn("resume") == "resumed"
        for name in ("delegate", "resume"):
            before = json.loads((root/name).read_text())
            assert before["provider"] == parent and before["model"] == "original"
            assert before["tools"] and before["system"] == request["system"]
            assert "private" not in json.dumps(before)
    else:
        for bad in [dict(provider="other"), dict(model=""), dict(model="--help"), dict(model=42)]:
            result = subprocess.run([ts, "agent", json.dumps({**args, **bad})], cwd=root, env=env,
                                    stdin=subprocess.DEVNULL, capture_output=True, timeout=10)
            assert result.returncode and not result.stdout, bad


if len(sys.argv) == 1 or sys.argv[1] == "--print":
    peer(len(sys.argv) > 1)
else:
    with tempfile.TemporaryDirectory(dir=Path("../target").resolve()) as directory:
        check(*sys.argv[1:], Path(directory))
