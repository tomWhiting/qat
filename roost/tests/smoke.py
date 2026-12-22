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
binary=Path(os.environ.get("ROOST_TEST_BINARY",root/"target/release/roost")).resolve()
directory=root/"target"/f"smoke-{os.getpid()}"

env={k:v for k,v in os.environ.items() if not k.startswith("ROOST_")}
# The original screen fixtures exercise classic labels and fixed click coordinates.
# tools.default_layout removes this override to drive a normal launch alongside it.
env["ROOST_LAYOUT"] = "classic"
env.update(TOUCHSTONE_HOME=str(directory/".touchstone"),ROOST_DEVICE_DIR="",ROOST_CODEX=str(root/"tests/fake_codex.py"),TERM="xterm-256color")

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

def wait_for_daemon(registry):
    # The last host can acknowledge stop before the supervisor has closed
    # its socket. Deleting daemon.start in that window races its final lock.
    deadline = time.monotonic() + 4
    while (registry/"daemon.sock").exists():
        assert time.monotonic() < deadline, "daemon retained after last stop"
        time.sleep(.01)


class Terminal:
    def __init__(self,*args):
        self.m,self.s=os.openpty()
        termios.tcsetwinsize(self.s,(22,96))
        # Keep the controlling session alive until the shell has checked
        # restoration. Darwin revokes the slave when its session leader exits.
        self.p=subprocess.Popen([sys.executable,"-IB",__file__,"shell",*args],cwd=directory,env={**env,"ROOST_TEST_BINARY":str(binary)},stdin=self.s,stdout=self.s,stderr=self.s)
        self.output=b""
    def expect(self,needle,*,plain=False):
        import re
        chunk=b""
        end=time.monotonic()+5
        while needle not in (re.sub(rb"\x1b\[[0-9;]*m",b"",chunk) if plain else chunk):
            if self.p.poll() is not None or not select.select([self.m],[],[],max(0,end-time.monotonic()))[0]:
                raise AssertionError((needle,self.p.poll(),self.output[-1200:]))
            chunk+=os.read(self.m,65536)
            self.output=chunk[-1500:]
        return chunk
    def send(self,keys):
        assert os.write(self.m,keys)==len(keys)
    def mouse(self,col,row,button=0,release=True):
        prefix=f"\x1b[<{button};{col};{row}".encode()
        self.send(prefix+b"M"+(prefix+b"m" if release and button<64 else b""))
    def detach(self,click=None,key=b"\x04"):
        if click is None: self.send(key)
        else: self.mouse(*click)
        assert b"\x1b[?1049l" in self.expect(b"SHELL READY")
        self.send(b"sentinel\n")
        self.expect(b"SHELL DONE")
        assert self.p.wait(timeout=3)==0
        os.close(self.s);os.close(self.m)

def welcome():
    """A bare launch needs neither a provider nor a working model installation."""
    env["ROOST_TOUCHSTONE"]=str(directory/"missing-ts")
    try:
        # A direct launch must reach provider startup even with no host.
        cold=directory/"cold"
        cold.mkdir()
        failed=subprocess.run([binary,"touchstone"],cwd=cold,env=env,capture_output=True,timeout=10)
        assert failed.returncode and b"Build touchstone-tools" in failed.stderr, failed
        t=Terminal()
        frame=t.expect("╯".encode())
        for name in (b"Claude",b"Codex",b"Longhand"):
            assert b"New "+name+b" session" in frame
        t.send(b"by id\r")
        t.expect(b"Paste or type the saved session ID")
        t.send(b"\x1b")
        t.expect(b"New Longhand session")
        t.detach(key=b"\x1b")
        assert not (directory/".roost").exists()
        t=Terminal()
        t.expect(b"New Longhand session")
        t.send(b"touch\r")
        t.expect(b"Build touchstone-tools")
        t.send(b"\x15")
        t.expect(b"New Claude session")
        # A failed start leaves a project directory. Reopening must still offer a choice.
        t.detach()
        t=Terminal()
        # Locate the launch row; a hard-coded row can open a different provider.
        import re
        frame=t.expect(b"New Longhand session")
        rows=re.findall(rb"\x1b\[(\d+);1H",frame.split(b"New Longhand session")[0])
        t.mouse(15,int(rows[-1]))
        t.expect(b"Build touchstone-tools")
        t.detach(key=b"\x1b")
    finally:
        del env["ROOST_TOUCHSTONE"]

