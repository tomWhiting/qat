#!/usr/bin/env python3
"""Exercise the native adapter with a real Claude binary and a loopback-only model."""
import json
import os
from pathlib import Path
import select
import shutil
import subprocess
import sys
import threading
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# Act as the adapter's CLI wrapper. No user profile, inherited provider
# credentials, extensions, or external model endpoint.
if "--print" in sys.argv:
    cli=os.environ["FIXTURE_CLI"]
    os.execv(cli,[cli,"--safe-mode","--strict-mcp-config","--setting-sources","",
                  "--no-session-persistence","--model","haiku","--system-prompt","Local test.",
                  "--tools","Write",*sys.argv[1:]])

class LocalModel(BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass

    def do_POST(self):
        if self.path.split("?")[0]!="/v1/messages":
            return self.send_error(404)
        req=json.loads(self.rfile.read(int(self.headers["content-length"])))
        if hasattr(self.server,"models"):
            self.server.models.append(req["model"])
        self.server.calls+=1
        if self.server.calls>4:
            return self.send_error(400)
        turn=(self.server.calls+1)//2
        action=self.server.calls%2==1
        if action and not any(tool["name"]=="Write" for tool in req.get("tools",[])):
            return self.send_error(400,"Write unavailable")
        self.send_response(200)
        self.send_header("Content-Type","text/event-stream")
        self.end_headers()
        def event(name,**fields):
            data=json.dumps(dict(type=name,**fields))
            self.wfile.write(f"event: {name}\ndata: {data}\n\n".encode())
        event("message_start",message=dict(id=f"msg_{self.server.calls}",type="message",
            role="assistant",model=req["model"],content=[],stop_reason=None,stop_sequence=None,
            usage=dict(input_tokens=2,output_tokens=0)))
        if action:
            event("content_block_start",index=0,content_block=dict(
                type="tool_use",name="Write",id=f"tool_{turn}",input={}))
            args=dict(file_path=str(self.server.work/f"test-{turn}"),content="Only on approval.")
            event("content_block_delta",index=0,delta=dict(type="input_json_delta",partial_json=json.dumps(args)))
        else:
            event("content_block_start",index=0,content_block=dict(type="text",text=""))
            event("content_block_delta",index=0,delta=dict(type="text_delta",text="Local reply."))
        event("content_block_stop",index=0)
        event("message_delta",delta=dict(stop_reason="tool_use" if action else "end_turn",
            stop_sequence=None),usage=dict(output_tokens=1))
        event("message_stop")

def exercise(child,server):
    def send(op,run,**fields):
        child.stdin.write((json.dumps(dict(op=op,run=run,slot=1,**fields))+"\n").encode())
        child.stdin.flush()
    def read():
        assert select.select([child.stdout],[],[],15)[0], "adapter timed out"
        data=json.loads(child.stdout.readline())
        assert data.get("event")!="error",data
        return data
    assert read()["provider"]=="claude"
    thread=""
    for turn,allow in [(1,False),(2,True)]:
        run=f"turn_{turn}"
        send("send",run,text=f"Local test {turn}",thread=thread)
        seen=False
        while True:
            row=read()
            assert row["run"]==run
            if row["event"]=="session":
                thread=row["thread"]
            if row["event"]=="approval":
                assert not seen and "Write" in row["text"] and f"test-{turn}" in row["text"]
                assert not (server.work/f"test-{turn}").exists()
                seen=True
                send("answer",run,id=row["id"],allow=allow)
            if row["event"]=="done":
                break
        assert seen,("permission missing",server.calls)
        assert not (server.work/"test-1").exists()
        if allow:
            assert (server.work/"test-2").read_text()=="Only on approval."
        send("control","query",thread=thread,method="get_context_usage",params={})
        control=read()
        assert control["event"]=="control" and control["run"]=="query" and control.get("result"),control
    child.stdin.close()
    assert child.wait(timeout=5)==0 and server.calls==4
    print("Local Claude CLI and synthetic model verified refusal, approval, original Write input, and two context queries.")

def main():
    assert __debug__ and len(sys.argv)==3,"usage: claude_loopback.py ADAPTER CLAUDE"
    adapter,cli=[Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
    root=Path(__file__).resolve().parents[1]/"target"/f"claude-loopback-{uuid.uuid4().hex}"
    root.mkdir(mode=0o700)
    try:
        with ThreadingHTTPServer(("127.0.0.1",0),LocalModel) as server:
            server.work=root/"work"
            server.work.mkdir()
            server.calls=0
            thread=threading.Thread(target=server.serve_forever,daemon=True)
            thread.start()
            env=dict(HOME=str(root),PATH="/usr/bin:/bin",CLAUDE_CONFIG_DIR=str(root/".claude"),
                     ANTHROPIC_BASE_URL=f"http://127.0.0.1:{server.server_port}",
                     ANTHROPIC_API_KEY="local-fixture",CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1",
                     DISABLE_AUTOUPDATER="1",ENABLE_TOOL_SEARCH="false",NO_COLOR="1",TERM="dumb",
                     FIXTURE_CLI=str(cli),ROOST_CLAUDE=str(Path(__file__).resolve()))
            with subprocess.Popen([adapter],cwd=server.work,env=env,stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE,bufsize=0) as child:
                try:
                    exercise(child,server)
                finally:
                    if child.poll() is None:
                        child.stdin.close()
                        child.wait(timeout=5)
                    server.shutdown()
                    thread.join(timeout=2)
    finally:
        shutil.rmtree(root)

if __name__=="__main__":
    main()
