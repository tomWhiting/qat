#!/usr/bin/env python3
"""Small storage probes. Compare barriers, never treat progress alone as an acknowledgement."""
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import time
import uuid

root = Path(__file__).resolve().parents[2]/"target"/("publish-"+uuid.uuid4().hex)
root.mkdir(mode=0o700)
env=dict(PATH=os.defpath,HOME=str(root),GIT_CONFIG_NOSYSTEM="1")
def git(*args):
    return subprocess.check_output(["git","-c","core.fsync=all",*args],cwd=root,env=env)

def commit(n, data):
    return (f"commit refs/heads/capture\nmark :{n}\ncommitter Test <test@localhost> 1700000000 +0000\ndata 4\ntest\n"
            f"M 100644 inline {n}.md\ndata {len(data)}\n").encode()+data+b"\n\ncheckpoint\nprogress saved\n"

def timing(label, samples):
    print(label,"min/median/max ms",*[round(t/1e6,3) for t in (min(samples),statistics.median(samples),max(samples))])

try:
    git("init","--bare","-q")
    data=b"a"*4096
    with subprocess.Popen(["git","-c","core.fsync=all","fast-import","--quiet","--done","--depth=0"],
                          cwd=root,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE) as p:
        samples=[]
        for n in range(1,10):
            t=time.monotonic_ns()
            p.stdin.write(commit(n,data))
            p.stdin.flush()
            assert p.stdout.readline()==b"progress saved\n"
            samples.append(time.monotonic_ns()-t)
            assert git("show",f"capture:{n}.md")==data
        timing("checkpoint",samples)
        p.stdin.write(b"done\n")
        p.stdin.close()
        assert p.wait()==0
    print("packs",len(list((root/"objects/pack").glob("*.pack"))))
    for label in ["sync","publish"]:
        samples=[]
        with open(root/"append","xb" if label=="sync" else "ab",buffering=0) as f:
            for n in range(9):
                t=time.monotonic_ns()
                if label=="sync":
                    f.write(data)
                    os.fsync(f.fileno())
                else:
                    with open(root/"next","xb",buffering=0) as out:
                        out.write(data)
                        os.fsync(out.fileno())
                    (root/"next").rename(root/f"event-{n}")
                    fd=os.open(root,os.O_RDONLY)
                    try:os.fsync(fd)
                    finally:os.close(fd)
                samples.append(time.monotonic_ns()-t)
        timing(label,samples)
finally:
    shutil.rmtree(root)
