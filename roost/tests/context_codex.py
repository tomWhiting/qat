#!/usr/bin/env python3
"""Check new-thread instruction overrides with an isolated stdio peer or a real Codex CLI."""
import json
import os
from pathlib import Path
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PROFILE="ROOST_CODEX_CONTEXT"
BASE="ROOST_CODEX_BASE_INSTRUCTIONS"
DEVELOPER="ROOST_CODEX_DEVELOPER_INSTRUCTIONS"


def peer():
    # Record only test traffic sent to this helper, inside the fixture workspace.
    assert Path(__file__).resolve().parents[1]/"target" in Path.cwd().parents
    def emit(**event):
        print(json.dumps(event),flush=True)
    for line in sys.stdin:
        event=json.loads(line)
        with open("frames.jsonl","a") as output:
            print(json.dumps([event,[key for key in (PROFILE,BASE,DEVELOPER) if key in os.environ]]),file=output)
        method=event["method"]
        args=event.get("params",{})
        if method=="initialized":
            continue
        n=event["id"]
        if method=="initialize":
            emit(id=n,result={"userAgent":"fixture"})
        elif method in ("thread/start","thread/resume"):
            emit(id=n,result=dict(thread=dict(id=args.get("threadId",f"room-{n}")),model="fixture"))
        elif method=="turn/start":
            turn=dict(id=f"turn-{n}",status="completed")
            emit(id=n,result=dict(turn=turn))
            emit(method="turn/completed",params=dict(threadId=args["threadId"],turn=turn))
        else:
            raise AssertionError(method)


if sys.argv[1:]==["app-server"]:
    peer()
    sys.exit(0)

sys.path.insert(0,str(Path(__file__).resolve().parent))
from protocol import workspace,wait


def offline(binary):
    special='quoted "base"\n🪶 \\ changing spaces '
    for settings in ({}, {BASE:special}, {DEVELOPER:"",PROFILE:"inherit"},
                     {PROFILE:"minimal"}, {PROFILE:"minimal",BASE:special,DEVELOPER:"guide", "ROOST_DEVICE_DIR":""}):
        with workspace(binary,ROOST_CODEX=str(Path(__file__).resolve()),**settings) as (work,cli):
            cli("ask","test")
            wait(cli,"ready")
            cli("send",1,"more")
            wait(cli,"ready")
            cli("resume","fixture-old")
            deadline=time.monotonic()+4
            while json.loads(cli("list","--json"))["slots"][1]["state"]!="ready":
                assert time.monotonic()<deadline
                time.sleep(.01)
            rows=[json.loads(line) for line in (work/"frames.jsonl").read_text().splitlines()]
            assert [e["params"]["threadId"] for e,_ in rows if e["method"]=="thread/resume"]==["fixture-old"]
            assert sum(e["method"]=="turn/start" for e,_ in rows)==2
            starts=[event["params"] for event,_ in rows if event["method"]=="thread/start"]
            assert len(starts)==1
            params=starts[0]
            assert params.pop("cwd")==str(work)
            if settings.get(PROFILE)=="minimal":
                cfg=params.pop("config")
                assert cfg["project_doc_max_bytes"]==0 and cfg["skills"]=={"include_instructions":False}
                assert cfg["include_environment_context"] is False and cfg["web_search"]=="disabled"
                assert not any(cfg["features"].values()) and "shell_tool" in cfg["features"]
                assert not set(cfg).intersection({"approval_policy","sandbox_mode","model","model_provider","permissions"})
            expected={field:settings.get(key,"") for key,field in ((BASE,"baseInstructions"),(DEVELOPER,"developerInstructions"))
                      if key in settings or settings.get(PROFILE)=="minimal"}
            assert params==expected,(params,expected)
            for event,leaks in rows:
                assert not leaks,leaks
                if event["method"]!="thread/start":
                    assert not {"baseInstructions","developerInstructions","config"}.intersection(event.get("params",{}))
    for settings,reason in (({PROFILE:"minmal"},"inherit or minimal"),({BASE:"a"*65537},"64 KiB")):
        with workspace(binary,ROOST_CODEX=str(Path(__file__).resolve()),**settings) as (work,cli):
            cli("start",fail=reason)
            assert not (work/"frames.jsonl").exists()
    print("Codex context defaults, overrides, minimal profile, isolation, turn boundaries and invalid settings OK")


