#!/usr/bin/env python3
"""Offline stream-json stand-in. Execute the advertised MCP server for real."""
import json
import os
from pathlib import Path
import subprocess
import sys

args = sys.argv[1:]


def option(flag):
    return args[args.index(flag) + 1]


assert all(flag in args for flag in (
    "--print", "--verbose", "--no-session-persistence", "--strict-mcp-config",
    "--disable-slash-commands"))
assert not any("skip-permissions" in arg or "bypassPermissions" in arg for arg in args)
assert not any("fixture-key-only" in arg for arg in args)
assert option("--input-format") == option("--output-format") == "stream-json"
assert option("--setting-sources") == option("--tools") == ""
assert option("--system-prompt") == os.environ["TOUCHSTONE_SYSTEM_PROMPT"]
assert option("--model") == "haiku"
assert "--bare" in args
assert os.environ["CLAUDE_CODE_DISABLE_CLAUDE_MDS"] == "1"
assert os.environ["ENABLE_TOOL_SEARCH"] == "false"
if os.environ.get("TEST_BACKPRESSURE"):
    # More than a pipe of startup data before accepting the large prompt.
    print(json.dumps(dict(type="system", subtype="plugin_install", text="x" * 240000)), flush=True)
row = json.loads(sys.stdin.readline())
assert row["type"] == "user" and row["client_composed"]
assert row["message"]["role"] == "user"
text = row["message"]["content"]
if isinstance(text, list):
    assert [b["type"] for b in text] == ["text", "text"]
    context = text[0]["text"]
    assert context.startswith("Context\n") and context.endswith("\n\nCurrent request\n")
    history = [json.loads(line) for line in context.splitlines() if line.startswith("{")]
    assert [(msg["role"], msg["text"]) for msg in history] == [
        ("user", "/literal @plan"), ("assistant", "reply from Claude")]
    assert text[1]["text"] == "again" * 30000
    text = "again"
else:
    assert text in ("/literal @plan", "restricted", "missing tools", "failure"), text
tools, servers = [], []
if text == "restricted":
    assert "--mcp-config" not in args and "--allowedTools" not in args
elif text != "missing tools":
    config = json.loads(option("--mcp-config"))["mcpServers"]
    assert list(config) == ["touchstone"]
    server = config["touchstone"]
    assert server["args"] == ["--mcp"]
    env = {"HOME": str(Path.cwd()), "PATH": "/usr/bin:/bin", **server["env"]}
    assert env["TOUCHSTONE_HISTORY"] == os.environ["TOUCHSTONE_HISTORY"]
    assert env["TOUCHSTONE_PROVIDER"] == "claude"
    assert env["TOUCHSTONE_CLAUDE"] == os.environ["TOUCHSTONE_CLAUDE"]
    messages = [
        dict(id=1, method="initialize", params=dict(protocolVersion="2024-11-05",
             capabilities={}, clientInfo=dict(name="fixture", version="1"))),
        dict(method="notifications/initialized"),
        dict(id=2, method="tools/list"),
        dict(id=3, method="tools/call", params=dict(name="shell", arguments=dict(
            description="Check the checkout", command='printf "%s" "$TOUCHSTONE_HISTORY"', brief=True))),
        dict(id=4, method="tools/call", params=dict(name="shell", arguments=dict(
            description="Count without preview", command='printf withheld >&2', refs_only=True))),
    ]
    wire = "".join(json.dumps(dict(jsonrpc="2.0", **m)) + "\n" for m in messages)
    proc = subprocess.run([server["command"], *server["args"]], env=env,
                          input=wire, capture_output=True, text=True, timeout=10, check=True)
    output = {item["id"]: item["result"] for item in map(json.loads, proc.stdout.splitlines())}
    tools = ["mcp__touchstone__" + t["name"] for t in output[2]["tools"]]
    assert set(tools) == set(option("--allowedTools").split(","))
    assert sorted(t.split("__")[-1] for t in tools) == ["agent", "bind", "follow", "shell"]
    schemas = {t["name"]: t["inputSchema"] for t in output[2]["tools"]}
    for name, key in [("shell", "brief"), ("shell", "refs_only"), ("bind", "brief")]:
        assert schemas[name]["properties"][key]["type"] == "boolean"
        assert key not in schemas[name]["required"]
    brief = json.loads(output[3]["content"][0]["text"])
    assert not brief["actions"] and brief["items"][0]["text"] == env["TOUCHSTONE_HISTORY"]
    body = output[4]["content"][0]["text"]
    assert "withheld" not in body
    assert json.loads(body)["items"][0]["output"]["stderr"]["bytes"] == 8
    servers = [{"name": "touchstone", "status": "connected"}]
print(json.dumps(dict(type="system", subtype="init", tools=tools, mcp_servers=servers)))
if text == "failure":
    # The RPC succeeded but the command failed. Its receipt exceeds one display item.
    receipt = json.dumps(dict(status="failed", items=[dict(stderr="x"*40000)]))
    result = dict(type="tool_result", tool_use_id="large", content=receipt, is_error=False)
    print(json.dumps(dict(type="user", message=dict(content=[result]))))
    print(json.dumps(dict(type="assistant", message=dict(content=[dict(type="text", text="unfinished")]))))
if text == "again":
    # Several bounded frames together exceed the ordinary shell capture cap.
    for _ in range(5):
        print(json.dumps(dict(type="assistant", message="x" * 240000)))
print(json.dumps(dict(type="result", subtype="success", is_error=text == "failure",
                      result="reply from Claude")))
