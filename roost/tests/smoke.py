"""Exercise the release binary through private terminals and a local stdio fixture."""
from concurrent.futures import ThreadPoolExecutor
import os
import json
from pathlib import Path
import select
import subprocess
import sys
import signal
import shutil
import termios
import time

root=Path(__file__).resolve().parents[1]
binary=root/"target/release/roost"
directory=root/"target"/f"smoke-{os.getpid()}"

env={k:v for k,v in os.environ.items() if not k.startswith("ROOST_")}
env.update(ROOST_CODEX=str(root/"tests/fake_codex.py"),TERM="xterm-256color")

def cli(*args,ok=True,stdin=None):
    p=subprocess.run([binary,*args],cwd=directory,env=env,input=stdin,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=10)
    assert (p.returncode==0)==ok,(args,p.returncode,p.stdout,p.stderr)
    return p.stdout.decode().strip()

def check(n,marker):
    end=time.monotonic()+4
    while time.monotonic()<end:
        result=cli("show",str(n))
        if marker in result:return result
    raise AssertionError((n,marker,result))

class Terminal:
    def __init__(self,*args):
        self.m,self.s=os.openpty()
        termios.tcsetwinsize(self.s,(22,96))
        # Keep the controlling session alive until the shell has checked
        # restoration. Darwin revokes the slave when its session leader exits.
        self.p=subprocess.Popen([sys.executable,"-IB",__file__,"shell",*args],cwd=directory,env=env,stdin=self.s,stdout=self.s,stderr=self.s)
        self.output=b""
    def expect(self,needle):
        chunk=b""
        end=time.monotonic()+5
        while needle not in chunk:
            if self.p.poll() is not None or not select.select([self.m],[],[],max(0,end-time.monotonic()))[0]:
                raise AssertionError((needle,self.p.poll(),self.output[-1200:]))
            chunk+=os.read(self.m,65536)
            self.output=chunk[-1500:]
        return chunk
    def send(self,keys):
        assert os.write(self.m,keys)==len(keys)
    def detach(self):
        self.send(b"\x04")
        assert b"\x1b[?1049l" in self.expect(b"SHELL READY")
        self.send(b"sentinel\n")
        self.expect(b"SHELL DONE")
        assert self.p.wait(timeout=3)==0
        os.close(self.s);os.close(self.m)

def demo():
    cli("--demo","start","60")
    try:
        listing=cli("--demo","list")
        assert listing.count("working")==60
        a=Terminal("--demo","attach","1")
        a.expect(b"60 active")
        b=Terminal("--demo","attach","60")
        b.expect(b"60/60")
        a.send("café".encode())
        a.expect("café".encode())
        a.send(b"\t")
        a.expect(b"2/60")
        a.send(b"\x1b[Z")
        a.expect("café".encode())
        a.send(b"\x15\x10")
        a.expect(b"Conversations")
        a.send(b"\x1b[F\r")
        a.expect(b"60/60")
        a.send(b"\x1b[200~first\nsecond\x1b[201~")
        a.expect(b"second")
        assert "second" not in cli("--demo","show","60")
        a.send(b"\r")
        b.expect(b"message received")
        a.detach()
        b.detach()
        lines=cli("--demo","show","60")
        assert "first\nsecond" in lines
        assert "first\nsecond" not in cli("--demo","show","1")
        c=Terminal("--demo","attach","60")
        c.expect(b"second")
        c.send(b"/go 42\r")
        c.expect(b"42/60")
        c.send(b"draft\x10\x04")
        c.expect(b"Unsaved drafts")
        c.send(b"\x15")
        c.send(b"left-draft")
        c.expect(b"left-draft")
        c.send(b"\x1b[17~")
        c.expect(b"43/60")
        c.send(b"\x1b[18~right-draft")
        c.expect(b"right-draft")
        c.send(b"\x1b[17~")
        c.expect(b"left-draft")
        c.send(b"\r")
        c.expect(b"message received")
        assert "right-draft" in cli("--demo","show","43")
        assert "left-draft" not in cli("--demo","show","42")
        c.send(b"\x1b[18~\x1b[17~")
        c.expect(b"left-draft")
        c.send(b"\x15\x1b[19~")
        c.expect(b"Native selection")
        c.send(b"\x1b[19~")
        c.expect(b"Mouse captured")
        c.detach()
        print("60 simulated threads, two live terminals, switch, paste, detach, reattach, restoration OK",flush=True)
    finally:
        cli("--demo","stop","--force")

