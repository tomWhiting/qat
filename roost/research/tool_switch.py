"""Measure switching near the host's recent-text limit with a scripted stdio peer."""
import json
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import time
sys.path.insert(0,str(Path(__file__).resolve().parent))
from roost_rss import visible_rss

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tests"))
import smoke

assert __debug__
slots = 60
home = smoke.directory
home.mkdir(mode=0o700)
host = subprocess.Popen([smoke.binary,"serve"],cwd=home,env=smoke.env,
                        stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL)

try:
    end=time.monotonic()+10
    while not (home/".roost/host.sock").exists():
        assert time.monotonic()<end and host.poll() is None
        time.sleep(.01)
    for n in range(1,slots+1):
        assert smoke.cli("ask","flood")==str(n)
    for n in range(1,slots+1):
        body=smoke.check(n,f"After flood [{n}]")
        assert body.count("\n\ncommand  ")==8 and body.count("z"*30000)==8
        assert "[older items evicted]" in body
    t=smoke.Terminal("attach","1")
    initial=t.expect(b"After flood [1]")
    # Closed calls draw none of their output. Releases before grouped
    # activity labelled each one. Later releases show one row for the turn.
    assert b"z"*40 not in initial
    assert b"batch 15" in initial or "8 tools · 8 Shell".encode() in initial
    print("Attached KiB",visible_rss(host.pid,t.p.pid),flush=True)
    for lap in range(2):
        times=[]
        for n in [*range(2,slots+1),1]:
            start=time.perf_counter()
            t.send(b"\t")
            frame=t.expect(f"After flood [{n}]".encode())
            times.append(round((time.perf_counter()-start)*1000,3))
            assert b"z"*40 not in frame
        print(json.dumps(dict(lap=lap+1,KiB=visible_rss(host.pid,t.p.pid),
                              median_ms=round(statistics.median(times),3),max_ms=max(times))),flush=True)
    t.detach()
finally:
    if host.poll() is None:
        if (home/".roost/host.sock").exists():
            smoke.cli("stop","--force")
        else:
            host.terminate()
        host.wait(timeout=5)
assert host.returncode==0
shutil.rmtree(home)
