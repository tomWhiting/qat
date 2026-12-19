#!/usr/bin/env python3
"""A backend Roost drives directly keeps no Touchstone history and says so.

Touchstone conversations are exercised through the real `ts` binary in
touchstone_native.py and touchstone_keep.py.
"""
import json
from pathlib import Path
import shutil
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, check, cli, directory, env, root

ACTIONS = ["", "list", "keep", "keep 1", "keep 2026/12/19/084200.md:0..5", "open abc", "preview",
           "path", "messages", "work abc Find the question", "agent abc Start here",
           "cancel abc", "accept abc", "decline abc", "append abc def", "draft"]


def refused(*args):
    reply = subprocess.run([binary, *map(str, args)], cwd=directory, env=env,
                           capture_output=True, timeout=10)
    assert reply.returncode != 0 and not reply.stdout, (args, reply)
    return reply.stderr.decode()


def untouched():
    # No history, checkout or draft appears beside the project or in the home.
    assert not (directory / ".touchstone").exists()
    assert not list((directory / ".roost").glob("touchstone-*"))
    assert not list((directory / ".roost").glob(".*unsent"))


def direct(name, reply):
    cli("start")
    capabilities = cli("capabilities").split()
    assert capabilities[0] == name, capabilities
    assert not {"references", "recording", "scoped", "worktree-agent"} & set(capabilities)
    # An unsaved slot gets the same plain answer as a saved one.
    cli("new")
    assert f"{name} does not offer Touchstone actions" in refused("touchstone", 1, "keep")
    slot = cli("ask", "hello")
    check(slot, reply)
    thread = json.loads(cli("list", "--json"))["slots"][int(slot) - 1]["thread"]
    assert thread
    for action in ACTIONS:
        for request in (action, f"{thread}\t{action}"):
            error = refused("touchstone", slot, request)
            assert f"{name} does not offer Touchstone actions" in error, (request, error)
    untouched()
    return slot


def test():
    env.update(HOME=str(directory))
    env.pop("TOUCHSTONE_HOME", None)
    # An earlier release read this switch. It selects nothing now.
    env["ROOST_CODEX_TOUCHSTONE"] = "on"
    slot = direct("codex", "Completed hello")
    view = Terminal("attach", slot)
    view.expect(b"Completed hello")
    view.send(b"draft still here")
    view.expect(b"draft still here")
    for command in (b"keep as touchstone", b"touchstone history", b"review touchstone"):
        view.send(b"\x17c" + command + b"\r")
        view.expect(b"codex does not offer Touchstone actions", plain=True)
    # The refusal is a notice. It leaves the draft and the conversation alone.
    view.send(b" and more")
    view.expect(b"more")
    view.send(b"\x15")
    view.detach()
    # The conversation itself carries on as before.
    cli("send", slot, "again")
    check(slot, "Completed again")
    untouched()
    cli("stop")
    del env["ROOST_CODEX_TOUCHSTONE"]

    env.update(ROOST_PROVIDER=str(root / "plugins/claude"),
               ROOST_CLAUDE=str(root / "tests/fake_claude.py"))
    direct("claude", "Reply to hello")
    cli("stop")
    print("Direct Codex and Claude keep no Touchstone history and refuse each action by name OK")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test()
    finally:
        try:
            cli("stop", "--force", ok=(directory / ".roost/host.sock").exists())
        finally:
            shutil.rmtree(directory)
