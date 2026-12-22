"""Independent projects and providers, one private daemon and two attached panes."""
from concurrent.futures import ThreadPoolExecutor
import time
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import wait_for_daemon, Terminal, binary, check, cli, directory, env, root


def cold_launch():
    projects = [directory / "first", directory / "second"]
    for cwd in projects:
        cwd.mkdir()
    lanes = [(cwd, provider) for cwd in projects for provider in ("codex", "claude")]
    registry = directory / "devices"
    profile = dict(env, HOME=str(directory), ROOST_DEVICE_DIR=str(registry),
                   ROOST_CLAUDE=str(root/"tests/claude_stream.py"))
    def run(pair, *args, ok=True, **extra):
        cwd, provider = pair
        p = subprocess.run([binary, "--provider", provider, *args], cwd=cwd,
                           env=dict(profile, **extra), capture_output=True, text=True, timeout=12)
        assert (p.returncode == 0) == ok, (args, p.stdout, p.stderr)
        return (p.stdout if ok else p.stderr).strip()
    def wait(pair, *args, until, **extra):
        deadline = time.monotonic() + 4
        while not until(value := run(pair, *args, **extra)):
            assert time.monotonic() < deadline, value
            time.sleep(.01)
        return value
    gone = directory / "gone"
    gone.write_text("""#!/bin/sh
read init
echo '{"id":0,"result":{}}'
read ready
""")
    gone.chmod(0o700)
    stalled = socket.socket(socket.AF_UNIX)
    deep = directory / ("deep-project-" * 9)
    deep.mkdir()
    try:
        unsafe = directory / "redirected"
        registry.mkdir(mode=0o700)
        unsafe.symlink_to(registry)
        run(lanes[0],"start",ok=False,ROOST_DEVICE_DIR=str(unsafe))
        assert not list(registry.iterdir())
        with ThreadPoolExecutor(max_workers=len(lanes)) as pool:
            snapshots = list(pool.map(lambda pair: json.loads(run(pair,"start","--json")), lanes))
        assert len({s["pid"] for s in snapshots}) == 1, snapshots
        assert len({s["stamp"] for s in snapshots}) == len(lanes)
        assert (registry / "daemon.sock").is_socket()
        assert not (registry.stat().st_mode & 0o077)
        # Partial admissions never obstruct live work or a new launch.
        stalled.settimeout(4)
        # Keep the checkout prefix out of the bounded Unix socket address.
        stalled.connect(os.path.relpath(registry/"daemon.sock"))
        assert stalled.recv(4,socket.MSG_WAITALL)==b"\0\0\0\x0e"
        assert stalled.recv(14,socket.MSG_WAITALL)==b"roost-device/1"
        stalled.sendall(b"\0")
        deep_id = json.loads(run((deep,"codex"),"start","--json"))["pid"]
        assert deep_id != snapshots[0]["pid"]
        assert json.loads(run((deep,"codex"),"sessions"))["rows"][0]["cwd"]==str(deep)
        run((deep,"codex"),"stop")
        for pair in lanes[::2]:
            cwd = pair[0]
            page = json.loads(run(pair, "sessions"))
            assert page["rows"][0]["cwd"] == str(cwd), page
            assert run(pair, "ask", cwd.name) == "1"
            wait(pair,"show","1",until=lambda s: "Completed " + cwd.name in s)
            run(pair,"save")
            assert (cwd / ".roost/workspace-codex.jsonl").is_file()
        assert "identity" in run(lanes[0], "new", ok=False, ROOST_CODEX_CONTEXT="minimal")
        assert "identity" in run(lanes[1], "new", ok=False, ROOST_CLAUDE_CONTEXT="minimal")
        assert "identity" in run(lanes[0], "ask", "wrong account", ok=False, CODEX_HOME=str(directory/"other"))
        assert "identity" in run(lanes[1], "ask", "wrong account", ok=False, CLAUDE_CONFIG_DIR=str(directory/"other"))
        wrong = dict(profile, CODEX_HOME=str(directory/"other"))
        address = snapshots[0]
        pin = [binary,"--pin", Path(address["path"]).name,address["stamp"],"list","--json"]
        refused = subprocess.run(pin,cwd=projects[0],env=wrong,capture_output=True,timeout=10)
        assert refused.returncode and b"identity" in refused.stderr, refused
        visible = json.loads(subprocess.check_output([binary,"device"],cwd=projects[0],env=wrong,timeout=10))
        assert [h["provider"] for h in visible["hosts"]] == ["claude","claude"], visible
        assert len(json.loads(run(lanes[0],"list","--json"))["slots"]) == 1
        assert not json.loads(run(lanes[1],"list","--json"))["slots"]
        run(lanes[0],"stop","--force")
        assert "Completed second" in run(lanes[2],"show","1")
        run(lanes[0],"start",ok=False,ROOST_CODEX=str(directory/"missing"))
        assert json.loads(run(lanes[-1],"start","--json"))["pid"] == snapshots[0]["pid"]
        # Disconnect an initialized runtime during another project's approval.
        other = lanes[2]
        run(other,"send","1","review")
        request = wait(other,"show","1",until=lambda s: "/deny " in s).split("/deny ")[1].split()[0]
        run(other,"stop",ok=False)
        run(lanes[0],"start",ROOST_CODEX=str(gone))
        wait(lanes[0],"list","--json",ROOST_CODEX=str(gone),until=lambda s: json.loads(s)["offline"])
        run(other,"reply","1","deny",request)
        wait(other,"show","1",until=lambda s: "Result decline" in s)
        run(other,"send","1","more")
        wait(other,"show","1",until=lambda s: "Completed more" in s)
        # An existing independent listener keeps its work and socket.
        legacy = directory / "legacy"
        legacy.mkdir()
        pair = (legacy,"codex")
        with subprocess.Popen([binary,"serve"],cwd=legacy,env=profile) as host:
            try:
                deadline = time.monotonic() + 4
                while not (legacy/".roost/host.sock").is_socket():
                    assert time.monotonic()<deadline and host.poll() is None
                    time.sleep(.01)
                assert run(pair,"ask","hold") == "1"
                wait(pair,"show","1",until=lambda s: "working" in s)
                assert json.loads(run(pair,"start","--json"))["pid"] == host.pid
                assert json.loads(run((legacy,"claude"),"start","--json"))["pid"] == snapshots[0]["pid"]
                run((legacy,"claude"),"stop")
                assert "working" in run(pair,"show","1")
                run(pair,"stop","--force")
                assert host.wait(timeout=4) == 0
            finally:
                for provider in ("claude","codex"):
                    subprocess.run([binary,"--provider",provider,"stop","--force"],cwd=legacy,
                                   env=profile,capture_output=True,timeout=10)
                if host.poll() is None:
                    host.terminate()
    finally:
        stalled.close()
        subprocess.run([binary,"--provider","codex","stop","--force"],cwd=deep,
                       env=profile,capture_output=True,timeout=10)
        subprocess.run([binary,"--provider","codex","stop","--force"],cwd=projects[0],
                       env=dict(profile,ROOST_CODEX=str(gone)),capture_output=True,timeout=10)
        for cwd, provider in lanes:
            subprocess.run([binary,"--provider",provider,"stop","--force"],cwd=cwd,env=profile,
                           capture_output=True,timeout=10)
    wait_for_daemon(registry)
    assert not list(registry.glob("*.live"))
    print("Cold race, one daemon, mixed providers, identity refusal and isolated projects OK")


