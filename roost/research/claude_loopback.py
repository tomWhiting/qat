"""Installed Claude Code, isolated HOME, no account, hooks, tools or live model."""
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import threading
import time

assert __debug__
app=Path(__file__).resolve().parents[1]
binary=app/"target/release/roost"
claude=shutil.which("claude")
assert claude
home=app/"target"/f"claude-loopback-{os.getpid()}"
work=home/"work"
home.mkdir(mode=0o700)
work.mkdir()
history=[]

class Peer(BaseHTTPRequestHandler):
    def log_message(self,*args): pass
    def do_POST(self):
        payload=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if self.path.split("?")[0]!="/v1/messages":
            self.send_error(404)
            return
        history.append(payload["messages"])
        n=len(history)
        message=dict(id=f"msg_{n}",type="message",role="assistant",model=payload["model"],
                     content=[],stop_reason=None,stop_sequence=None,usage=dict(input_tokens=5,output_tokens=0))
        assert payload.get("stream")
        self.send_response(200)
        self.send_header("Content-Type","text/event-stream")
        self.end_headers()
        def event(kind,**data):
            body=json.dumps(dict(type=kind,**data))
            self.wfile.write(f"event: {kind}\ndata: {body}\n\n".encode())
            self.wfile.flush()
        event("message_start",message=message)
        for i,text in enumerate([f"Left {n}",f"Right {n}"]):
            event("content_block_start",index=i,content_block=dict(type="text",text=""))
            event("content_block_delta",index=i,delta=dict(type="text_delta",text=text))
            event("content_block_stop",index=i)
        event("message_delta",delta=dict(stop_reason="end_turn",stop_sequence=None),usage=dict(output_tokens=6))
        event("message_stop")

server=ThreadingHTTPServer(("127.0.0.1",0),Peer)
threading.Thread(target=server.serve_forever,daemon=True).start()
wrapper=home/"client"
wrapper.write_text('''#!/bin/sh
echo "$$" >> "$HOME/pids"
exec "$CLIENT" --bare --model sonnet --tools "" --strict-mcp-config --system-prompt "Offline fixture" "$@" 2>>"$HOME/errors"
''')
wrapper.chmod(0o700)
env=dict(HOME=str(home),PATH=os.environ["PATH"],CLIENT=claude,CLAUDE_CONFIG_DIR=str(home/".claude"),
         ANTHROPIC_BASE_URL=f"http://127.0.0.1:{server.server_port}",ANTHROPIC_API_KEY="local-fixture",
         CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1",DISABLE_AUTOUPDATER="1",
         ROOST_PROVIDER=str(binary.with_name("roost-claude")),ROOST_CLAUDE=str(wrapper))

def call(*args):
    return subprocess.check_output([binary,*args],text=True,cwd=work,env=env,timeout=12).strip()

def finished(slot,n):
    deadline=time.monotonic()+15
    while time.monotonic()<deadline:
        state=json.loads(call("list","--json"))["slots"][int(slot)-1]
        if state["state"]=="error":break
        if state["state"]=="ready":
            display=call("show",slot)
            if f"Right {n}" in display:
                assert display.count(f"Left {n}")==display.count(f"Right {n}")==1,display
                return state["thread"]
        time.sleep(.04)
    print(state,call("show",slot),(home/"errors").read_text()[:500])
    raise AssertionError(f"turn {n} not completed")

