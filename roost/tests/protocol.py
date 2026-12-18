"""Run both adapters via public CLI and project socket with isolated peers."""
import argparse
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import threading
import time
import uuid
from contextlib import contextmanager
from http.server import ThreadingHTTPServer

import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from claude_loopback import LocalModel

root = Path(__file__).resolve().parents[1]
tests = root / "tests"


@contextmanager
def workspace(binary, **env):
    path = root / "target" / ("rpc-" + uuid.uuid4().hex)
    path.mkdir(mode=0o700)
    work = path / "work"
    work.mkdir()
    profile = dict(PATH="/usr/bin:/bin", HOME=str(path), CODEX_HOME=str(path / ".codex"),
                   CLAUDE_CONFIG_DIR=str(path / ".claude"), NO_PROXY="127.0.0.1",
                   LANG="en_US.UTF-8", **env)
    (path / ".codex").mkdir(mode=0o700)

    def cli(*args, fail=None, stdin=None):
        p = subprocess.run([binary, *map(str, args)], input=stdin, text=True, cwd=work, env=profile,
                           capture_output=True, timeout=19)
        if fail is None:
            assert not p.returncode, (args, p.stdout[:200], p.stderr)
        else:
            assert p.returncode and fail in p.stderr, (args, p.stdout[:200], p.stderr, fail)
        return p.stdout.strip()

    try:
        yield work, cli
    finally:
        if (work / ".roost/host.sock").exists():
            cli("stop", "--force")
        shutil.rmtree(path)


def wait(cli, state):
    deadline = time.monotonic() + 12
    while True:
        info = json.loads(cli("list", "--json"))
        if info["slots"][0]["state"] == state:
            return info["slots"][0]
        assert time.monotonic() < deadline, (state, info, cli("show", 1)[:480])
        time.sleep(.025)


def offline(binary, matrix):
    with workspace(binary) as (work, cli):
        observed=set()
        for provider, count in [("codex", 298), ("claude", 82)]:
            methods = [json.loads(line) for line in cli("protocol", provider).splitlines()]
            names = [m["name"] for m in methods]
            assert len(names) == count and names == sorted(set(names))
            observed.update(m["id"] for m in methods)
            assert len({m["id"] for m in methods}) == count
            assert sum(m["callRoute"] for m in methods)=={"codex":193,"claude":34}[provider]
            for m in methods:
                assert set(m["required"]) <= set(m["fields"]), m
                if m["exposure"] == "Excluded":
                    assert not m["outbound"]
        assert "thread/read" in cli("protocol", "codex", "ThreadReadParams")
        if matrix:
            entries=json.loads(matrix.read_text())["entries"]
            expected={key for key,entry in entries.items() if
                      entry["kind"] in {"control","message","rpc","event","signal","ask","excluded"}}
            assert observed==expected, sorted(observed ^ expected)
            print(len(observed),"distinct protocol IDs exactly match the capability map")
        assert not (work / ".roost").exists()
    print("Both protocol catalogues readable offline without starting a host.")


def claude(binary, real):
    adapter = binary.with_name("roost-claude")
    with ThreadingHTTPServer(("127.0.0.1", 0), LocalModel) as server:
        with workspace(binary, ROOST_PROVIDER=str(adapter),
                       ROOST_CLAUDE=str(tests/("claude_loopback.py" if real else "claude_stream.py")),
                       FIXTURE_CLI=str(real or ""), CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1",
                       DISABLE_AUTOUPDATER="1", ENABLE_TOOL_SEARCH="false", TERM="dumb",
                       ANTHROPIC_API_KEY="local-fixture",
                       ANTHROPIC_BASE_URL=f"http://127.0.0.1:{server.server_port}") as (work, cli):
            server.work = work
            server.calls = 0
            server.models = []
            worker = threading.Thread(target=server.serve_forever, daemon=True)
            worker.start()
            try:
                cli("start")
                # Use the same draft-creation message as a terminal attaching
                # before the first prompt. No user message or session exists yet.
                with socket.socket(socket.AF_UNIX) as sock:
                    sock.settimeout(5)
                    sock.connect(os.path.relpath(work/".roost/host.sock"))
                    cmd=b"ensure\t0\t"
                    sock.sendall(len(cmd).to_bytes(4,"big")+cmd)
                    with sock.makefile("rb") as f:
                        assert f.read(5)==b"\0\0\0\x011"
                listing=cli("catalog",1)
                assert "model\tsonnet\t" in listing,listing
                cli("model",1,"sonnet")
                assert server.calls==0
                cli("send",1,"reject")
                token = wait(cli, "input")["request"]
                assert token and f"/deny {token}" in cli("show", 1)
                cli("reply", 1, f"deny {token}")
                thread = wait(cli, "ready")["thread"]
                assert thread and not (work / "test-1").exists()
                listing=cli("catalog",1)
                assert "model\thaiku\t" in listing,listing
                cli("model",1,"never-advertised",fail="unknown model")
                cli("model",1,"haiku")
                assert server.calls==(2 if real else 0)
                cli("send", 1, "approve")
                new = wait(cli, "input")["request"]
                assert new and new != token
                cli("reply", 1, f"allow {token}", fail="no longer pending")
                if not real:
                    cli("call", 1, "get_usage", fail="fixture error")
                assert wait(cli, "input")["request"] == new
                cli("reply", 1, f"allow {new}")
                assert wait(cli, "ready")["thread"] == thread
                cli("reply", 1, f"allow {new}", fail="no longer pending")
                if real:
                    assert (work / "test-2").read_text() == "Only on approval."
                    assert server.calls == 4
                    assert all("sonnet" in m for m in server.models[:2]),server.models
                    assert all("haiku" in m for m in server.models[2:]),server.models
                    print("Claude request models",server.models)
                    assert json.loads(cli("call", 1, "get_context_usage"))
                    assert json.loads(cli("call", 1, "list_models"))["models"]
                    assert "text" in json.loads(cli("call", 1, "get_session_cost"))
                    cli("call", 1, "set_color", '{"color":"blue"}',fail="outbound")
                else:
                    cli("send", 1, "cancel")
                    assert not wait(cli, "ready")["request"]
                    cli("call", 1, "get_task_output", fail="missing required")
                    cli("call", 1, "can_use_tool", fail="outbound")
                    cli("call", 1, "get_usage", '{"subtype":"interrupt"}', fail="subtype")
                assert "fixture error" not in cli("show", 1)
                print("Claude host approval, denial, stale tokens and private controls OK", real or "fixture")
            finally:
                server.shutdown()
                worker.join(timeout=2)


