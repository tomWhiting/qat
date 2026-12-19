"""Real CLI processes and real Touchstone tool calls, local model endpoints only."""
import json
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from protocol import workspace, wait


class Peer(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        path = self.path.split("?")[0]
        if path not in ("/v1/messages", "/v1/responses"):
            return self.send_error(404)
        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
        first = not self.server.calls
        self.server.calls.append(body)
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()

        def emit(kind, **payload):
            data = json.dumps(dict(type=kind, **payload))
            self.wfile.write(f"event: {kind}\ndata: {data}\n\n".encode())

        args = json.dumps(dict(description="Read a marker", command="printf local-marker"))
        if path == "/v1/responses":
            emit("response.created", response={"id": "local"})
            if first:
                item = dict(type="function_call", id="fc_local", call_id="call_local",
                            name="shell", arguments=args)
            else:
                item = dict(type="message", id="msg", role="assistant",
                            content=[dict(type="output_text", text="Local reply.")])
            emit("response.output_item.done", item=item)
            emit("response.completed", response={"id":"r","usage":{"input_tokens":1,"output_tokens":1,"total_tokens":2}})
        else:
            emit("message_start", message=dict(id="m", type="message", role="assistant",
                model=body["model"], content=[], stop_reason=None, stop_sequence=None,
                usage=dict(input_tokens=1, output_tokens=0)))
            if first:
                emit("content_block_start", index=0, content_block=dict(
                    type="tool_use", name="mcp__touchstone__shell", id="tool_1", input={}))
                emit("content_block_delta", index=0, delta=dict(type="input_json_delta",partial_json=args))
            else:
                emit("content_block_start", index=0, content_block=dict(type="text", text=""))
                emit("content_block_delta", index=0, delta=dict(type="text_delta", text="Local reply."))
            emit("content_block_stop", index=0)
            emit("message_delta", delta=dict(stop_reason="tool_use" if first else "end_turn", stop_sequence=None),
                 usage=dict(output_tokens=1))
            emit("message_stop")


def test(binary, provider, exe, *, bare=True):
    with ThreadingHTTPServer(("127.0.0.1", 0), Peer) as server:
        server.calls = []
        url = f"http://127.0.0.1:{server.server_port}"
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            with workspace(binary, TOUCHSTONE_PROVIDER=provider, ROOST_DEVICE_DIR="",
                           TOUCHSTONE_MODEL="haiku" if provider=="claude" else "gpt-6-luna",
                           TOUCHSTONE_CODEX=str(exe), TOUCHSTONE_CLAUDE=str(exe),
                           ANTHROPIC_BASE_URL=url,
                           **{("ANTHROPIC_API_KEY" if bare else "ANTHROPIC_AUTH_TOKEN"): "fixture-only"},
                           DISABLE_AUTOUPDATER="1", CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1") as (work, cli):
                (work.parent/".codex/config.toml").write_text(f"""
model_provider="fixture"
check_for_update_on_startup=false
developer_instructions="Unrelated project instructions"
[features]
multi_agent_v2=true
shell_tool=true
code_mode_only=true
[model_providers.fixture]
name="Touchstone loopback"
base_url="{url}/v1"
wire_api="responses"
requires_openai_auth=false
supports_websockets=false
request_max_retries=0
stream_max_retries=0
[mcp_servers.unrelated]
command="/usr/bin/false"
""")
                for name in ("AGENTS.md","CLAUDE.md"):
                    (work / name).write_text("Unrelated project instructions")
                cli("--provider", "touchstone", "ask", "Read a marker")
                wait(cli,"ready")
                assert "Local reply." in cli("show", 1), cli("show",1)
                assert len(server.calls)==2
                request=server.calls[0]
                runtime=(Path(__file__).resolve().parents[2]/"touchstone/tools/system.md").read_text()
                names={"agent","shell","bind","follow"}
                if provider=="codex":
                    blocks=request["input"]
                    tools=[*request.get("tools",[]),*(t for b in blocks for g in b.get("tools",[]) for t in g["tools"])]
                    assert sorted(t["name"] for t in tools)==sorted(names), [t["name"] for t in tools]
                    instructions=[request.get("instructions","")]+[t["text"] for b in blocks
                        if b.get("role") in ("developer","system") for t in b.get("content",[])]
                    assert [i for i in instructions if i]==[runtime], [len(i) for i in instructions]
                else:
                    assert sorted(t["name"] for t in request["tools"])==sorted("mcp__touchstone__"+n for n in names)
                    # This Claude CLI identifies itself even in --bare mode.
                    system=[b["text"] for b in request["system"]]
                    assert system in ([runtime], ["You are a Claude agent, built on Anthropic's Claude Agent SDK.",runtime]),system
                    if bare:
                        assert not any(m.get("content") for m in request["messages"] if m["role"]=="system")
                assert "Unrelated project instructions" not in json.dumps(request)
                assert "local-marker" in json.dumps(server.calls[1])
                assert "exit status: 0" in json.dumps(server.calls[1])
                cli("send",1,"Follow up")
                wait(cli,"ready")
                assert len(server.calls)==3, cli("show",1)
                continued=json.dumps(server.calls[-1])
                assert "Follow up" in continued and "local-marker" in continued and "Current request" not in continued, continued[-500:]
                print(provider, "Shell returned to provider through Roost")
        finally:
            server.shutdown()


if __name__=="__main__":
    assert __debug__
    binary, exe = (Path(sys.argv[i]).resolve(strict=True) for i in (1,3))
    test(binary,sys.argv[2],exe)
    if sys.argv[2]=="claude":
        test(binary,"claude",exe,bare=False)
