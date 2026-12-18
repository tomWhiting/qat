"""Optional Rust adapters exercised through Roost and private stdio peers."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

sys.path.insert(0,str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, cli, check, directory, env, root

def kks():
    helper=binary.with_name("roost-kks")
    env.update(ROOST_STT=str(helper),ROOST_KKS_WORKER=str(root/"tests/kks_worker.py"),
               KKS_DICTATION="remote",KKS_VOICE_CHANNELS="all",KKS_CONSENTED_VOICES="should not pass")
    for mode in ("ok","missing","large","pcm","exit","malformed","error"):
        p=subprocess.run([helper],input=b"\n",capture_output=True,timeout=4,cwd=directory,
            env=dict(env,FIXTURE=mode,ROOST_STT_STREAM="1",ROOST_KKS_BACKEND="remote",KKS_VOICE_TUNNEL_PORT="47443"))
        preview="green café\0".encode()
        assert p.stdout==preview+("Green café on Tuesday".encode() if mode=="ok" else b""),(mode,p)
        assert (p.returncode==0)==(mode=="ok")
        if mode=="error":assert b"listener refused" in p.stderr
    (directory/"copy").symlink_to(root/"tests/helper.py")
    env["ROOST_COPY"]=str(directory/"copy")
    cli("start")
    try:
        cli("ask","seed")
        check(1,"Completed seed")
        t=Terminal("attach","1")
        t.expect(b"1/1")
        t.send(b"\x17d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\x01"+b"\x1b[1;2C"*5+b"blue")
        t.expect("blue café".encode(),plain=True)
        t.send(b"\x17d")
        t.expect(b"Dictated into slot 1")
        t.send(b"\x17e\x19")
        t.expect(b"Copied")
        assert json.loads((directory/"copy.json").read_text())["text"]=="blue café on Tuesday"
        assert "Tuesday" not in cli("show","1")
        t.send(b"\x15\x17d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\x1b")
        t.expect(b"Dictation cancelled")
        t.detach()
        deadline=time.monotonic()+2
        while not (directory/"released").exists():
            assert time.monotonic()<deadline,"worker missed EOF"
            time.sleep(.01)
    finally:
        cli("stop","--force")
    print("KKS local and remote text protocol, edited PTY draft, no send, failure and release OK",flush=True)

def claude():
    env.update(ROOST_PROVIDER=str(binary.with_name("roost-claude")),
               ROOST_CLAUDE=str(root/"tests/claude_stream.py"))
    cli("start")
    try:
        cli("ask","hold")
        check(1,"in flight")
        cli("ask","one")
        first=check(2,"Reply one")
        assert all(x in first for x in ["First block","Last block","Read","Contents of book","resumed=False"]),first
        assert "in flight" not in first and "duplicate" not in first and "unwanted-binary" not in first and "wrong slot" not in first
        pid=re.search(r"pid=(\d+)",first)[1]
        cli("queue","2","two")
        assert check(2,"Reply two").count("pid="+pid+" resumed=False")==2
        cli("interrupt","1")
        check(1,"Interrupted")
        cli("send","1","again")
        assert "resumed=True" in check(1,"Reply again")
        for prompt,expected in (("bad","Invalid Claude"),("exit","before result"),("mismatch","session changed"),("denied","fixture refusal"),("control","unsupported interactive"),("oversize","Invalid Claude output frame")):
            n=cli("ask",prompt)
            assert "wrong slot" not in check(n,expected)
        cli("send","2","three")
        check(2,"Reply three")
        history=[json.loads(x) for x in cli("export","2").splitlines()]
        assert len({x["thread"] for x in history})==1 and len({x["turn"] for x in history})==3
        saved=history[0]["thread"]
    finally:
        cli("stop","--force")
    env["ROOST_CLAUDE_IDLE_SECS"]="0"
    cli("start")
    try:
        n=cli("resume",saved)
        cli("send",n,"continued")
        result=check(n,"Reply continued")
        assert "resumed=True" in result
        cli("queue",n,"after expiry")
        again=check(n,"Reply after expiry")
        assert len(set(re.findall(r"pid=(\d+)",again)))==2 and again.count("resumed=True")==2
        for reason in ("background","subagent","ambiguous"):
            n=cli("ask",reason)
            first=check(n,"Reply "+reason)
            pid=re.search(r"pid=(\d+)",first)[1]
            cli("queue",n,"finish background")
            same=check(n,"Reply finish background")
            assert same.count("pid="+pid+" resumed=False")==2,same
            # The final empty snapshot arrives after the turn. Wait for
            # the adapter to close this worker before asking it to resume.
            deadline=time.monotonic()+3
            while True:
                try: os.kill(int(pid),0)
                except ProcessLookupError: break
                assert time.monotonic()<deadline,"worker did not expire"
                time.sleep(.01)
            cli("send",n,"after tasks")
            assert "Reply after tasks pid="+pid+" " not in check(n,"Reply after tasks")
    finally:
        cli("stop","--force")
    env["ROOST_PROVIDER"]=str(root/"plugins/claude")
    cli("start")
    try:
        result=check(cli("ask","legacy"),"Reply legacy")
        assert all(x in result for x in ("First block","Last block","Read"))
        assert "in flight" not in result
    finally:
        cli("stop","--force")
    print("Claude independent streams, multiple blocks, tools, reuse, interrupt, isolation and cold resume OK")

if __name__=="__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    for test in (kks,claude):
        if len(sys.argv)==1 or test.__name__ in sys.argv[1:]:
            test()
    shutil.rmtree(directory)