ok=False
try:
    print(subprocess.check_output([claude,"--version"],text=True,env=env,cwd=work).strip(),flush=True)
    slot=call("ask","First controlled prompt")
    session=finished(slot,1)
    # Mimic only Lyx's announcement. Read the live transcript Claude actually writes.
    observer=home/"observer"
    observer.mkdir()
    (home/"sessions").mkdir()
    record,=(home/".claude"/"projects").glob(f"*/{session}.jsonl")
    (home/"sessions/reader.json").write_text(json.dumps(dict(session=session,record=str(record))))
    def watch(*args):
        return subprocess.check_output([binary,*args],text=True,cwd=observer,
                                       env=dict(env,LYX_HOME=str(home)),timeout=12).strip()
    def observed(*phrases):
        deadline=time.monotonic()+5
        while time.monotonic()<deadline:
            snapshot=watch("show","1")
            if all(snapshot.count(word)==1 for word in phrases):return
            time.sleep(.05)
        raise AssertionError(snapshot)
    assert watch("lyx","reader","--headless")=="1"
    observed("First controlled prompt","Left 1","Right 1")
    # A private terminal in the same project, a scripted KKS worker and the
    # installed Claude CLI. Never inherit a microphone or clipboard helper.
    sys.path.insert(0,str(app/"tests"))
    import smoke
    smoke.directory=work
    smoke.binary=binary
    smoke.env=dict(env,TERM="xterm-256color",ROOST_STT=str(binary.with_name("roost-kks")),
                   ROOST_KKS_WORKER=str(app/"tests/kks_worker.py"))
    t=smoke.Terminal("attach",slot)
    t.expect(b"1/1")
    t.send(b"\x17d")
    t.expect("green café".encode(),plain=True)
    t.send(b"\x01"+b"\x1b[1;2C"*5+b"blue")
    t.expect("blue café".encode(),plain=True)
    t.send(b"\x17d")
    t.expect(b"Dictated into slot 1")
    assert len(history)==1
    t.send(b"\r")
    t.expect(b"Right 2",plain=True)
    t.detach()
    assert finished(slot,2)==session
    assert "blue café on Tuesday" in json.dumps(history[1],ensure_ascii=False)
    assert all(text not in json.dumps(history[1],ensure_ascii=False) for text in ["green café","Green café","unsubstituted"])
    print("Edited KKS take reached Claude only after Enter",flush=True)
    observed("blue café on Tuesday","Left 2","Right 2")
    print("Observer read the installed CLI transcript across both turns",flush=True)
    assert len((home/"pids").read_text().splitlines())==1
    pid=int((home/"pids").read_text())
    sizes={}
    for role in ("claude","adapter","host"):
        ppid,rss=subprocess.check_output(["ps","-o","ppid=,rss=","-p",str(pid)],text=True).split()
        sizes[role]=int(rss)
        pid=int(ppid)
    print("Two turns, both text blocks once, one CLI process. RSS KiB",sizes,flush=True)
    call("stop")
    page=json.loads(call("sessions"))
    assert page["provider"]=="claude" and [r["id"] for r in page["rows"]]==[session],page
    assert "First controlled prompt" in page["rows"][0]["preview"]
    assert len(history)==2 and len((home/"pids").read_text().splitlines())==1
    print("Saved browser located the installed CLI record without starting another worker.")
    slot=call("resume",page["rows"][0]["id"])
    assert len(history)==2 and len((home/"pids").read_text().splitlines())==1
    call("send",slot,"Third controlled prompt")
    assert finished(slot,3)==session
    assert len(history)==3 and len((home/"pids").read_text().splitlines())==2
    for phrase in ("First controlled prompt","blue café on Tuesday","Left 1","Right 2"):
        assert phrase in json.dumps(history[2],ensure_ascii=False),phrase
    print("New host and new CLI resumed same ID. Prior prompts and responses reached the local server.")
    observed("Third controlled prompt","Left 3","Right 3")
    watch("stop")
    call("stop")
    work=home/"another-project"
    work.mkdir()
    assert not json.loads(call("sessions"))["rows"]
    assert session in [r["id"] for r in json.loads(call("sessions","--all"))["rows"]]
    slot=call("resume",session)
    assert len(history)==3
    call("send",slot,"Continue from another directory")
    assert finished(slot,4)==session
    assert "First controlled prompt" in json.dumps(history[3])
    print("Other project scope found the original session. First send resumed with prior messages.")
    ok=True
finally:
    subprocess.run([binary,"stop","--force"],cwd=work,env=env,capture_output=True,timeout=8)
    if (home/"observer/.roost/host.sock").exists():
        subprocess.run([binary,"stop"],cwd=home/"observer",env=env,capture_output=True,timeout=8)
    server.shutdown()
    if ok:shutil.rmtree(home)
    else:print("Fixture retained",home)
