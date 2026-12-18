"""Discover two independent hosts and navigate their live slots in one terminal."""
import json
from pathlib import Path
import shutil
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, check, cli, directory, env, root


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
    t.send(b"\x17csend current draft\r")
    t.expect(b"Ctrl-Y  Confirm")
    assert "hello" not in cli("--provider","claude","show","1")
    t.send(b"\x19")
    t.expect(b"Reply hello")
    cli("--provider", "claude", "name", "1", "Jackdaw")
    t.expect(b"Message Jackdaw")
    for provider, expected, forbidden in (
        ("codex", "Completed seed", "hello"), ("claude", "Reply hello", "seed")
    ):
        cli("route", provider)
        history = cli("--provider", provider, "show", "1")
        assert expected in history and forbidden not in history and "private draft" not in history
    hosts = json.loads(cli("device"))["hosts"]
    assert len(hosts) == 2 and len({h["path"] for h in hosts}) == 2, hosts
    assert all(Path(h["cwd"]).resolve() == directory for h in hosts), hosts
    assert {h["provider"]: [s["agent"] for s in h["slots"]] for h in hosts} == {
        "codex": ["Linnet"], "claude": ["Jackdaw"]
    }, hosts
    t.send(b"\x17cdevice\r")
    t.expect(b"Device sessions")
    t.send(b"Linnet\r")
    t.expect(b"private draft")
    t.send(b"\x17cdevice\r")
    t.expect(b"Device sessions")
    t.send(b"Jackdaw\x0f")
    t.expect("│".encode())
    t.send(b"\x17f")
    t.expect(b"\x1b[21;17H")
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
        test()
    finally:
        if any(directory.rglob("*.sock")):
            for provider in ("claude", "codex"):
                subprocess.run([binary, "--provider", provider, "stop", "--force"],
                               cwd=directory, env=env, capture_output=True, timeout=10)
            if (directory/".roost/host.sock").exists():
                cli("stop", "--force")
        shutil.rmtree(directory)
