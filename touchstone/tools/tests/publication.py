#!/usr/bin/env python3
"""Bound cold Git startup. Hold Git through a warm turn and every answer."""
from contextlib import contextmanager
import fcntl
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import zlib


def emit(**row):
    print(json.dumps(row), flush=True)


LARGE = "🦖" * 4096 + "!"


def codex():
    for line in sys.stdin:
        packet = json.loads(line)
        method = packet["method"]
        if method == "initialized":
            continue
        if method != "turn/start":
            result = {"initialize": {}, "config/read": {"config": {}},
                      "thread/start": {"thread": {"id": "th"}}}[method]
            emit(id=packet["id"], result=result)
            continue
        inputs = [part["text"] for part in packet["params"]["input"]]
        Path("received").write_text(json.dumps(inputs))
        prompt = inputs[-1]
        emit(id=packet["id"], result=dict(turn=dict(id=prompt)))
        # No deltas. The only thing the client can see is the canonical answer.
        item = dict(type="agentMessage", phase="final_answer", text=LARGE if prompt == "large" else "answer " + prompt)
        emit(method="item/completed", params=dict(threadId="th", turnId=prompt, item=item))
        emit(method="turn/completed", params=dict(threadId="th", turn=dict(id=prompt, status="completed")))


def claude():
    # Startup and a successful write to the pipe do not mean Claude has read
    # the prompt. Make it drain several startup frames before taking input.
    emit(type="system", subtype="init", tools=sys.argv[sys.argv.index("--allowedTools")+1].split(","))
    for _ in range(2):
        for _ in range(6):
            emit(type="system", subtype="plugin_install", text="x" * 240000)
        prompt = json.loads(input())["message"]["content"]
        Path("received").write_text(json.dumps([prompt]))
        emit(type="result", subtype="success", is_error=False, result="answer " + prompt)


# A background writer may start at any time. On a warm send, block it
# immediately. After a restart allow five Git calls, then hold every
# writer. During initial setup allow Git until the peer reads the prompt.
# Count commands only when they can actually reach Git.
GIT = """#!/bin/sh
case " $* " in
    *" diff --no-ext-diff "*) if test -e "$HOME/lookup"; then
        echo "$*" > "$HOME/blocked"
        "$HOME/peer" wait || exit 1
    fi ;;
esac
if test -e "$HOME/hold" && { test -e "$HOME/warm" || test -e "$HOME/received" ||
    { test -e "$HOME/cold" && test "$(cat "$HOME/calls")" = "....."; }; }; then
    echo "$*" > "$HOME/blocked"
    "$HOME/peer" wait || exit 1
fi
printf . >> "$HOME/calls"
exec /usr/bin/git "$@"
"""


