#!/usr/bin/env python3
"""Exercise optional worker preparation, child work and provider-initiated turns."""
import json
import sys
from pathlib import Path


def emit(event, **values):
    print(json.dumps(dict(event=event, **values)), flush=True)


def adapter():
    print(json.dumps(dict(version=1, provider="external", capabilities=[
        "prepare", "turns", "tasks", "resume", "models", "effort", "stage-effort"
    ])), flush=True)
    pending = None
    task = dict(id="a", kind="local_agent", title="Verify result", agent="Critic",
                parent="call", status="completed", text="Found issue")
    for line in sys.stdin:
        m = json.loads(line)
        op, run = m["op"], m["run"]
        if op == "prepare":
            assert not m["thread"] and m["slot"] in (1, 3)
            if m["slot"] == 3:
                pending = run
            else:
                emit("control", run=run, result=dict(settings=dict(model="prepared", effort="low")))
        elif op == "models":
            emit("control", run=run, result=dict(models=[dict(id="prepared",
                 supportedEffortLevels=["low", "high"], defaultEffortLevel="low")]))
        elif op == "tasks":
            assert m["thread"] == "first"
            emit("control", run=run, result=dict(tasks=[task], dropped=2))
        elif op == "send":
            if m["slot"] == 3:
                # A slow handshake must neither block sending nor overwrite newer state.
                emit("session", run=run, thread="third", model="actual")
                emit("control", run=pending, result=dict(settings=dict(model="old")))
                emit("done", run=run)
                continue
            if m["text"] == "again":
                assert "effort" not in m
                emit("settings", run=run, effort=None)
                emit("done", run=run)
                continue
            emit("session", run=run, thread="first", model="prepared", effort="low")
            emit("task", thread="first", **dict(task, status="running"))
            emit("child", thread="first", task="a", parent="call", kind="agent",
                 id="1", text="Child answer")
            emit("task", thread="first", **task)
            emit("turn", run="side", origin="provider", thread="first")
            emit("item", run="side", thread="other", id="1", text="wrong thread")
            emit("delta", run="side", id="1", text="Follow")
            emit("item", run="side", id="1", text="Follow-up")
            emit("done", run="side")
            emit("item", run="side", id="1", text="late side")
            emit("item", run=run, id="1", text="Main answer")
            emit("done", run=run)
        else:
            raise ValueError(op)


def test(binary):
    import time
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from protocol import workspace, wait
    with workspace(binary, ROOST_PROVIDER=str(Path(__file__).resolve())) as (_, cli):
        cli("new")
        deadline = time.monotonic() + 2
        while json.loads(cli("settings", 1))["model"] != "prepared":
            assert time.monotonic() < deadline, "new slot never prepared"
            time.sleep(.02)
        cli("resume", "other")
        cli("new")
        cli("send", 3, "now")
        cli("model", 1, "prepared", "default")
        cli("send", 1, "first")
        wait(cli,"ready")
        assert json.loads(cli("settings",3))["model"] == "actual"
        assert not json.loads(cli("settings",1))["nextEffort"]
        history = cli("show", 1)
        for phrase in ("Child answer", "Verify result", "Follow-up", "Main answer"):
            assert history.count(phrase) == 1, history
        assert "late side" not in history and "wrong thread" not in history
        assert "wrong thread" not in cli("show", 2)
        page = cli("tasks", 1)
        assert all(t in page for t in ("Critic", "Found issue", "completed", "call", "2 earlier")), page
        assert "2 earlier" not in cli("show",1)
        cli("send", 1, "again")
        wait(cli,"ready")
        assert not json.loads(cli("settings",1))["effort"]
        print("New-slot preparation, late replies, child work, background turns and effort reset OK")


if __name__ == "__main__":
    assert __debug__
    if len(sys.argv) == 1:
        adapter()
    else:
        test(Path(sys.argv[1]).resolve(strict=True))
