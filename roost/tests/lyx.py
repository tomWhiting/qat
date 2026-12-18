"""Drive real release clients against private Lyx recordings in this checkout."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

sys.path.insert(0,str(Path(__file__).resolve().parent))
from smoke import Terminal,binary,cli,check,directory,env

home=directory/"lyx"
env["LYX_HOME"]=str(home)


def observe(agent,ok=True):
    p=subprocess.run([binary,"lyx",agent,"--headless"],cwd=directory,env=env,capture_output=True,timeout=12)
    assert (p.returncode==0)==ok,(p.returncode,p.stderr)
    return p.stdout.decode().strip()

def publish(agent,session,record=None):
    path=home/"sessions"/(agent+".json")
    new=path.with_suffix(".next")
    new.write_text(json.dumps({"session":session,"record":str(record) if record else None}))
    new.replace(path)

def append(path,row):
    with path.open("ab") as f:
        f.write(row if isinstance(row,bytes) else json.dumps(row,ensure_ascii=False).encode()+b"\n")

def codex(text,key,thread="a"):
    return {"method":"item/completed","params":{"threadId":thread,"turnId":"t","completedAtMs":1700000000000,
        "item":{"id":key,"type":"agentMessage","text":text}}}

def test():
    (home/"sessions").mkdir(parents=True)
    a=home/"streams"/"team%one"/"codex"/"a.jsonl"
    a.parent.mkdir(parents=True)
    publish("team%one","a")
    append(a,codex("ancient","0"))
    append(a,b"x"*3000000+b"\n")
    append(a,b"{broken\n")
    append(a,codex("foreign","1","other"))
    append(a,{"method":"item/completed","params":{"threadId":"a","turnId":"t",
        "item":{"id":"user1","type":"userMessage","content":[{"type":"text","text":"question"}]}}})
    append(a,codex("first","2"))
    append(a,codex("updated","2"))
    observe("missing",False)
    publish("bad","../unsafe")
    observe("bad",False)
    # An already running writable provider must never receive a Lyx resume.
    cli("start")
    try:
        observe("team/one",False)
        assert not json.loads(cli("list","--json"))["slots"]
    finally:
        cli("stop")
    deadline=time.monotonic()+4
    while (directory/".roost/host.sock").exists():
        assert time.monotonic()<deadline
        time.sleep(.01)
    with ThreadPoolExecutor(3) as pool:
        assert list(pool.map(observe,["team/one"]*3))==["1"]*3
    try:
        assert cli("capabilities")=="lyx  observe"
        output=check(1,"updated")
        assert "you  question" in output and "older items" in output
        assert all(x not in output for x in ["ancient","foreign","first"])
        for cmd in [("send","1","keep"),("queue","1","keep"),("new",),("ask","keep"),("interrupt","1"),("reply","1","no"),("fork","1"),("call","1","get_settings")]:
            cli(*cmd,ok=False)
        t=Terminal("lyx","team/one")
        t.expect(b"Read only",plain=True)
        t.send(b"kept draft\r")
        t.expect(b"read-only observer",plain=True)
        t.send(b"\x15")
        wire=json.dumps(codex("café","3"),ensure_ascii=False).encode()
        append(a,wire[:-4])
        # Wait for a second slot to actually update while slot 1 is incomplete.
        b=home/"streams"/"two"/"b.jsonl"
        b.parent.mkdir(parents=True)
        publish("two","b")
        msg={"type":"assistant","session_id":"b","uuid":"u","message":{"content":[{"type":"text","text":"visible"}]}}
        append(b,{**msg,"parent_tool_use_id":"child","message":{"content":"hidden"}})
        append(b,msg)
        assert observe("two")=="2"
        assert "hidden" not in check(2,"visible")
        assert "caf" not in cli("show","1")
        append(a,wire[-4:]+b"\n")
        t.expect("café".encode(),plain=True)
        t.detach()
        append(a,b"x"*1200000+b"\n")
        append(a,codex("after oversize","4"))
        assert "1 MiB skipped" in check(1,"after oversize")
        c=a.with_name("c.jsonl")
        append(c,codex("replacement","5","c"))
        publish("team%one","c")
        assert "replacement" not in check(1,"changed sessions")
        assert observe("team/one")=="3"
        check(3,"replacement")
        assert "replacement" not in cli("show","1")
        assert "replacement" in cli("search","3","replacement")
        b.write_bytes(b"")
        check(2,"truncated")
        d=home/"four.jsonl"
        append(d,{"sessionId":"d","type":"user","message":{"content":"local transcript"}})
        publish("four","d",d)
        assert observe("four")=="4"
        check(4,"local transcript")
        e=home/"five.jsonl"
        append(e,{"type":"session_meta","payload":{"id":"e"}})
        append(e,{"type":"event_msg","payload":{"type":"agent_message","message":"rollout reply"}})
        publish("five","e",e)
        assert observe("five")=="5"
        check(5,"rollout reply")
        assert [x["state"] for x in json.loads(cli("list","--json"))["slots"]]==["ended","ended","following","following","following"]
    finally:
        cli("stop")
    print("Lyx observer release checks passed")

if __name__=="__main__":
    directory.mkdir(mode=0o700)
    try:test()
    finally:shutil.rmtree(directory)