def client(binary, root, provider="codex"):
    for name, body in [("peer", Path(__file__).read_text()), ("git", GIT)]:
        (root/name).write_text(body)
        (root/name).chmod(0o700)
    env = dict(PATH=f"{root}:/usr/bin:/bin", HOME=str(root))
    if provider == "launcher":
        # A custom launcher receives argv at spawn, before its first instruction.
        env["TOUCHSTONE_AGENT"] = str(root/"peer")
    else:
        env["TOUCHSTONE_PROVIDER"] = provider
        env["TOUCHSTONE_" + provider.upper()] = str(root/"peer")
    calls, received, hold = root/"calls", root/"received", root/"hold"
    warm, blocked = root/"warm", root/"blocked"
    thread = ""

    def send(ts, prompt, expected, *, live=False, fail=False):
        nonlocal thread
        received.unlink(missing_ok=True)
        calls.write_text("")
        blocked.unlink(missing_ok=True)
        packet = dict(op="send", run=prompt, thread=thread, text=prompt)
        with (root/"gate").open("w") as gate:
            fcntl.flock(gate, fcntl.LOCK_EX)
            hold.touch()
            if live:
                warm.touch()
            if prompt == "cold":
                (root/"cold").touch()
            print(json.dumps(packet), file=ts.stdin, flush=True)
            seen = False
            for line in ts.stdout:
                row = json.loads(line)
                kind = row["event"]
                assert row["run"] == prompt, row
                if kind == "session":
                    assert not thread or row["thread"] == thread
                    thread = row["thread"]
                elif kind == "item":
                    assert not seen and row["id"] == "answer" and row["text"] == "answer " + prompt, row
                    assert json.loads(received.read_text()) == expected
                    count = calls.stat().st_size
                    if live:
                        assert count == 0, (provider, prompt, "Git before answer", count)
                    if prompt == "cold":
                        assert count <= 5, count
                    seen = True
                    hold.unlink()
                    warm.unlink(missing_ok=True)
                    fcntl.flock(gate, fcntl.LOCK_UN)
                elif kind in ("done", "error"):
                    assert seen, (prompt, row, "Git calls", calls.stat().st_size)
                    assert kind == ("error" if fail else "done"), row
                    total = calls.stat().st_size
                    assert total > count, (provider, prompt, "Git shim bypassed", count, total)
                    print(provider, prompt, "Git before answer", count, "settled", total, flush=True)
                    return
                else:
                    assert kind == "settings", row
            raise AssertionError("missing completion")

    def timeout(*_):
        count = calls.stat().st_size if calls.exists() else 0
        command = blocked.read_text() if blocked.exists() else "none"
        raise TimeoutError(f"{provider} after {count} Git calls, blocked command {command}")

    signal.signal(signal.SIGALRM, timeout)

    @contextmanager
    def start():
        with subprocess.Popen([binary, "--stdio"], cwd=root, env=env, text=True,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as ts:
            try:
                signal.alarm(20)
                assert json.loads(ts.stdout.readline())["provider"] == "touchstone"
                yield ts
                ts.stdin.close()
                assert ts.stdout.read() == ""
                assert ts.wait(timeout=10) == 0
            finally:
                signal.alarm(0)
                if ts.poll() is None:
                    # Let the writer reap the formerly blocked Git child before cleanup.
                    hold.unlink(missing_ok=True)
                    ts.stdin.close()
                    try:
                        ts.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        ts.kill()

    def result(ts, run, text=None):
        packet = dict(op="send", run=run, thread=thread, text=text or run)
        print(json.dumps(packet), file=ts.stdin, flush=True)
        for line in ts.stdout:
            row = json.loads(line)
            assert row["run"] == run, row
            if row["event"] in ("done", "error"):
                return row
            if row["event"] == "item":
                assert json.loads(ts.stdout.readline())["event"] == "done"
                return row
        raise AssertionError("missing result")

    def once(prompt):
        with start() as ts:
            return result(ts, prompt)

    def git(*args):
        return subprocess.check_output(["/usr/bin/git", *args], cwd=repo, env=env, text=True, timeout=10)

    with start() as ts:
        first = "new" if provider == "codex" else provider
        send(ts, first, [first])
        if provider == "launcher":
            # The launcher reads its own prompt via Follow on a live pipe.
            # Hold publication until both the reader and Git arrive. Do not
            # let either side depend on the other process exiting first.
            received.unlink()
            blocked.unlink(missing_ok=True)
            with (root/"gate").open("w") as gate:
                fcntl.flock(gate, fcntl.LOCK_EX)
                (root/"lookup").touch()
                print(json.dumps(dict(op="send", run="lookup", thread=thread, text="lookup")),
                      file=ts.stdin, flush=True)
                try:
                    while not (root/"following").exists() or not blocked.exists():
                        time.sleep(.01)
                    assert not (root/"seen").exists()
                finally:
                    (root/"lookup").unlink(missing_ok=True)
                    fcntl.flock(gate, fcntl.LOCK_UN)
            for line in ts.stdout:
                row = json.loads(line)
                assert row["run"] == "lookup", row
                if row["event"] == "item":
                    assert row["text"] == "answer lookup", row
                    assert json.loads(ts.stdout.readline())["event"] == "done"
                    break
                assert row["event"] == "session", row
            else:
                raise AssertionError("launcher did not finish after Git release")
            items = json.loads((root/"seen").read_bytes())["items"]
            checkout = root/".touchstone"/"sessions"/thread/"prime"
            def pinned(item):
                return subprocess.check_output([binary, "text", item["ref"]], text=True,
                                               env=dict(env, TOUCHSTONE_HISTORY=str(checkout)),
                                               cwd=root, stdin=subprocess.DEVNULL, timeout=5)
            assert [pinned(item) for item in items] == ["lookup", "answer launcher", "launcher"]
            return
        if provider == "codex":
            received.unlink()
            assert result(ts, "new")["text"] == "answer new"
            assert not received.exists(), "dispatched a duplicate on the live connection"
        send(ts, "warm", ["warm"], live=True)
        if provider == "claude":
            return

        # Revalidate a live session even if the path is unchanged.
        received.unlink()
        repo = root/".touchstone"/"sessions"/thread/"prime"
        assert git("config", "--local", "--int", "core.bigFileThreshold").strip() == "1048576"
        owner = git("rev-parse", "refs/heads/owner").strip()
        git("update-ref", "refs/heads/owner", "HEAD", owner)
        assert result(ts, "foreign")["event"] == "error"
        assert not received.exists(), "dispatched after changing the owner ref"
        git("update-ref", "refs/heads/owner", owner)
        assert result(ts, "new", "different")["event"] == "error"
        assert not received.exists(), "dispatched a duplicate with changed text"

    # Cold context must work with packed refs and objects, too.
    git("gc", "--quiet")
    assert (repo/".git"/"packed-refs").is_file()
    ids = git("log", "--reverse", "--format=%H", "--grep=^Event: message$").splitlines()
    assert len(ids) == 4
    bodies = ["new", "answer new", "warm", "answer warm"]
    context = "Context\n"
    for n, (revision, body) in enumerate(zip(ids, bodies)):
        row = dict(ref=revision, role=["user", "assistant"][n%2], text=body)
        context += json.dumps(row, separators=(",", ":")) + "\n"
    # Replacing a file creates a save. Prior observations still refer to the originals.
    original = next(p for p in repo.glob("*/*/*/*.md") if p.read_text() == bodies[1])
    draft = root/"draft"
    draft.write_text("editor replacement")
    draft.replace(original)
    with start() as ts:
        send(ts, "cold", [context + "\n\nCurrent request\n", "cold"])
        events = git("log", "--reverse", "--format=%B").splitlines()
        kinds = [line[7:] for line in events if line.startswith("Event: ")]
        assert kinds == ["message"]*4 + ["save", "message", "message"], kinds
        assert git("show", f"HEAD:{original.relative_to(repo)}") == original.read_text() == "editor replacement"
        assert git("status", "--porcelain") == ""

        # Seeing the answer is not a delivery receipt. Publication can still fail.
        lock = repo/".git"/"index.lock"
        lock.write_text("foreign lock")
        send(ts, "locked", ["locked"], live=True, fail=True)
        assert lock.read_text() == "foreign lock"
        lock.unlink()

    received.unlink()
    refusal = once("locked")
    assert refusal["event"] == "error" and "unknown" in refusal["text"], refusal
    assert not received.exists(), "redelivered a turn with unknown outcome"
    # A malformed packed observation cannot make a repeated run look new.
    packed = repo/".git"/"packed-refs"
    refs = packed.read_text()
    ref = f" refs/touchstone/seen/complete-{b'new'.hex()}-{b'prompt-user'.hex()}/id"
    assert ref in refs
    packed.write_text(refs.replace(ref, " " + ref))
    row = once("new")
    assert row["event"] == "error", row
    assert not received.exists(), "dispatched a duplicate after a damaged packed ref"
    packed.write_text(refs)

    # cat-file alone accepts a different valid object under this loose
    # name. A cold turn must stop before any substituted bytes leave.
    commit = git("rev-parse", "main^").strip()
    name = next(p.relative_to(repo) for p in repo.glob("*/*/*/*.md") if p.read_text() == "cold")
    blob = git("rev-parse", f"{commit}:{name}").strip()
    answer_name = next(p.relative_to(repo) for p in repo.glob("*/*/*/*.md") if p.read_text() == "answer cold")
    day = git("rev-parse", f"HEAD:{answer_name.parent}").strip()
    answer_blob = git("rev-parse", f"HEAD:{answer_name}").strip()
    # Both blobs are valid objects. Substituting only the directory entry
    # must not redirect the latest answer while its commit and root stay intact.
    other = git("rev-parse", f"HEAD:{original.relative_to(repo)}").strip()
    for target in (commit, blob, day):
        obj = repo/".git"/"objects"/target[:2]/target[2:]
        original_bytes = obj.read_bytes()
        raw = zlib.decompress(original_bytes)
        altered = (raw.replace(bytes.fromhex(answer_blob), bytes.fromhex(other)) if target == day
                   else raw.replace(b"cold", b"fake"))
        assert raw != altered
        obj.chmod(0o600)
        obj.write_bytes(zlib.compress(altered))
        if target != day:
            assert "fake" in git("cat-file", "-p", target)
        response = once("damaged")
        assert response["event"] == "error", response
        assert not received.exists(), "dispatched with a damaged Git object"
        obj.write_bytes(original_bytes)

    # Once posted, a large reply travels as a range. Editing the checkout
    # must never cause a replay to return those edits as the original answer.
    row = once("large")
    path = Path(row["file"])
    assert path.is_absolute() and repo.resolve() in path.parents
    assert row["start"] == 0 and row["end"] == len(LARGE.encode()) and "text" not in row
    assert path.read_bytes() == LARGE.encode()
    received.unlink()
    assert once("large") == row
    path.write_text("edited")
    assert once("large")["text"] == LARGE
    assert not received.exists(), "replayed a provider call"


if sys.argv[1] == "debug":
    emit(models=[dict(slug="fixture")])
elif sys.argv[1] == "app-server":
    codex()
elif sys.argv[1] == "--print":
    claude()
elif sys.argv[1] in ("launcher", "lookup"):
    Path("received").write_text(json.dumps(sys.argv[1:]))
    if sys.argv[1] == "lookup":
        with subprocess.Popen([os.environ["TOUCHSTONE_TOOLS"], "follow",
                               '{"description":"Check prompt","ref":"messages"}'],
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as reader:
            Path("following").touch()
            try:
                answer, _ = reader.communicate(timeout=10)
            except subprocess.TimeoutExpired:
                # Popen.__exit__ waits without a deadline. Reap Follow even
                # if the prompt writer never releases the publication lock.
                reader.kill()
                raise
            assert reader.returncode == 0
            Path("seen").write_bytes(answer)
    print("answer " + sys.argv[1], end="")
elif sys.argv[1] == "wait":
    with (Path.home()/"gate").open() as gate:
        fcntl.flock(gate, fcntl.LOCK_SH)
else:
    with tempfile.TemporaryDirectory(dir=Path("../target").resolve()) as directory:
        client(Path(sys.argv[1]).resolve(), Path(directory), *sys.argv[2:])