def test():
    env.update(HOME=str(directory), ROOST_DEVICE_DIR=str(directory/"devices"),
               CLAUDE_CONFIG_DIR=str(directory/".claude"),
               ROOST_CLAUDE=str(root/"tests/claude_stream.py"))
    route = json.loads(cli("route","codex"))
    started = json.loads(cli("start","--json"))
    assert all(started[k] == route[k] for k in ("cwd","path","stamp"))
    assert cli("start").startswith(f"host {started['pid']} ")
    listing=json.loads(cli("--provider","codex","list","--json"))
    assert listing["provider"]=="codex" and not listing["slots"], listing
    cli("--provider","claude","list","--json",ok=False)
    assert cli("ask", "seed") == "1"
    check(1, "Completed seed")
    cli("name", "1", "Linnet")
    t = Terminal("attach", "1")
    t.expect(b"Message Linnet")
    t.send(b"private draft")
    t.expect(b"private draft")
    t.send(b"\x17cnew claude\r")
    t.expect(b"Message agent")
    t.send(b"hello")
    t.expect(b"hello")
    t.send(b"\x17csend current draft")
    t.expect(b"Send current draft")
    assert "hello" not in cli("--provider","claude","show","1")
    t.send(b"\r")
    t.expect(b"Reply hello")
    cli("--provider", "claude", "name", "1", "Jackdaw")
    t.expect(b"Message Jackdaw")
    for provider, expected, forbidden in (
        ("codex", "Completed seed", "hello"), ("claude", "Reply hello", "seed")
    ):
        cli("route", provider)
        history = cli("--provider", provider, "show", "1")
        assert expected in history and forbidden not in history and "private draft" not in history
        direct = Terminal(provider)
        direct.expect(expected.encode(), plain=True)
        direct.detach()
    hosts = json.loads(cli("device"))["hosts"]
    assert len(hosts) == 2 and len({h["path"] for h in hosts}) == 2, hosts
    assert all(Path(h["cwd"]).resolve() == directory for h in hosts), hosts
    assert {h["provider"]: [s["agent"] for s in h["slots"]] for h in hosts} == {
        "codex": ["Linnet"], "claude": ["Jackdaw"]
    }, hosts
    # Both providers use slot 1. The bare picker must keep the host identity.
    other = Terminal()
    frame = other.expect("╯".encode())
    assert b"Linnet" in frame and b"Jackdaw" in frame
    other.send(b"Jackdaw\r")
    other.expect(b"Message Jackdaw")
    other.detach()
    assert len(json.loads(cli("--provider","claude","list","--json"))["slots"]) == 1
    t.send(b"\x17cdevice\r")
    t.expect(b"Device sessions")
    t.send(b"Linnet\r")
    t.expect(b"private draft")
    t.send(b"\x17cdevice\r")
    t.expect(b"Device sessions")
    t.send(b"Jackdaw\x0f")
    t.expect("│".encode())
    t.send(b"\x17f")
    t.expect(b"\x1b[20;17H")
    t.send(b"\x15")
    # A project too long for an absolute Unix-domain address still has
    # a short relative address from this terminal.
    other=directory/"another project with a deliberately long name"
    other.mkdir()
    def remote(*args):
        return subprocess.check_output([binary,*args],cwd=other,env=env,text=True,timeout=10).strip()
    try:
        t.send(b"\x17cnew codex directory\r")
        t.expect(b"absolute project directory")
        t.send(str(other).encode()+b"\r")
        t.expect(b"Message agent")
        t.send(b"distinct marker\r")
        t.expect(b"Completed distinct marker")
        assert "distinct marker" in remote("show","1")
        assert "distinct marker" not in cli("show","1")
        remote("name","1","Wren")
        t.expect(b"Message Wren")
        t.send(b" a")
        t.expect(b"Device sessions")
        t.send(b"\x1b")
        t.expect(b"Message Wren")
        t.send(b"\x10\x07")
        t.expect(b"Device sessions")
        assert any(h["cwd"]==str(other) for h in json.loads(cli("device"))["hosts"])
        t.send(b"Linnet\r")
        t.expect(b"Message Linnet")
        t.send(b"\x17cdevice\r")
        t.expect(b"Device sessions")
        t.send(b"Wren\r")
        t.expect(b"Message Wren")
        t.send(b"\x17l")
        t.expect(b"Saved threads")
        t.send(b"\x1b")
        t.expect(b"Message Wren")
        t.send(b"still mine")
        t.expect(b"still mine")
        remote("stop","--force")
        t.expect(b"Host closed")
        t.send(b"\x17f")
        t.send(b"working here\r")
        t.expect(b"Reply working here")
        t.send(b"\x17f")
        t.send(b"!")
        t.expect(b"still mine!")
        t.send(b"\x15")
        t.detach()
    finally:
        if (other/".roost/host.sock").exists():
            remote("stop","--force")
    old=json.loads(cli("route","claude"))
    cli("--provider", "claude", "stop", "--force")
    new=json.loads(cli("route","claude"))
    assert old["path"]==new["path"] and old["stamp"]!=new["stamp"]
    cli("--pin",Path(old["path"]).name,old["stamp"],"list","--json",ok=False)
    cli("--provider","claude","stop","--force")
    assert [h["provider"] for h in json.loads(cli("device"))["hosts"]] == ["codex"]
    cli("--provider", "codex", "stop", "--force")
    assert not json.loads(cli("device"))["hosts"]
    print("Device host reuse, independent same-number slots, draft return and open beside OK")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        cold_launch()
        test()
    finally:
        if any(directory.rglob("*.sock")):
            for provider in ("claude", "codex"):
                subprocess.run([binary, "--provider", provider, "stop", "--force"],
                               cwd=directory, env=env, capture_output=True, timeout=10)
            if (directory/".roost/host.sock").exists():
                cli("stop", "--force")
        wait_for_daemon(directory/"devices")
        shutil.rmtree(directory)