def demo():
    cli("--demo","start","60")
    try:
        listing=cli("--demo","list")
        assert listing.count("working")==60
        a=Terminal("--demo","attach","1")
        a.expect(b"60 active")
        a.mouse(4,1)
        a.expect(b"21  working")
        a.mouse(4,8,65)
        a.expect(b"24  working")
        a.mouse(4,2)
        a.expect(b"4/60")
        a.send(b"/go 1\r")
        a.expect(b"1/60")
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
        # Plain roost should rejoin this project without allocating a third slot.
        a=Terminal()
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
        a.send(b"vscode")
        a.expect(b"No matches on this page")
        a.send(b"\t")
        a.expect("all projects · 1    › vscode".encode())
        a.send(b"xyz")
        a.expect(b"No matches on this page")
        a.send(b"\x15project vscode")
        a.expect(b"other-8")
        a.send(b"\x15Rare\x06")
        a.expect(b"Rare title")
        a.send(b"\x12")
        a.expect(b"Saved work")
        a.send(b"\x0e")
        a.expect(b"Rare title")
        a.send(b"\x12")
        a.expect(b"Saved work")
        a.send(b"\r")
        a.expect(b"Recovered work")
        a.detach()
        check(3,"Recovered work")
        cli("resume","saved-7",ok=False)
        a=Terminal("open","saved-7")
        a.expect(b"Recovered work")
        a.detach()
        assert len(json.loads(cli("list","--json"))["slots"])==3
        old=[json.loads(row) for row in cli("events","3","--once").splitlines()]
        assert next(row for row in old if row.get("id")=="old")["observed"]==1735689600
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
                t.expect(b"Type the reply directly")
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
        closed="▸ agent".encode()
        assert b"## Heading" not in frame and b"removed" not in frame and closed in frame
        assert b"Edit  note" in frame and b"folded" not in frame
        t.send(b"\x1b[15~")
        t.expect(b"removed")
        t.send(b"\x1b[15~")
        t.expect(closed)
        t.send(b"\x1b[20~")
        t.expect(b"## Heading")
        t.detach()
        print("stdio RPC, independent turns, steer, interrupt, resume, approval and questions OK",flush=True)
    finally:
        cli("stop","--force")