def protocol():
    cli("start")
    try:
        assert cli("ask","hold")=="1"
        assert cli("ask","hold")=="2"
        check(1,"hold");check(2,"hold")
        cli("stop",ok=False)
        cli("send","1",'héllo "world"')
        result=check(1,"Completed")
        assert 'héllo "world" 🪶' in result and "intermediate" not in result
        assert "Completed" not in cli("show","2")
        cli("interrupt","2")
        check(2,"Interrupted")
        assert "saved-7" in cli("recent")
        a=Terminal("attach","1")
        a.expect(b"1/2")
        a.send(b"/resume \x1b[200~saved-7\x1b[201~\r")
        a.expect(b"Recovered work")
        a.send(b"/save\r")
        a.expect(b"Saved 3 threads")
        a.send(b"/restore\r")
        a.expect(b"Requested 0 threads")
        a.send(b"\x10hold")
        a.expect(b"Conversations   "+ "› hold".encode())
        a.send(b"\r")
        a.expect(b"1/3")
        a.send(b"\x1b[21~")
        a.expect(b"Saved threads")
        a.send(b"\r")
        a.expect(b"Recovered work")
        a.detach()
        check(3,"Recovered work")
        cli("resume","saved-7",ok=False)
        for text,op,out in [("review","deny","decline"),("question","answer","indigo")]:
            n=cli("ask",text)
            data=check(n,"/"+op)
            token=data.split("/"+op+" ")[1].split()[0]
            t=Terminal("attach","1")
            t.expect(b"1 waiting")
            t.send(b"\x07")
            t.expect(b"Request "+token.encode()+b" waiting")
            if op=="deny":
                t.send(b"\x1b[200~/allow "+token.encode()+b"\x1b[201~\r")
                t.expect(b"answer it first")
                t.send(b"\x15")
            cmd="/"+op+" "+token+(" indigo" if op=="answer" else "")
            t.send(cmd.encode()+b"\r")
            t.expect(b"Result "+out.encode())
            t.detach()
            cli("reply",n,cmd[1:],ok=False)
        n=cli("ask","review")
        token=check(n,"/deny ").split("/deny ")[1].split()[0]
        cli("reply",n,"deny",token)
        check(n,"Result decline")
        cli("ask","-",stdin=b"x"*131073,ok=False)
        n=cli("ask","-",stdin=b"a long\nmultiline prompt")
        check(n,"Completed a long\nmultiline prompt")
        n=cli("ask","format")
        check(n,"## Heading")
        t=Terminal("attach",n)
        frame=t.expect(b"Heading")
        assert b"## Heading" not in frame and b"removed" in frame
        t.send(b"\x1b[15~")
        t.expect(b"folded")
        t.send(b"\x1b[20~")
        t.expect(b"## Heading")
        t.detach()
        print("stdio RPC, independent turns, steer, interrupt, resume, approval and questions OK",flush=True)
    finally:
        cli("stop","--force")