def terminal(binary):
    import smoke
    smoke.binary = binary
    smoke.directory.mkdir(mode=0o700)
    try:
        smoke.cli("ask", "protocol check")
        smoke.check(1, "Completed protocol check")
        before = smoke.cli("show","1")
        t = smoke.Terminal("attach","1")
        t.expect(b"1/1")
        t.send(b"/protocol thread/read\r")
        t.expect(b"includeTurns",plain=True)
        t.send(b"\x1b")
        t.expect(b"1/1")
        t.send(b'/call thread/list {"limit":1}\r')
        t.expect(b"saved-7", plain=True)
        t.send(b"\x1b")
        t.expect(b"1/1")
        assert before == smoke.cli("show","1")
        t.detach()
    finally:
        smoke.cli("stop","--force")
        shutil.rmtree(smoke.directory)
    print("Private terminal catalogue and live response stay out of chat.")


def codex(binary, real):
    with workspace(binary, ROOST_CODEX=str(real or tests / "fake_codex.py")) as (work, cli):
        if real:
            (work.parent / ".codex/config.toml").write_text(
                'model_provider="fixture"\nmodel="gpt-5.4"\n[model_providers.fixture]\nname="Local"\n'
                'base_url="http://127.0.0.1:1/v1"\nwire_api="responses"\nrequires_openai_auth=false\n')
        cli("start")
        result = json.loads(cli("call", 0, "thread/list", "-", stdin='{\n"limit": 1\n}'))
        assert "data" in result
        cli("call", 0, "thread/read", fail="open thread")
        cli("call", 0, "thread/read", '{"threadId":"bad"}', fail="selected slot")
        cli("call", 0, "turn/start", '{"input":[],"inpu\\u0074":[]}', fail="duplicate")
        cli("call", 0, "thread/list", "-", stdin="{}\n{}", fail="one JSON")
        cli("call", 0, "item/tool/call", fail="exported")
        cli("call", 0, "getAuthStatus", fail="exported")
        cli("call", 0, "initialize", fail="already initialized")
        cli("call", 1, "model/list", fail="no such slot")
        if real:
            assert "config" in json.loads(cli("call", 0, "config/read"))
            assert "data" in json.loads(cli("call", 0, "experimentalFeature/list"))
            tid = json.loads(cli("call", 0, "thread/start", '{"ephemeral":true}'))["thread"]["id"]
            assert tid
        else:
            assert cli("ask", "hello") == "1"
            tid = wait(cli, "ready")["thread"]
            cli("call", 1, "thread/read", '{"threadId":"bad"}', fail="selected slot")
            assert wait(cli, "ready")["thread"] == tid
        print("Codex host controls, malformed input, scope and direction checks OK", real or "fixture")


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--codex",type=Path)
    parser.add_argument("--claude",type=Path)
    parser.add_argument("--matrix",type=Path)
    opts=parser.parse_args()
    exe=opts.binary.resolve(strict=True)
    offline(exe,opts.matrix)
    codex(exe,None)
    claude(exe,None)
    terminal(exe)
    if opts.codex:
        codex(exe,opts.codex.resolve(strict=True))
    if opts.claude:
        claude(exe,opts.claude.resolve(strict=True))