def mouse():
    env["ROOST_BOTTOM"]="keys"
    cli("start")
    try:
        for i,name in enumerate(["Planner","Reviewer","Engineer"],1):
            cli("ask",name)
            check(i,"Completed "+name)
            cli("name",str(i),name)
        t=Terminal("attach","1")
        t.expect(b"Message Planner")
        t.mouse(6,1)
        t.expect(b"Conversations")
        t.mouse(6,3)
        t.expect(b"Message Reviewer")
        t.mouse(4,5)
        assert b"Kind     agent" in t.expect(b"Esc back")
        t.mouse(21,22)
        t.expect(b"Message Reviewer")
        t.mouse(5,3,2)
        assert b"Kind     you" in t.expect(b"Esc back")
        t.mouse(3,3,2)
        t.expect(b"Message Reviewer")
        t.send("a青bc".encode())
        t.expect("a青bc".encode())
        t.mouse(7,20)
        t.send(b"X")
        t.expect("a青Xbc".encode(),plain=True)
        t.send(b"\x05\x0fsecond")
        t.expect(b"second")
        t.mouse(5,19)
        t.send(b"Y")
        t.expect(b"aY",plain=True)
        t.mouse(80,19)
        t.send(b"!")
        t.expect("Xbc!".encode())
        t.send(b"\x15")
        t.mouse(6,22)
        t.expect(b"Conversations")
        t.send(b"Eng")
        t.expect(b"Eng")
        t.mouse(4,2)
        t.expect(b"Message Engineer")
        t.mouse(48,22)
        t.expect(b"Message Planner")
        t.mouse(54,20,release=False)
        t.send(b"\x1b[<0;6;20mright")
        t.expect(b"right")
        t.mouse(4,8,64)
        t.send(b"-pane")
        t.expect(b"right-pane")
        t.mouse(55,20)
        t.send(b"!")
        t.expect(b"ri!ght-pane",plain=True)
        t.mouse(5,20)
        t.send(b"left")
        t.expect(b"left")
        t.send(b"\x1b[17~")
        t.expect(b"ri!ght-pane",plain=True)
        t.mouse(5,20)
        t.send(b"Q")
        t.expect(b"rQi!ght-pane",plain=True)
        t.send(b"\x15")
        t.mouse(5,10)
        t.send(b"\x15\x1b[17~")
        t.expect(b"Message Engineer")
        t.send(b"\x1b[19~")
        t.expect(b"Native selection")
        t.mouse(2,1)
        t.send(b"active")
        t.expect(b"active")
        t.send(b"\x1b[19~")
        t.expect(b"Mouse captured")
        t.mouse(60,22)
        t.expect(b"Unsaved drafts")
        t.mouse(60,22)
        t.send(b"-still")
        t.expect(b"active-still")
        t.send(b"\x15")
        t.expect(b"\x1b[20;4H\x1b[?25h")
        # Releasing off the button cancels the detach.
        t.mouse(60,22,release=False)
        t.send(b"\x1b[<0;3;10mstill-attached")
        t.expect(b"still-attached")
        t.send(b"\x15")
        t.expect(b"\x1b[20;4H\x1b[?25h")
        t.detach(click=(60,22))
        env.pop("ROOST_BOTTOM")
        assert "right-pane" not in cli("show","1")
        print("Mouse picker, details, Unicode draft editing, split routing and native selection OK",flush=True)
    finally:
        cli("stop","--force")

def attention():
    cli("start")
    try:
        for i,name in enumerate(["Here","Review","Build","Check"],1):
            cli("ask",name)
            check(i,"Completed "+name)
            cli("name",str(i),name)
        t=Terminal("attach","1")
        assert b" new" not in t.expect(b"Message Here")
        cli("send","2","again")
        check(2,"Completed again")
        t.expect(b"1 new")
        cli("send","3","fail")
        check(3,"Fixture failure")
        t.expect(b"1 failed")
        cli("send","4","question")
        check(4,"/answer ")
        t.expect(b"1 waiting")
        t.mouse(2,1)
        header=t.expect(b"Tab attention").split(b"Tab attention")[0]
        prefix=header[header.rindex(b"  Conversations"):].decode()
        assert "codex" in prefix
        t.mouse(len(prefix)+1,1)
        listing=t.expect(b"Check")
        assert b"Attention" in listing and b"Here" not in listing
        assert b"Review" in listing and b"Build" in listing
        # A newly finished earlier slot must not move the highlighted row.
        cli("send","1","background")
        check(1,"Completed background")
        cli("name","3","Changed")
        t.expect(b"Changed")
        t.send(b"\r")
        t.expect(b"Message Review")
        t.send(b"\x10\t")
        listing=t.expect(b"Check")
        assert b"Review" not in listing and b"Changed" in listing and b"Here" in listing
        t.send(b"\x10")
        t.expect(b"Message Review")
        t.detach()
        print("Quiet initial roster, new replies, failures and pending requests in attention filter OK",flush=True)
    finally:
        cli("stop","--force")

def blocks():
    cli("start")
    try:
        cli("ask","blocks")
        source=check(1,"Finished")
        assert "flowchart TD" in source and "| **Build** |" in source
        t=Terminal("attach","1")
        frame=t.expect(b"Message agent")
        for marker in ("┼","Build","╭─ rust","check","yes","no","▼","Ship","Revise"):
            assert marker.encode() in frame,(marker,frame)
        assert b"flowchart TD" not in frame and b"\x60\x60\x60rust" not in frame
        t.send(b"\x1b[20~")
        raw=t.expect(b"Plain text")
        assert b"flowchart TD" in raw and b"| **Build** |" in raw and b"\x60\x60\x60rust" in raw
        t.send(b"\x1b[20~")
        assert "▼".encode() in t.expect(b"Rich text")
        t.detach()
        env["ROOST_MERMAID"]="source"
        try:
            t=Terminal("attach","1")
            raw=t.expect(b"Message agent")
            assert b"flowchart TD" in raw and "▼".encode() not in raw and "╭─ rust".encode() in raw
            t.detach()
        finally:
            env.pop("ROOST_MERMAID")
        print("Table, code, flowchart and raw source in the same message OK",flush=True)
    finally:
        cli("stop","--force")

