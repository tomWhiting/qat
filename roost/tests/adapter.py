#!/usr/bin/env python3
"""An out-of-tree provider using only the optional version-one messages."""
import json
from pathlib import Path
import sys


def emit(**data):
    print(json.dumps(data), flush=True)


def provider():
    emit(version=1, provider="external", capabilities=[
        "skills", "models", "permissions", "effort", "stage-effort", "stage-permission"
    ])
    for line in sys.stdin:
        op = json.loads(line)
        slot, run = op["slot"], op["run"]
        if op["op"] == "skills":
            commands = [dict(name="check-" + str(slot), description="Review"), "shared",
                        dict(name="only-shell", interactiveOnly=True),
                        dict(name="disabled", enabled=False), "shared"]
            emit(event="control", run=run, result=dict(commands=commands))
        elif op["op"] == "models":
            row = dict(id="engine", supportedEffortLevels=["low","high"], defaultEffortLevel="low")
            emit(event="control", run=run, result=dict(models=[row], permissions=["ask","plan"]))
        elif op["op"] == "configure":
            assert op["thread"] == f"test-{slot}"
            if op["value"] == "plan":
                emit(event="control", run=run, error="policy blocked")
            else:
                emit(event="control", run=run, result={op["setting"]:op["value"]})
        elif op["op"] == "send":
            assert op["command"] == f"check-{slot}"
            assert op["model"] == "engine" and op["effort"] == "high" and op["permission"] == "ask"
            assert op["text"] == "hello"
            emit(event="session", run=run, thread=f"test-{slot}", model="engine",
                 effort="high", permission="ask")
            emit(event="skills_changed", run=run)
            emit(event="item", kind="agent", id="reply", run=run, text="reviewed")
            emit(event="done", run=run)
        else:
            raise AssertionError(op["op"])


def test(binary):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from protocol import workspace, wait
    with workspace(binary, ROOST_PROVIDER=str(Path(__file__).resolve())) as (_, cli):
        cli("new")
        cli("new")
        first = cli("catalog",1)
        for name in ("only-shell", "disabled"):
            assert "unavailable-skill\t"+name in first, first
            assert not any(row.startswith("skill\t"+name+"\t") for row in first.splitlines())
        assert first.count("shared")==1
        assert "check-1" in first and "check-2" in cli("catalog",2)
        cli("skill",2,"check-1",fail="unknown skill")
        cli("model",1,"engine","high")
        cli("permission",1,"ask")
        cli("skill",1,"check-1","hello")
        result = wait(cli,"ready")
        assert result["model"]=="engine" and result["effort"]=="high" and result["permission"]=="ask", result
        assert not any(result[k] for k in ("nextModel","nextEffort","nextPermission"))
        assert "reviewed" in cli("show",1)
        cli("skill",1,"check-1",fail="unknown skill")
        cli("permission",1,"plan",fail="policy blocked")
        cli("effort",1,"low")
        state=json.loads(cli("settings",1))
        assert state["effort"]=="low" and state["permission"]=="ask"
        assert not json.loads(cli("settings",2))["effort"]
        print("External discovery, invalidation, scoped settings and refusal OK")


if __name__=="__main__":
    assert __debug__
    if len(sys.argv)==1:
        provider()
    else:
        test(Path(sys.argv[1]).resolve(strict=True))
