"""Run a real, isolated Codex app server against a loopback-only Responses fixture.
No account or live model. Hold streams open to prove concurrency. Optional
--tool requests a single read-only printf in an existing conversation.
--dictate holds a local speech double across typing and a slot change.
"""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import threading
import time
sys.path.insert(0,str(Path(__file__).resolve().parent))
from roost_rss import visible_rss

assert __debug__
app=Path(__file__).resolve().parents[1]
exe=Path(os.environ.get("ROOST_TEST_BINARY",app/"target/release/roost")).resolve()
codex=shutil.which(os.environ.get("ROOST_CODEX","codex-channels"))
assert codex
total=int(sys.argv[1]) if len(sys.argv)>1 else 2
assert 1<=total<=60
home=app/"target"/f"loopback-{os.getpid()}"
config=home/".codex"
home.mkdir(mode=0o700)
config.mkdir(mode=0o700)
work=home/"project"
work.mkdir()
env=dict(PATH=os.environ["PATH"],HOME=str(home),CODEX_HOME=str(config),ROOST_CODEX=codex,
         LANG="en_US.UTF-8",RUST_LOG="error",NO_PROXY="127.0.0.1")
tickets=set()
release=threading.Event()
burst=threading.Event()
ready=threading.Event()
gate=threading.Lock()
tool_ok=threading.Event()

class Endpoint(BaseHTTPRequestHandler):
    def log_message(self,*args):pass
    def do_POST(self):
        raw=self.rfile.read(int(self.headers.get("Content-Length","0")))
        if not self.path.endswith("/responses"):
            self.send_error(404)
            return
        keys=re.findall(rb"roost-test-[0-9]+",raw)
        if not keys:
            print("Unexpected request",self.path,len(raw),self.headers.get("Content-Encoding"),flush=True)
            self.send_error(400)
            return
        key=keys[-1].decode()
        self.send_response(200)
        self.send_header("Content-Type","text/event-stream")
        self.end_headers()
        def event(t,**data):
            frame={"type":"response."+t,**data}
            self.wfile.write(("event: "+frame["type"]+"\ndata: "+json.dumps(frame)+"\n\n").encode())
            self.wfile.flush()
        event("created",response=dict(id="resp_"+key))
        if key=="roost-test-999" and "--tool" in sys.argv:
            outputs=[x for x in json.loads(raw)["input"]
                     if x.get("type")=="function_call_output" and x.get("call_id")=="call_roost"]
            if not outputs:
                item=dict(type="function_call",id="fc_roost",call_id="call_roost",
                          name="exec_command",arguments=json.dumps({"cmd":"printf roost-command-ok"}))
                event("output_item.added",item=item,output_index=0)
                event("output_item.done",item=item,output_index=0)
                event("completed",response=dict(id="resp_tool"))
                return
            assert "roost-command-ok" in str(outputs[-1]["output"]),str(outputs[-1])[:300]
            tool_ok.set()
        item=dict(type="message",id="msg_"+key,role="assistant",content=[])
        event("output_item.added",item=item,output_index=0)
        event("output_text.delta",delta="Live "+key,output_index=0,content_index=0,item_id=item["id"])
        with gate:
            tickets.add(key)
            if len(tickets)==total:ready.set()
        if not burst.wait(30):return
        for tick in range(1,151):
            if release.wait(.04):break
            event("output_text.delta",delta=f"\nTick {tick:03}    Live update.",output_index=0,content_index=0,item_id=item["id"])
        if not release.wait(10):return
        item.update(content=[dict(type="output_text",text="Done "+key)])
        event("output_item.done",item=item,output_index=0)
        event("completed",response=dict(id="resp_"+key,usage=dict(input_tokens=10,output_tokens=4,total_tokens=14)))

class Local(ThreadingHTTPServer):
    request_queue_size=128
srv=Local(("127.0.0.1",0),Endpoint)
(config/"config.toml").write_text(f'''
model = "gpt-5.4"
model_provider = "fixture"
approval_policy = "on-request"
sandbox_mode = "read-only"
check_for_update_on_startup = false

[model_providers.fixture]
name = "Roost fixture"
base_url = "http://127.0.0.1:{srv.server_port}/v1"
wire_api = "responses"
requires_openai_auth = false
supports_websockets = false
request_max_retries = 0
stream_max_retries = 0
''')
threading.Thread(target=srv.serve_forever,daemon=True).start()

def cli(*args):
    return subprocess.check_output([exe,*args],env=env,cwd=work,timeout=12,text=True).strip()