def switchback():
    cli("start")
    try:
        for text,name in [("deep","Planner"),("two","Critic")]:
            n=cli("ask",text)
            check(n,"End of trace" if text=="deep" else "Completed two")
            cli("name",n,name)
        t=Terminal("attach","1")
        t.expect(b"Message Planner")
        t.send(b"\x1b[<0;4;5M")
        t.expect(b"trace row 000")
        t.send(b"\x1b[6~")
        page=t.expect(b"Reading history")
        import re
        marker=re.search(rb"trace row \d+",page).group()
        t.send(b"draft A\t")
        t.expect(b"Message Critic")
        t.send(b"draft B\t")
        returned=t.expect(b"draft A")
        assert marker in returned and b"draft B" not in returned,returned
        t.send(b"\x0c")
        assert b"Item     trace" in t.expect(b"Esc back")
        t.send(b"\x0c")
        t.expect(b"draft A")
        t.send(b"\x10")
        picker=t.expect(b"Critic")
        assert b"draft" in picker
        t.send(b"\x10\x1d")
        t.expect(b"draft B")
        t.send(b"\x15\x1d")
        t.expect(b"draft A")
        t.send(b"\x15\x1d")
        t.expect(b"Message Critic")
        cli("send","1","flood")
        check(1,"After flood")
        assert "trace row" not in cli("show","1")
        t.send(b"\x1d")
        t.expect(b"After flood")
        t.send(b"\x0c")
        t.expect(b"Selection expired")
        t.send(b"\x1b")
        t.expect(b"older entries evicted")
        t.send(b"\x0c")
        assert b"Kind     agent" in t.expect(b"Esc back")
        t.send(b"\x0c")
        t.expect(b"Message Planner")
        t.detach()
        print("Expanded 240-row tool, reading position, selection and both drafts survived switching OK",flush=True)
    finally:
        cli("stop","--force")

def waiting():
    cli("start")
    try:
        cli("ask","first")
        check(1,"Completed first")
        cli("ask","second")
        check(2,"Completed second")
        t=Terminal("attach","2")
        t.expect(b"2/2")
        t.send(b"unsent draft\t")
        t.expect(b"1/2")
        cli("send","2","question")
        token=check(2,"/answer ").split("/answer ")[1].split()[0]
        t.expect(b"1 waiting")
        t.send(b"\x07")
        panel=t.expect(b"Esc cancel reply")
        assert b"unsent draft" not in panel and b"Which colour?" in panel
        t.send(b"/answer "+token.encode()+b" ochre\r")
        t.expect(b"Result ochre")
        t.send(b"!")
        t.expect(b"unsent draft!")
        t.send(b"\x1d")
        t.expect(b"1/2")
        cli("send","2","review")
        token=check(2,"/allow ").split("/allow ")[1].split()[0]
        t.expect(b"1 waiting")
        t.send(b"\x07")
        t.expect(b"Esc cancel reply")
        t.send(b"/allow "+token.encode())
        t.expect(b"/allow "+token.encode())
        cli("reply","2","deny",token)
        t.expect(b"Result decline")
        t.send(b"\r")
        t.expect(b"Request closed")
        t.send(b"\x1b")
        t.expect(b"unsent draft!")
        t.send(b"\x15")
        t.detach()
        body=cli("show","2")
        assert "unsent draft" not in body and "Completed /allow" not in body
        print("Pending question separate from draft, stale reply rejected, draft restored OK",flush=True)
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
        # Restoring the scratch prompt happens at submission, not completion.
        # Wait for the recalled turn before enabling auto-read for the next one.
        deadline=time.monotonic()+4
        while cli("show","1").count("Completed history two")!=2 or json.loads(cli("list","--json"))["slots"][0]["state"]!="ready":
            assert time.monotonic()<deadline
        cli("name","1","Auto-ready")
        t.expect(b"Message Auto-ready")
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

