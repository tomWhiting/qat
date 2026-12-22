"""Real terminal, host, Touchstone and Git. Only the Responses HTTP peer is fake."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, cli, directory, env


def client(*args):
    return cli("--provider", "touchstone", *map(str, args))


def slots():
    return json.loads(client("list", "--json"))["slots"]


def ready(number):
    until = time.monotonic() + 12
    while time.monotonic() < until:
        slot = slots()[number - 1]
        if slot["state"] == "ready":
            return slot["thread"]
        if slot["state"] == "error":
            break
        time.sleep(.03)
    raise AssertionError(client("show", number))


def test(ts):
    # Pin one verified worker for the entire test, including the cold restart.
    worker = directory / "worker"
    shutil.copy2(ts, worker)
    assert subprocess.check_output([worker, "--check-responses-fixture"], cwd=directory,
                                   env={"HOME": str(directory), "PATH": "/usr/bin:/bin"},
                                   timeout=5).strip() == b"pipe-only"
    home = directory / ".touchstone"
    folder = home / "chatgpt"
    folder.mkdir(parents=True)
    grant = folder / "session.json"
    grant.write_text(json.dumps(dict(access="fixture-access", scope="chatgpt.tokens.use.direct", expires=4102444800)))
    grant.chmod(0o600)
    (folder / "models.json").write_text('[{"slug":"test","display_name":"Test","visibility":"list"}]')
    peer = directory / "peer"
    peer.write_text('''#!/bin/sh
set -eu
n=1
while test -f post.$n; do n=$((n+1)); done
cat > post.$n
printf 'data: {"type":"response.completed","response":{"id":"resp_%s","model":"test","status":"completed","output":[{"type":"message","id":"m","role":"assistant","phase":"final_answer","status":"completed","content":[{"type":"output_text","text":"reply-%s","annotations":[]}]}]}}\\n\\n' "$n" "$n"
''')
    peer.chmod(0o700)
    env.clear()
    env.update(PATH="/usr/bin:/bin", HOME=str(directory), TERM="xterm-256color", ROOST_DEVICE_DIR="",
               ROOST_TOUCHSTONE=str(worker), TOUCHSTONE_RESPONSES_FIXTURE=str(peer),
               TOUCHSTONE_CODEX="/bin/false", TOUCHSTONE_CLAUDE="/bin/false")

    def git(thread, *args):
        return subprocess.check_output(["git", "-C", home / "sessions" / thread / "prime", *args], env=env, text=True).strip()

    # Sign-in must dispatch only to the configured worker, without opening
    # a host, a browser or a conversation in the test.
    login = directory / "login-test"
    login.write_text('#!/bin/sh\ntest "$#" = 1 && test "$1" = login && echo dispatched\n')
    login.chmod(0o700)
    env["ROOST_TOUCHSTONE"] = str(login)
    assert cli("login") == "dispatched" and not (directory / ".roost").exists()
    cli("login", "unexpected", ok=False)
    env["ROOST_TOUCHSTONE"] = str(worker)
    client("new")
    client("model", 1, "responses/test")
    client("send", 1, "shared-start")
    parent = ready(1)
    client("send", 1, "original-question")
    assert ready(1) == parent
    # Join publication through a read-only operation before inspecting Git.
    client("touchstone", 1, "list")
    tip = git(parent, "rev-parse", "HEAD")
    original = git(parent, "log", "--first-parent", "--format=%H", "--grep=^Event: message$").splitlines()
    assert len(set(original)) == len(original) == 4, original
    refused = subprocess.run([binary, "--provider", "touchstone", "before", "1", "missing"],
                             cwd=directory, env=env, capture_output=True, timeout=10)
    assert refused.returncode and len(slots()) == 1
    view = Terminal("--provider", "touchstone", "attach", "1")
    view.expect(b"reply-2")
    view.send(b"\x18")
    view.expect(b"Editing in a new branch", plain=True)
    child = ready(2)
    assert child != parent and not (directory / "post.3").exists()
    assert git(child, "rev-parse", "HEAD^1") == git(parent, "rev-parse", original[1]+"^1")
    prefix = client("show", 2)
    assert "shared-start" in prefix and "reply-1" in prefix and "original-question" not in prefix, prefix
    view.send(b"\x15replacement-question\r")
    view.expect(b"reply-3")
    assert ready(2) == child
    view.detach()
    client("touchstone", 2, "list")
    data = json.loads((directory / "post.3").read_text())
    body = json.dumps(data["input"])
    assert all(word in body for word in ("shared-start", "reply-1", "replacement-question")), body
    assert "original-question" not in body and "reply-2" not in body and not data.get("previous_response_id")
    assert git(parent, "rev-parse", "HEAD") == tip
    forked = git(child, "log", "--first-parent", "--format=%H", "--grep=^Event: message$").splitlines()
    assert len(forked) == 4 and forked[2:] == original[2:] and set(forked).isdisjoint(original[:2])
    assert "replacement-question" not in client("show", 1)
    # Look up the published run ID through Roost, not an internal Git file.
    events = [json.loads(row) for row in client("events", 1, "--once").splitlines()]
    turn = next(row["turn"] for row in events if row.get("text") == "shared-start")
    client("fork", 1, turn)
    after = ready(3)
    assert git(after, "rev-parse", "HEAD^1") == original[2]
    assert "reply-1" in client("show", 3) and "original-question" not in client("show", 3)
    view = Terminal("--provider", "touchstone", "attach", "1")
    view.expect(b"reply-2")
    view.send(b" b\x10")  # branch at the tip, then open the local picker
    view.expect(b"Conversations")
    view.detach()
    assert git(ready(4), "rev-parse", "HEAD^1") == tip
    client("before", 1, turn)
    empty = ready(5)
    assert git(empty, "rev-parse", "HEAD^1") == git(parent, "rev-parse", original[3]+"^1")
    assert not (directory / "post.4").exists()
    # A cold fork before the very first prompt must still use Responses.
    client("stop")
    client("resume", empty)
    assert ready(1) == empty
    client("send", 1, "fresh-replacement")
    assert ready(1) == empty
    first = json.dumps(json.loads((directory / "post.4").read_text())["input"])
    assert "fresh-replacement" in first and "shared-start" not in first and "reply-" not in first
    assert git(parent, "rev-parse", "HEAD") == tip
    print("Ctrl-X, fork after a turn, tip and first-turn edit: immutable parent and isolated Responses input OK")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test(Path(sys.argv[1]).resolve(strict=True))
    finally:
        try:
            if (directory / ".roost/host.sock").exists():
                client("stop", "--force")
        finally:
            shutil.rmtree(directory)
