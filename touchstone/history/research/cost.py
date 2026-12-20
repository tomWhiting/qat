"""Run from touchstone/. Seed real Git histories outside the measured process."""
import hashlib
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import sys
import time
import uuid

target = Path(__file__).resolve().parents[2] / "target"
binary = target / "release/examples/cost"
env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
env.update(GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_NOSYSTEM="1")
root = target / ("history-cost-" + uuid.uuid4().hex)
repo = root / "repo"


def git(*args, data=None):
    return subprocess.check_output(["git", *args], input=data, cwd=repo, env=env)


def seed(size):
    subprocess.run([binary, "init"], cwd=root, env=env, check=True)
    parent = git("rev-parse", "main").decode().strip()
    stream = bytearray()
    for i in range(size):
        path = f"2026/{1+i//(28*64):02}/{1+i//64%28:02}/00{i//60%60:02}{i%60:02}.md"
        body = "original\n" if i == 0 else f"{i:0255}\n"
        event = (
            f"commit refs/heads/main\nmark :{i+1}\n"
            f"committer Test <test@localhost> {1700000000+i} +0000\n"
            f"data 4\nseed\nfrom {parent}\nM 100644 inline {path}\n"
            f"data {len(body)}\n{body}\n"
            f"reset refs/touchstone/messages/{path}\nfrom :{i+1}\n\n"
        )
        stream.extend(event.encode())
        parent = f":{i+1}"
    git("fast-import", "--quiet", data=stream)
    git("read-tree", "-u", "--reset", "main")
    assert int(git("rev-list", "--count", "main")) == size + 1


def measure(size, mode, wait=0):
    samples = {}
    with subprocess.Popen(
        [binary, mode], cwd=root, env=env, stdout=subprocess.PIPE,
        stdin=subprocess.PIPE, text=True,
    ) as child:
        if mode == "idle":
            assert child.stdout.readline() == "ready\n"
            if wait:
                time.sleep(wait)
            child.stdin.close()
        for line in child.stdout:
            key, us = line.split()
            samples.setdefault(key, []).append(int(us))
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
        assert child.returncode == 0
    if mode != "idle":
        expected = b"original\n" if mode == "off" else f"{4:04095}\n".encode()
        assert git("show", "HEAD:2026/01/01/000000.md") == expected
        assert int(git("rev-list", "--count", "main")) == size + 1 + (5 if mode == "on" else 0)
        assert len(samples["save"]) == 5
    peak = usage.ru_maxrss / (1024 if sys.platform == "darwin" else 1)
    allocated = sum(p.stat().st_blocks * 512 for p in repo.rglob("*") if p.is_file())
    checkout = sum(p.stat().st_size for p in (repo / "2026").rglob("*.md"))
    print(
        size, mode, f"wait {wait} voluntary {usage.ru_nvcsw} peak KiB {peak:.0f}",
        f"CPU ms {1000*(usage.ru_utime+usage.ru_stime):.1f}",
        "allocated", allocated, "checkout", checkout,
        {k: (min(v), statistics.median(v), max(v)) for k, v in samples.items()},
        flush=True,
    )


print(shutil.which("git"), platform.platform(), hashlib.sha256(binary.read_bytes()).hexdigest())
root.mkdir()
try:
    for size in (16, 2048):
        for mode in (("off", "on") if size == 16 else ("on", "off")):
            seed(size)
            measure(size, mode)
            if mode == "on":
                measure(size, "idle")
                measure(size, "idle", 1)
            shutil.rmtree(repo)
finally:
    shutil.rmtree(root)