def identity():
    (directory/"status").symlink_to(root/"tests/helper.py")
    env.update(ROOST_USER="Sam",ROOST_STATUS=str(directory/"status"))
    cli("start")
    try:
        for i,name in enumerate(["Han Solo","Chewie"],1):
            cli("ask","tables")
            check(i,"Done with catalogue")
            cli("name",str(i),name)
        t=Terminal("attach","1")
        frame=t.expect(b"Custom 1 Han Solo Sam")
        assert b"Message Han Solo" in frame and b"Plum" not in frame
        assert b"catalogue / list" in frame and "▸ Han Solo".encode() in frame and b"folded" not in frame
        assert frame.count(b"\x1b[2J")==1 and b"hidden second line" not in frame
        import re
        assert re.search(rb"Sam  \d\d:\d\d",frame) and re.search(rb"Han Solo  \d\d:\d\d",frame),frame
        t.send(b"\x0c")
        details=t.expect(b"Esc back")
        assert b"Thread   room-" in details and b"Item     a" in details
        t.send(b"\x0c")
        t.expect(b"Message Han Solo")
        t.send(b"\x1b[<0;4;5M")
        table=t.expect(b"Plum")
        assert "┼".encode() in table and "│".encode() in table
        t.send(b"\x0c")
        assert b"Item     lookup" in t.expect(b"Esc back")
        t.send(b"\x0c")
        t.expect(b"Message Han Solo")
        t.send(b"\x1b[<0;4;5M")
        t.expect("▸ Han Solo".encode())
        t.send(b"/me Alex\r")
        t.expect(b"Custom 1 Han Solo Alex")
        t.send(b"precious draft")
        t.expect(b"precious draft")
        t.send(b"\t")
        switched=t.expect(b"Custom 2 Chewie Alex")
        assert b"Message Chewie" in switched and b"precious draft" not in switched
        t.send(b"\t")
        t.expect(b"Custom 1 Han Solo Alex")
        t.send(b"\x15")
        t.detach()
        calls=[json.loads(x) for x in (directory/"status.jsonl").read_text().splitlines()]
        assert len(calls)==4,calls
        assert [x["slot"] for x in calls]==[1,1,2,1]
        assert "Plum" in cli("show","1")
        cli("save")
        cli("stop")
        cli("start")
        cli("restore")
        saved=json.loads(cli("list","--json"))["slots"]
        assert [s["agent"] for s in saved]==["Han Solo","Chewie"]
        check(1,"Recovered work")
        env["ROOST_HOLD_FIRST"]="1"
        t=Terminal("attach","1")
        t.expect(b"Message Han Solo")
        # Hold the old helper while the new recipient is on screen.
        end=time.monotonic()+2
        while not (directory/"pending").exists():
            assert time.monotonic()<end
            time.sleep(.005)
        t.send(b"	")
        t.expect(b"Message Chewie")
        (directory/"release").touch()
        switched=t.expect(b"Custom 2 Chewie Sam")
        assert b"Custom 1" not in switched
        t.detach()
        env.pop("ROOST_HOLD_FIRST")
        print("Names, clocks, details, compact tools, MCP table, status and slot identity OK",flush=True)
    finally:
        cli("stop","--force")
        env.pop("ROOST_STATUS")
        env.pop("ROOST_USER")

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
        welcome()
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
        mouse()
        attention()
        blocks()
        switchback()
        waiting()
        identity()
        helpers()
        bridge()
        subprocess.run([sys.executable,"-IB",root/"tests/interactions.py"],check=True)
        subprocess.run([sys.executable,"-IB",root/"tests/palette.py"],check=True)
        subprocess.run([sys.executable,"-IB",root/"tests/sessions.py"],check=True)
        subprocess.run([sys.executable,"-IB",root/"tests/device.py"],check=True)
        shutil.rmtree(directory)