def start():
    with (home/"diagnostics").open("ab") as errors:
        p=subprocess.Popen([exe,"serve"],cwd=work,env=env,stdin=subprocess.DEVNULL,stderr=errors)
    deadline=time.monotonic()+12
    while not (work/".roost/host.sock").exists():
        assert p.poll() is None, p.returncode
        if time.monotonic()>deadline:
            p.terminate()
            raise TimeoutError("host boot")
        time.sleep(.02)
    return p

def stop(p):
    if p.poll() is None:
        cli("stop","--force")
        assert p.wait(timeout=5)==0
    log=home/"diagnostics"
    if log.stat().st_size:
        print(log.read_text()[:1600],file=sys.stderr,flush=True)
        log.write_text("")

def rss(pid):
    values=subprocess.check_output(["ps","-axo","pid=,ppid=,rss="],text=True)
    rows=[list(map(int,line.split())) for line in values.splitlines()]
    return {k:sum(r for p,parent,r in rows if (p==pid if k=="host" else parent==pid)) for k in ["host","child"]}

def wait_text(n,marker):
    end=time.monotonic()+5
    while time.monotonic()<end:
        data=cli("show",str(n))
        if marker in data:return data
        time.sleep(.02)
    raise AssertionError((n,marker,data[:400]))

p=start()
try:
    before=rss(p.pid)
    start_time=time.monotonic()
    for i in range(1,total+1):
        assert cli("ask",f"roost-test-{i}")==str(i)
    if not ready.wait(16):
        raise AssertionError((len(tickets),cli("list")[:400],cli("show","1")[:400]))
    listing=cli("list")
    assert listing.count("working")==total,listing[:400]
    ids={row.split()[2]:i for i,row in enumerate(listing.splitlines()[1:],1)}
    assert len(ids)==total
    print(total,"concurrent streams, launched in",round(time.monotonic()-start_time,3),"s. RSS KiB",before,"->",rss(p.pid),flush=True)
    wait_text(1,"Live roost-test-1")
    # Control calls share the live stream, without appending their response.
    for slot in {1,total}:
        scope = json.loads(cli("call",str(slot),"thread/read"))["thread"]
        assert ids[scope["id"]]==slot, scope["id"]
        assert scope["id"] not in cli("show",str(slot)).partition("\n\n")[2]
    print("Live thread/read calls bound to their own slots",flush=True)
    sys.path.insert(0,str(app/"tests"))
    import smoke
    smoke.directory,smoke.env,smoke.binary=work,{**env,"TERM":"xterm-256color"},exe
    dictate="--dictate" in sys.argv
    if dictate:
        (home/"stt").symlink_to(app/"tests/helper.py")
        smoke.env["ROOST_STT"]=str(home/"stt")
    tty=smoke.Terminal("attach","1")
    tty.expect(b"Live roost-test-1")
    if dictate:
        tty.send(b"\x17d")
        tty.expect(b"Dictating")
    burst.set()
    tty.expect(b"Tick 003")
    samples=[]
    for i in range(12):
        t=time.perf_counter()
        tty.send(b"x")
        tty.expect(b"x"*(i+1))
        samples.append(round(1000*(time.perf_counter()-t),2))
    if total>1:
        tty.send(b"\t")
        tty.expect(f"2/{total}".encode())
        tty.send(b"\x1b[Z")
        tty.expect(b"x"*12)
    sizes=visible_rss(p.pid,tty.p.pid)
    sizes["app_server"]=sizes.pop("provider")
    print("Streaming RSS KiB",sizes,flush=True)
    if dictate:
        tty.send(b"\x17d")
        tty.expect(b"second line")
        assert "second line" not in cli("show","1")
        tty.send(b"\x15")
        print("Dictation returned to the original draft while streaming OK",flush=True)
    tty.expect(b"Tick 025")
    tty.send(b"\x1b[5~")
    tty.expect(b"Reading history")
    tty.send(b"\x1b[F")
    tty.expect(b"Tick 030")
    tty.send(b"\x15")
    tty.detach()
    assert cli("list").count("working")==total
    print("Type, switch, scroll, follow, detach during updates OK. Key to PTY ms",samples,flush=True)
    release.set()
    for i in range(1,total+1):
        result=wait_text(i,"Done roost-test-"+str(i))
        assert set(re.findall(r"roost-test-\d+",result))=={f"roost-test-{i}"},result[:400]
        assert "Live " not in result,result[:400]
    end=time.monotonic()+4
    while cli("list").count("ready")!=total:
        assert time.monotonic()<end
        time.sleep(.02)
    print("All completed, isolated and reconciled",flush=True)
    skill=config/"skills"/"roost-local"
    skill.mkdir(parents=True)
    (skill/"SKILL.md").write_text("---\nname: roost-local\ndescription: Local discovery probe\n---\nReturn OK.\n")
    catalog=cli("catalog","1")
    assert "skill\troost-local\t" in catalog and "model\t" in catalog,catalog[:500]
    print("App server discovered local skill and models",flush=True)
    tested=None
    if "--tool" in sys.argv:
        failures=re.findall(r"shell_snapshots/([a-f0-9-]+)\.tmp-", (home/"diagnostics").read_text())
        tested=next((tid for tid in failures if tid in ids),next(iter(ids)))
        slot=ids[tested]
        cli("send",str(slot),"roost-test-999")
        result=wait_text(slot,"Done roost-test-999")
        assert tool_ok.is_set() and "roost-command-ok" in result,result[-400:]
        print("Read-only printf returned through Codex in slot",slot,
              "with missing snapshot" if tested in failures else "without observed snapshot failure",flush=True)
