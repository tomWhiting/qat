#!/usr/bin/env python3
"""Capture isolated Claude launches and optionally inspect actual local requests."""
import json
import os
from pathlib import Path
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ROOT = Path(__file__).resolve().parents[1]
MODE = "ROOST_CLAUDE_CONTEXT"
PROMPT = "ROOST_CLAUDE_SYSTEM_PROMPT"
TOOLS = "ROOST_CLAUDE_TOOLS"

if "--print" in sys.argv:
    assert ROOT / "target" in Path.cwd().parents
    assert not any(name in os.environ for name in (MODE, PROMPT, TOOLS))
    if "--safe-mode" in sys.argv or "--bare" in sys.argv:
        assert os.environ["ENABLE_TOOL_SEARCH"]=="false"
    with open("launches", "a") as record:
        print(json.dumps(sys.argv[1:]), file=record)
    peer = ROOT / "tests/claude_stream.py"
    os.execv(peer, [str(peer), *sys.argv[1:]])

sys.path.insert(0, str(ROOT / "tests"))
from protocol import workspace, wait


def launch(binary, options):
    return workspace(binary, ROOST_PROVIDER=str(binary.with_name("roost-claude")),
                     ROOST_CLAUDE=str(Path(__file__).resolve()), **options)


def offline(binary):
    custom = 'An exact "quote" 🪶\nline two'
    for opts in ({}, {MODE:"minimal"}, {MODE:"bare"}, {MODE:"minimal", PROMPT:custom, TOOLS:"Read,Edit"},
                 {PROMPT:custom}, {TOOLS:""}):
        with launch(binary, opts) as (work, cli):
            cli("new")
            cli("catalog", 1)
            cli("send", 1, "state")
            wait(cli, "ready")
            listing, worker = [json.loads(s) for s in (work / "launches").read_text().splitlines()]
            for args in (listing, worker):
                assert ("--safe-mode" in args) == (opts.get(MODE) == "minimal")
                assert ("--bare" in args) == (opts.get(MODE) == "bare")
                if MODE in opts:
                    assert "--strict-mcp-config" in args and "--disable-slash-commands" in args
                    assert args[args.index("--setting-sources")+1]==""
                for flag, key in [("--system-prompt",PROMPT), ("--tools",TOOLS)]:
                    if MODE in opts or key in opts:
                        assert args[args.index(flag)+1] == opts.get(key,"")
                    else:
                        assert flag not in args
    for opts in ({MODE:"typo"}, {TOOLS:"--bad"}, {TOOLS:"Read,,Edit"}):
        with launch(binary, opts) as (work, cli):
            cli("ask","state")
            wait(cli,"error")
            assert not (work/"launches").exists()
    print("Claude context defaults, literal prompt, tools, isolated discovery and invalid profiles OK")


class Peer(BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass

    def do_POST(self):
        if self.path.split("?")[0] != "/v1/messages":
            return self.send_error(404)
        self.server.calls.append(json.loads(self.rfile.read(int(self.headers["content-length"]))))
        self.send_response(200)
        self.send_header("Content-Type","text/event-stream")
        self.end_headers()
        def event(name,**data):
            self.wfile.write(f"event: {name}\ndata: {json.dumps(dict(type=name,**data))}\n\n".encode())
        event("message_start",message=dict(id="msg_test",type="message",role="assistant",
            model=self.server.calls[-1]["model"],content=[],stop_reason=None,
            stop_sequence=None,usage=dict(input_tokens=1,output_tokens=0)))
        event("content_block_start",index=0,content_block=dict(type="text",text=""))
        event("content_block_delta",index=0,delta=dict(type="text_delta",text="Local"))
        event("content_block_stop",index=0)
        event("message_delta",delta=dict(stop_reason="end_turn",stop_sequence=None),usage=dict(output_tokens=1))
        event("message_stop")


def live(binary, claude):
    for opts in ({MODE:"minimal"}, {MODE:"bare"}, {MODE:"minimal",PROMPT:"Test directive.", TOOLS:"Read"}):
        with ThreadingHTTPServer(("127.0.0.1",0),Peer) as server:
            server.calls=[]
            threading.Thread(target=server.serve_forever,kwargs=dict(poll_interval=.05),daemon=True).start()
            try:
                with workspace(binary, ROOST_PROVIDER=str(binary.with_name("roost-claude")),
                               ROOST_CLAUDE=str(claude), ANTHROPIC_API_KEY="local-fixture",
                               ANTHROPIC_BASE_URL=f"http://127.0.0.1:{server.server_port}",
                               CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1", DISABLE_AUTOUPDATER="1", **opts) as (work,cli):
                    (work/"CLAUDE.md").write_text("SkipProjectInstructionsMarker")
                    cli("ask","test")
                    wait(cli,"ready")
                    assert len(server.calls)==1
                    request=server.calls[0]
                    names=[t.get("name") for t in request.get("tools",[])]
                    assert names == (["Read"] if TOOLS in opts else []),names
                    assert "SkipProjectInstructionsMarker" not in json.dumps(request)
                    assert ("Test directive." in json.dumps(request["system"])) == (PROMPT in opts)
                    print(opts[MODE], "tools",names,"system block lengths",[len(b["text"]) for b in request["system"]])
            finally:
                server.shutdown()


if __name__=="__main__":
    assert __debug__
    binary = Path(sys.argv[1]).resolve(strict=True)
    offline(binary)
    if len(sys.argv)>2:
        live(binary,Path(sys.argv[2]).absolute())
