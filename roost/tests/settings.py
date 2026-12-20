"""Verify actual settings envelopes through a private host and local stdio peer."""
import json
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import threading
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from protocol import workspace, wait

def main(binary):
    with workspace(binary,ROOST_CODEX=str(Path(__file__).with_name("fake_codex.py").resolve())) as (_, cli):
        def settings():
            return json.loads(cli("settings",1))

        cli("ask","seed")
        wait(cli,"ready")
        before=settings()
        assert (before["model"],before["effort"],before["permission"])==("fixture","medium","on-request"),before
        assert before["sandbox"]=="readOnly" and before["profile"]=="fixture-profile"
        cli("permission",1,"untrusted",fail="unavailable")
        cli("effort",1,"high")
        assert settings()["effort"]=="high"
        cli("effort",1,"default")
        assert settings()==before
        catalog=cli("catalog",1)
        assert "effort\tfixture\tlow,medium,high\tmedium" in catalog
        assert "effort\tfixture-fast\tlow,medium\tlow" in catalog
        assert "permission\tuntrusted\t" in catalog and "hidden" not in catalog
        cli("model",1,"fixture-fast","high",fail="unavailable")
        cli("permission",1,"danger-full-access",fail="unavailable")
        assert settings()==before
        cli("effort",1,"high")
        assert settings()["effort"]=="high"
        cli("effort",1,"default")
        assert settings()["effort"]=="medium"
        cli("effort",1,"high")
        cli("model",1,"fixture-fast")
        staged=settings()
        assert staged["model"]=="fixture" and staged["nextModel"]=="fixture-fast",staged
        assert staged["nextEffort"]=="low",staged
        cli("send",1,"read-settings")
        wait(cli,"ready")
        after=settings()
        assert after["model"]=="fixture-fast" and after["effort"]=="low",after
        assert not after["nextModel"] and not after["nextEffort"]
        assert '"model": "fixture-fast"' in cli("show",1)
        cli("send",1,"review")
        token=wait(cli,"input")["request"]
        cli("permission",1,"never",fail="fixture policy refusal")
        assert settings()["permission"]=="on-request" and wait(cli,"input")["request"]==token
        cli("permission",1,"untrusted")
        assert wait(cli,"input")["request"]==token
        state=settings()
        assert state["permission"]=="untrusted" and state["sandbox"]=="readOnly" and state["profile"]=="fixture-profile",state
        cli("reply",1,"deny "+str(token))
        wait(cli,"ready")
        cli("send",1,"read-settings")
        wait(cli,"ready")
        history=cli("show",1)
        assert '"approvalPolicy": "untrusted"' in history and '"effort": "low"' in history
        assert history.count("model fixture-fast")==2,history
        cli("model",1,"fixture","high")
        cli("send",1,"read-settings")
        wait(cli,"ready")
        assert settings()["effort"]=="high" and '"effort": "high"' in cli("show",1)
        print("Codex model-specific effort, reset, staged model, permission refusals, pending request and next-turn settings OK")


class Local(BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass

    def do_POST(self):
        raw=self.rfile.read(int(self.headers['content-length']))
        req=json.loads(raw)
        self.server.received.append((req.get('model'),req.get('reasoning')))
        last=next(v for v in reversed(req["input"]) if v.get("role")=="user")
        self.server.prompts.append(last["content"][0]["text"])
        self.send_response(200)
        self.send_header("Content-Type","text/event-stream")
        self.end_headers()
        def send(kind,**kwargs):
            obj={"type":"response."+kind,**kwargs}
            self.wfile.write(("event: "+obj["type"]+"\ndata: "+json.dumps(obj)+"\n\n").encode())
        send("created",response={"id":"local"})
        send("output_item.done",item=dict(type="message",id="msg",role="assistant",content=[dict(type="output_text",text="Local!")]))
        send("completed",response={"id":"local","usage":{"input_tokens":1,"output_tokens":1,"total_tokens":2}})

def loopback(binary, codex):
    with ThreadingHTTPServer(("127.0.0.1",0),Local) as http, workspace(binary,ROOST_CODEX=str(codex)) as (work, cli):
        http.received=[]
        http.prompts=[]
        threading.Thread(target=http.serve_forever,daemon=True).start()
        (work.parent/".codex/config.toml").write_text(f"""
model="gpt-5.5"
model_provider="fixture"
approval_policy="on-request"
sandbox_mode="read-only"
check_for_update_on_startup=false
[model_providers.fixture]
name="Roost fixture"
base_url="http://127.0.0.1:{http.server_port}/v1"
wire_api="responses"
requires_openai_auth=false
supports_websockets=false
request_max_retries=0
stream_max_retries=0
""")
        cli("ask","test")
        wait(cli,"ready")
        before=json.loads(cli("settings",1))
        assert before["permission"]=="on-request" and before["sandbox"]=="readOnly",before
        catalog=cli("catalog",1)
        assert "effort\tgpt-5.5\tlow,medium,high,xhigh\tmedium" in catalog
        assert "permission\tuntrusted\t" in catalog
        cli("effort",1,"high")
        cli("permission",1,"untrusted")
        for prompt,expected in [("second","high"),("third","medium")]:
            if expected=="medium":
                cli("effort",1,"default")
            cli("send",1,prompt)
            wait(cli,"ready")
            after=json.loads(cli("settings",1))
            assert after["thread"]==before["thread"] and after["sandbox"]=="readOnly",after
            assert after["permission"]=="untrusted" and after["effort"]==expected,after
            assert not after["nextEffort"] and not after["nextPermission"],after
            assert http.received[-1]==("gpt-5.5",{"effort":expected}),http.received
        cli("model",1,"gpt-6.3-astra","low")
        cli("send",1,"fourth")
        wait(cli,"ready")
        after=json.loads(cli("settings",1))
        assert after["model"]=="gpt-6.3-astra" and after["effort"]=="low",after
        model, reasoning=http.received[-1]
        assert model=="gpt-6.3-astra" and reasoning["effort"]=="low",http.received
        # Model switches can trigger a separate compaction request. It must
        # not send the user's next prompt to the outgoing model as well.
        assert http.prompts[:3]==["test","second","third"] and http.prompts[-1]=="fourth"
        assert all("CONTEXT CHECKPOINT" in text for text in http.prompts[3:-1]),http.received
        print("Real isolated Codex app server, read-only sandbox, updated approval mode and loopback requests",http.received)
        http.shutdown()

if __name__=="__main__":
    assert __debug__
    binary=Path(sys.argv[1]).resolve(strict=True)
    main(binary)
    if len(sys.argv)>2:
        loopback(binary,Path(sys.argv[2]).resolve(strict=True))