finally:
    burst.set()
    release.set()
    stop(p)

p=start()
try:
    recent=[row.split()[0] for row in cli("recent").splitlines()[1:]]
    assert recent and set(recent)<=ids.keys() and len(recent)<=30
    tid=next((t for t in recent if t!=tested),recent[0])
    for scope in ([],["--all"]):
        page=json.loads(cli("sessions",*scope))
        assert page["all"]==bool(scope) and tid in {r["id"] for r in page["rows"]},page
        assert all(r["cwd"]==str(work) and r["updated"] for r in page["rows"])
    print("App-server sessions listed with project and time in both scopes",flush=True)
    assert cli("resume",tid)=="1"
    wait_text(1,f"Done roost-test-{ids[tid]}")
    print("New host resumed saved thread",flush=True)
    first=[json.loads(x) for x in cli("export","1").splitlines()]
    original=next(x for x in first if x["kind"]=="agent")
    assert original["id"] and original["thread"]==tid and original["turn"]
    for i in range(101,111):
        cli("send","1",f"roost-test-{i}")
        wait_text(1,f"Done roost-test-{i}")
        deadline=time.monotonic()+4
        while "ready" not in cli("list"):
            assert time.monotonic()<deadline
    assert original["turn"] in cli("search","1",original["text"])
    records=[json.loads(x) for x in cli("export","1").splitlines()]
    assert len({x["turn"] for x in records})==11+int(tid==tested),len(records)
    assert cli("fork","1",original["turn"])=="2"
    branch=wait_text(2,original["text"])
    assert "roost-test-110" not in branch
    assert tid!=cli("list").splitlines()[2].split()[2]
    cli("name","2","Design review")
    assert "Saved 2" in cli("save")
    print("Eleven turns paged, searched and forked at first turn",flush=True)
    stop(p)
    p=start()
    assert "Requested 2" in cli("restore")
    wait_text(1,"Done roost-test-110")
    wait_text(2,original["text"])
    assert "Design review" in cli("list")
    assert original["text"] not in cli("show","1").splitlines()
    events=[json.loads(line) for line in cli("events","1","--once").splitlines()]
    assert events[0]["state"]=="ready" and events[0]["thread"]==tid
    assert any(x.get("kind")=="agent" and x["text"]=="Done roost-test-110" and x["id"] and x["turn"] for x in events)
    t=smoke.Terminal("attach","1")
    t.expect(b"Done roost-test-110")
    t.send(b"\x18")
    t.expect(b"Editing in a new branch")
    branch=wait_text(3,"Done roost-test-109")
    assert "roost-test-110" not in branch
    assert "roost-test-110" in cli("show","1")
    t.send(b"\x15")
    t.detach()
    print("Ctrl-X reopened last prompt on an unsent branch, original retained",flush=True)
    assert original["turn"] in cli("search","1",original["text"])
    assert cli("get","1",original["id"],original["turn"])==original["text"]
    print("Workspace restored and found text outside the recent window",flush=True)
    t=smoke.Terminal("attach","1")
    t.expect(b"Done roost-test-110")
    t.send(b"keep this draft\x06roost-test-101\r")
    t.expect(b"History  1/2")
    t.send(b"\r")
    t.expect(b"Full message")
    t.send(b"\x18")
    t.expect(b"Editing in a new branch")
    prior=wait_text(4,original["text"])
    assert "roost-test-101" not in prior and "roost-test-110" not in prior
    t.send(b"\x15/go 1\r")
    t.expect(b"keep this draft")
    t.send(b"\x15")
    t.detach()
    print("Edited a paged-out prompt by ID. Original slot retained its unsent draft",flush=True)
finally:
    stop(p)
    srv.shutdown()
    srv.server_close()

# Only remove this run’s isolated, newly created fixture after success.
shutil.rmtree(home)