class Local(BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass

    def do_POST(self):
        if self.path!="/v1/responses":
            self.send_error(404)
            return
        request=json.loads(self.rfile.read(int(self.headers["content-length"])))
        self.server.calls.append(request)
        self.send_response(200)
        self.send_header("Content-Type","text/event-stream")
        self.end_headers()
        def event(kind,**fields):
            msg={"type":"response."+kind,**fields}
            self.wfile.write(("event: "+msg["type"]+"\ndata: "+json.dumps(msg)+"\n\n").encode())
        event("created",response={"id":"local"})
        if getattr(self.server,"shell_probe",False):
            self.server.shell_probe=False
            event("output_item.done",item=dict(type="function_call",id="fc_probe",call_id="call_probe",
                  name="exec_command",arguments=json.dumps({"cmd":"pwd; git branch --show-current","login":False})))
            event("completed",response={"id":"probe","usage":{"input_tokens":1,"output_tokens":1,"total_tokens":2}})
            return
        event("output_item.done",item=dict(type="message",id="msg",role="assistant",
                                          content=[dict(type="output_text",text="OK")]))
        event("completed",response={"id":"local","usage":{"input_tokens":1,"output_tokens":1,"total_tokens":2}})


def live(binary,codex,model,env):
    with ThreadingHTTPServer(("127.0.0.1",0),Local) as server, workspace(binary,ROOST_CODEX=str(codex),**env) as (work,cli):
        server.calls=[]
        thread=threading.Thread(target=server.serve_forever,kwargs={"poll_interval":.05},daemon=True)
        thread.start()
        try:
            home=work.parent/".codex"
            (work/"AGENTS.md").write_text("ProjectInstructionSentinel")
            skill=home/"skills"/"fixture-marker"
            skill.mkdir(parents=True)
            (skill/"SKILL.md").write_text("---\nname: fixture-marker\ndescription: SkillInstructionSentinel\n---\nExample only.\n")
            (home/"config.toml").write_text(f"""
model={json.dumps(model)}
model_provider="fixture"
approval_policy="on-request"
sandbox_mode="read-only"
check_for_update_on_startup=false
[model_providers.fixture]
name="Roost fixture"
base_url="http://127.0.0.1:{server.server_port}/v1"
wire_api="responses"
requires_openai_auth=false
supports_websockets=false
request_max_retries=0
stream_max_retries=0
""")
            cli("ask","Probe request.")
            wait(cli,"ready")
            settings=json.loads(cli("settings",1))
            assert settings["sandbox"]=="readOnly" and settings["permission"]=="on-request"
            assert len(server.calls)==1
            data=server.calls[0]
            assert data["model"]==model
            serialized=json.dumps(data["input"])
            minimal=env.get(PROFILE)=="minimal"
            assert serialized.count("Probe request.")==1
            for marker in ("ProjectInstructionSentinel","fixture-marker","<permissions","<environment"):
                assert (marker in serialized)==(not minimal),marker
            for key,marker in ((BASE,"BaseSentinel"),(DEVELOPER,"DeveloperSentinel")):
                assert (serialized+data.get("instructions","")).count(marker)==int(key in env)
            print(model,env.get(PROFILE,"inherit"),"custom" if BASE in env else "default",
                  len(serialized),"input JSON chars, input items",len(data["input"]),",",
                  len(data.get("tools",[])),"top-level tools")
        finally:
            server.shutdown()
            thread.join(timeout=1)


if __name__=="__main__":
    assert __debug__
    exe=Path(sys.argv[1]).resolve(strict=True)
    if len(sys.argv)==2:
        offline(exe)
    else:
        cli=Path(sys.argv[2]).resolve(strict=True)
        for model in ("gpt-5.5","gpt-6.3-astra"):
            for env in ({},{PROFILE:"minimal"},{PROFILE:"minimal",BASE:"BaseSentinel",DEVELOPER:"DeveloperSentinel"}):
                live(exe,cli,model,env)