def helpers():
    for op in ["stt","tts","copy","history"]:
        path=directory/op
        path.symlink_to(root/"tests/helper.py")
        env["ROOST_"+op.upper()]=str(path)
    cli("start")
    try:
        cli("ask","café")
        check(1,"Completed café")
        cli("ask","other")
        check(2,"Completed other")
        roster=json.loads(cli("list","--json"))
        assert roster["provider"]=="codex" and [x["title"] for x in roster["slots"]]==["café","other"]
        assert all(x["thread"] and x["request"]==0 for x in roster["slots"])
        t=Terminal("attach","1")
        t.expect(b"1/2")
        t.send(b"\x1bOQ")
        t.expect(b"Speech finished")
        reply=json.loads((directory/"tts.json").read_text())
        assert reply["text"]=="Completed café 🪶" and reply["id"] and reply["slot"]=="1",reply
        t.send(b"\x1bOR")
        t.expect(b"Dictating")
        t.send(b"\t")
        t.expect(b"2/2")
        t.send(b"\x1bOR")
        t.expect(b"Dictated into slot 1")
        t.send(b"\x1bOR")
        t.expect(b"No microphone available")
        t.send(b"\t")
        t.expect(b"second line")
        assert "second line" not in cli("show","1")
        assert "second line" not in cli("show","2")
        t.send(b"\x06entry 1928\r")
        t.expect(b"Turn t-1928")
        t.send(b"\r")
        t.expect(b"Full message")
        t.send(b"\x19")
        t.expect(b"Copied")
        copied=json.loads((directory/"copy.json").read_text())
        assert copied["id"]=="i-1928" and copied["text"]=="entry 1928 — λ",copied
        t.send(b"\x1b")
        t.expect(b"second line")
        t.send(b"\x06entry\r")
        t.expect(b"1/48+")
        t.send(b"\x1b")
        t.expect(b"second line")
        t.send(b"\x15history one\r")
        t.expect(b"Completed history one")
        t.send(b"history two\r")
        t.expect(b"Completed history two")
        t.send(b"unsent\x12")
        t.expect(b"history two")
        t.send(b"\x12")
        t.expect(b"history one")
        t.send(b"\x14\x14")
        t.expect(b"unsent")
        t.send(b"\x12")
        t.expect(b"history two")
        t.send(b"\r")
        t.expect(b"unsent")
        t.send(b"\x15\x1bOS")
        t.expect(b"Speak new replies")
        t.send(b"automatic\r")
        t.expect(b"Speech finished")
        assert "Completed automatic" in json.loads((directory/"tts.json").read_text())["text"]
        t.detach()
        thread=roster["slots"][0]["thread"]
        archive=directory/".roost/archive"
        archive.mkdir()
        (archive/(thread+".jsonl")).write_text(cli("export","1")+"\n")
        env["ROOST_HISTORY"]=str(root/"plugins/archive")
        assert cli("get","1","i-1928","t-1928")=="entry 1928 — λ"
        (archive/(thread+".jsonl")).write_text('{"thread":"different","text":"wrong thread"}\n')
        assert not cli("search","1","wrong",ok=False)
        print("Speech, cross-slot draft, external history and copy OK",flush=True)
    finally:
        cli("stop","--force")

def bridge():
    env["ROOST_PROVIDER"]=str(root/"plugins/claude")
    env["ROOST_CLAUDE"]=str(root/"tests/fake_claude.py")
    env.pop("ROOST_HISTORY",None)
    cli("start")
    try:
        assert cli("capabilities").startswith("claude  send resume interrupt")
        cli("ask","hold")
        check(1,"interim")
        cli("send","1","steer",ok=False)
        cli("ask","one")
        result=check(2,"Reply to one")
        assert "interim" not in result
        cli("interrupt","1")
        check(1,"Interrupted")
        cli("send","2","two")
        check(2,"Reply to two")
        history=[json.loads(x) for x in cli("export","2").splitlines()]
        assert len({x["thread"] for x in history})==1 and len({x["turn"] for x in history})==2
        assert len(history)==4
        cli("fork","2",ok=False)
        print("External provider and Claude CLI fixture: simultaneous turns, resume, interrupt, history OK",flush=True)
    finally:
        cli("stop","--force")

if __name__=="__main__":
    assert __debug__
    if sys.argv[1:2]==["shell"]:
        import fcntl
        os.setsid()
        fcntl.ioctl(0,termios.TIOCSCTTY,0)
        signal.signal(signal.SIGTTOU,signal.SIG_IGN)
        def acquire():
            os.setpgid(0,0)
            os.tcsetpgrp(0,os.getpgrp())
            signal.signal(signal.SIGTTOU,signal.SIG_DFL)
        initial=termios.tcgetattr(0)
        assert subprocess.run([binary,*sys.argv[2:]],preexec_fn=acquire).returncode==0
        os.tcsetpgrp(0,os.getpgrp())
        print("SHELL READY",flush=True)
        assert os.read(0,64)==b"sentinel\n"
        assert initial==termios.tcgetattr(0)
        print("SHELL DONE",flush=True)
    else:
        directory.mkdir(mode=0o700)
        demo()
        protocol()
        try:
            with ThreadPoolExecutor(max_workers=8) as pool:
                slots=list(pool.map(lambda i:cli("ask",f"batch {i}"),range(8)))
            assert sorted(map(int,slots))==list(range(1,9))
            for i,n in enumerate(slots):
                check(n,f"Completed batch {i}")
            print("Eight simultaneous cold launches share a host OK")
        finally:
            cli("stop","--force")
        helpers()
        bridge()
        shutil.rmtree(directory)
