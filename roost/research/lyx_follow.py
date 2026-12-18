"""Sample the release host and one provider watching 60 synthetic local files."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tests"))
from smoke import cli, check, directory, env

def record(i, text):
    with (directory/f"{i}.jsonl").open("a") as out:
        print(json.dumps(dict(sessionId=str(i),type="assistant",message=dict(content=text))),file=out)

def run():
    env.update(LYX_HOME=str(directory), ROOST_CODEX="/nonexistent")
    (directory/"sessions").mkdir()
    for i in range(1,61):
        record(i,f"start-{i}")
        (directory/"sessions"/f"reader{i}.json").write_text(json.dumps(
            dict(session=str(i),record=str(directory/f"{i}.jsonl"))))
        assert cli("lyx",f"reader{i}","--headless")==str(i)
    check(60,"start-60")
    host=cli("start").split()[1]
    children=subprocess.check_output(["pgrep","-P",host],text=True).split()
    assert len(children)==1
    def sample():
        print(subprocess.check_output(["ps","-o","pid=,rss=,time=,comm=","-p",host+","+children[0]],text=True).strip())
    print("Host and observer PID, RSS KiB, CPU time and command")
    sample()
    time.sleep(5)  # measured quiet interval, not a readiness condition
    sample()
    start=time.monotonic()
    for i in range(1,61):
        record(i,f"end-{i}")
    for i in range(60,0,-1):
        rows=check(i,f"end-{i}")
        assert rows.splitlines()[-1]==f"agent  end-{i}" and rows.count("agent  ")==2
    print("60 appends and public CLI checks in ms",round((time.monotonic()-start)*1000))
    sample()

if __name__=="__main__":
    directory.mkdir(mode=0o700)
    try:run()
    finally:
        if (directory/".roost/host.sock").exists():cli("stop")
        shutil.rmtree(directory)
