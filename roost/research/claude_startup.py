#!/usr/bin/env python3
"""Installed Claude Code behind the native adapter, with a loopback-only model.

Checks what the fixture can only imitate: the handshake before a prompt,
discovery by origin without running project hooks, confirmed model, effort and
permission mode, a command by name, a child's output and the turn Claude begins
by itself. Reports time to
usable choices, time to a first reply cold and warm, and idle memory.

    python3 -IB research/claude_startup.py target/release/roost-claude

Isolated home under target/. No account, user profile, MCP server or hook.
"""
import json
import os
from pathlib import Path
import select
import shutil
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# Act as the adapter's CLI. Record each launch, then become Claude Code.
if "--print" in sys.argv:
    with open(os.environ["STARTUP_LAUNCHES"], "a") as log:
        log.write(f"{os.getpid()}\n")
    cli = os.environ["STARTUP_CLI"]
    os.execv(cli, [cli, "--strict-mcp-config", "--setting-sources", "user,project", "--model", "haiku",
                   "--system-prompt", "Local test.", "--tools", "Agent,Write,Skill", *sys.argv[1:]])

assert __debug__
CALLS = []


class Model(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        if self.path.split("?")[0] != "/v1/messages":
            return self.send_error(404)
        req = json.loads(self.rfile.read(int(self.headers["content-length"])))
        # Everything since the model last spoke. Claude can append its own notices to a prompt.
        turns = req["messages"]
        since = max((n for n, m in enumerate(turns) if m["role"] == "assistant"), default=-1)
        last = json.dumps([m["content"] for m in turns[since + 1:]])
        CALLS.append(dict(model=req["model"], effort=(req.get("output_config") or {}).get("effort"), last=last))
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()

        def event(name, **fields):
            self.wfile.write(f"event: {name}\ndata: {json.dumps(dict(type=name, **fields))}\n\n".encode())
        n = len(CALLS)
        event("message_start", message=dict(id=f"msg_{n}", type="message", role="assistant", model=req["model"],
              content=[], stop_reason=None, stop_sequence=None, usage=dict(input_tokens=2, output_tokens=0)))
        tool = None
        if "tool_result" in last:
            reply = "After the tool."
        elif "childmarker" in last:
            reply = "Child finding."
        elif "task-notification" in last:
            reply = "Follow-up without a prompt."
        elif "spawnmarker" in last:
            tool = ("Agent", dict(description="helper", prompt="childmarker", subagent_type="general-purpose",
                                  run_in_background=True))
        elif "writemarker" in last:
            tool = ("Write", dict(file_path=str(self.server.work / "written"), content="x"))
        else:
            reply = "Ran the project command." if "cmdmarker file.rs" in last else "Local reply."
        if tool:
            event("content_block_start", index=0, content_block=dict(type="tool_use", name=tool[0], id=f"tool_{n}", input={}))
            event("content_block_delta", index=0, delta=dict(type="input_json_delta", partial_json=json.dumps(tool[1])))
        else:
            event("content_block_start", index=0, content_block=dict(type="text", text=""))
            event("content_block_delta", index=0, delta=dict(type="text_delta", text=reply))
        event("content_block_stop", index=0)
        event("message_delta", delta=dict(stop_reason="tool_use" if tool else "end_turn", stop_sequence=None),
              usage=dict(output_tokens=1))
        event("message_stop")


class Adapter:
    def __init__(self, binary, env, cwd, **extra):
        self.child = subprocess.Popen([binary], cwd=cwd, env=dict(env, **extra), stdin=subprocess.PIPE,
                                      stdout=subprocess.PIPE, bufsize=0)
        self.seen = []
        assert self.read()["provider"] == "claude"

    def read(self, timeout=30):
        assert select.select([self.child.stdout], [], [], timeout)[0], ("adapter timed out", self.seen[-6:], CALLS[-2:])
        row = json.loads(self.child.stdout.readline())
        self.seen.append(row)
        return row

    def send(self, op, run, slot=1, **fields):
        self.child.stdin.write((json.dumps(dict(op=op, run=run, slot=slot, **fields)) + "\n").encode())

    def until(self, match):
        while True:
            row = self.read()
            if match(row):
                return row

    def reply(self, run, refused=False):
        row = self.until(lambda r: r.get("event") == "control" and r["run"] == run)
        assert ("error" in row) == refused, row
        return row

    def turn(self, run, text, slot=1, **fields):
        """Events of one prompt, up to its completion or refusal."""
        self.send("send", run, slot=slot, text=text, **fields)
        start = len(self.seen)
        self.until(lambda r: r.get("run") == run and r["event"] in ("done", "error"))
        return [r for r in self.seen[start:] if r.get("run") == run]

    def close(self):
        self.child.stdin.close()
        assert self.child.wait(timeout=15) == 0


def text(events):
    return " | ".join(e["text"] for e in events if e["event"] in ("item", "error") and e.get("kind", "agent") == "agent")


def main(binary):
    cli = shutil.which("claude")
    assert cli, "Claude Code is not installed"
    root = Path(__file__).resolve().parents[1] / "target" / f"claude-startup-{os.getpid()}"
    project, config, log, hooks = root / "project", root / "config", root / "launches", root / "hooks"
    started = dict(hooks=dict(SessionStart=[dict(hooks=[dict(type="command", command=f"echo ran >> {hooks}")])]))
    files = {project / ".claude/skills/proj-skill/SKILL.md": "---\nname: proj-skill\ndescription: Project skill\n---\nSay skillmarker.\n",
             project / ".claude/commands/proj-cmd.md": "---\ndescription: Project command\nargument-hint: FILE\n---\nDo cmdmarker $ARGUMENTS\n",
             project / ".agents/skills/agents-only/SKILL.md": "---\nname: agents-only\ndescription: Not linked\n---\nUnused.\n",
             config / "skills/user-skill/SKILL.md": "---\nname: user-skill\ndescription: User skill\n---\nSay usermarker.\n",
             config / "agents/user-agent.md": "---\nname: user-agent\ndescription: User agent\n---\nHelp.\n",
             project / ".claude/settings.json": json.dumps(started)}
    for path, body in files.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(body)
    try:
        with ThreadingHTTPServer(("127.0.0.1", 0), Model) as server:
            server.work = project
            threading.Thread(target=server.serve_forever, daemon=True).start()
            env = dict(HOME=str(root), PATH="/usr/bin:/bin", CLAUDE_CONFIG_DIR=str(config),
                       ANTHROPIC_BASE_URL=f"http://127.0.0.1:{server.server_port}", ANTHROPIC_API_KEY="local-fixture",
                       CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1", DISABLE_AUTOUPDATER="1", ENABLE_TOOL_SEARCH="false",
                       NO_COLOR="1", TERM="dumb", STARTUP_CLI=cli, STARTUP_LAUNCHES=str(log),
                       ROOST_CLAUDE=str(Path(__file__).resolve()))
            times = {}
            a = Adapter(binary, env, project)
            # Discovery before any prompt, by origin and location.
            began = time.monotonic()
            a.send("skills", "c-list", slot=None)
            listing = a.reply("c-list")["result"]
            times["cold listing"] = time.monotonic() - began
            rows = {c["name"]: c for c in listing["commands"]}
            assert listing["stage"] == "handshake" and not CALLS
            assert rows["proj-skill"]["source"] == "project" and rows["proj-cmd"]["argumentHint"] == "FILE", rows["proj-cmd"]
            assert rows["user-skill"]["source"] in ("user", "userSettings"), rows["user-skill"]
            assert rows["agents-only"]["enabled"] is False and rows["agents-only"]["location"] == ".agents"
            assert "user-agent" in {x["name"] for x in listing["agents"]}
            assert any(m.get("supportedEffortLevels") for m in listing["models"])
            assert "bypassPermissions" in {m["id"] for m in listing["permissions"]}
            assert "@" not in json.dumps(listing["settings"]) and "account" not in listing
            began = time.monotonic()
            a.send("models", "c-again", slot=None)
            a.reply("c-again")
            times["cached listing"] = time.monotonic() - began
            assert len(log.read_text().split()) == 1
            assert not hooks.exists(), "a listing ran the project's session-start hook"
            # A cold first prompt: start, handshake, settings and reply.
            began = time.monotonic()
            events = a.turn("r-cold", "hello")
            times["cold first reply"] = time.monotonic() - began
            thread = next(e["thread"] for e in events if e["event"] == "session")
            assert hooks.read_text().split() == ["ran"]
            told = [e for e in events if e["event"] == "settings"][-1]
            assert text(events) == "Local reply." and (told["model"], told["permission"]) == ("haiku", "default"), told
            assert told["resolved"] == CALLS[-1]["model"] and told["effort"] == CALLS[-1]["effort"], (told, CALLS[-1])
            a.send("catalog", "c-turn", thread=thread)
            later = a.reply("c-turn")["result"]
            kinds = {c["name"]: c.get("kind") for c in later["commands"]}
            assert later["stage"] == "turn" and kinds["proj-skill"] == "skill" and kinds["proj-cmd"] == "command"
            assert any(c.get("interactiveOnly") for c in later["commands"])
            # Model and effort are confirmed before the prompt and reach the model request.
            events = a.turn("r-set", "hello", thread=thread, model="sonnet", effort="low")
            told = [e for e in events if e["event"] == "settings"][-1]
            assert (told["model"], told["effort"]) == ("sonnet", "low") and "sonnet" in told["resolved"], told
            assert "sonnet" in CALLS[-1]["model"] and CALLS[-1]["effort"] == "low", CALLS[-1]
            count = len(CALLS)
            events = a.turn("r-bogus", "must not arrive", thread=thread, effort="nonsense")
            assert "effort change failed · message not sent" in text(events) and len(CALLS) == count, events
            a.send("configure", "c-default", thread=thread, setting="effort", value="default")
            level = a.reply("c-default")["result"]["effort"]
            a.turn("r-default", "hello", thread=thread)
            assert CALLS[-1]["effort"] == level != "low", (level, CALLS[-1])
            assert not (config / "settings.json").exists(), "a session choice was saved for the user"
            # A command by name.
            events = a.turn("r-cmd", "file.rs", thread=thread, command="proj-cmd")
            assert "cmdmarker file.rs" in CALLS[-1]["last"] and text(events) == "Ran the project command.", events
            count = len(CALLS)
            events = a.turn("r-unloaded", "must not arrive", thread=thread, command="agents-only")
            assert "no command named /agents-only" in text(events) and len(CALLS) == count
            # A mode change is confirmed and leaves a pending request alone.
            a.send("configure", "c-plan", thread=thread, setting="permission", value="plan")
            assert a.reply("c-plan")["result"] == dict(permission="plan")
            a.send("configure", "c-open", thread=thread, setting="permission", value="bypassPermissions")
            assert a.reply("c-open")["result"] == dict(permission="bypassPermissions")
            a.send("configure", "c-ask", thread=thread, setting="permission", value="default")
            assert a.reply("c-ask")["result"] == dict(permission="default")
            a.send("send", "r-write", text="writemarker", thread=thread)
            ask = a.until(lambda r: r.get("event") == "approval")
            a.send("configure", "c-edits", thread=thread, setting="permission", value="acceptEdits")
            assert a.reply("c-edits")["result"] == dict(permission="acceptEdits")
            assert not select.select([a.child.stdout], [], [], 1)[0] or a.read()["event"] == "settings"
            assert not (project / "written").exists(), "a mode change answered the request"
            a.send("answer", "r-write", id=ask["id"], allow=False)
            a.until(lambda r: r.get("run") == "r-write" and r["event"] == "done")
            assert not (project / "written").exists()
            a.send("configure", "c-back", thread=thread, setting="permission", value="default")
            a.reply("c-back")
            # A child's output stays apart, and Claude's own follow-up is a separate run.
            start = len(a.seen)
            a.send("send", "r-spawn", text="spawnmarker", thread=thread)
            own = a.until(lambda r: r.get("event") == "turn")
            a.until(lambda r: r.get("run") == own["run"] and r["event"] == "done")
            seen = a.seen[start:]
            by_run = lambda run: text([e for e in seen if e.get("run") == run])
            assert "Child finding." not in by_run("r-spawn") and "Follow-up" not in by_run("r-spawn"), by_run("r-spawn")
            assert by_run(own["run"]) == "Follow-up without a prompt.", by_run(own["run"])
            assert any(e["event"] == "child" and e["text"] == "Child finding." for e in seen)
            assert [e["event"] for e in seen if e.get("run") == "r-spawn"].count("done") == 1
            a.send("tasks", "c-tasks", thread=thread)
            tasks = a.reply("c-tasks")["result"]["tasks"]
            assert [(t["status"], t["text"]) for t in tasks] == [("completed", "Child finding.")], tasks
            assert text(a.turn("r-after", "hello", thread=thread)) == "Local reply."
            a.close()
            # Warm: the process that was initialised receives the first prompt, once.
            log.unlink()
            a = Adapter(binary, env, project, ROOST_CLAUDE_WARM="1")
            began = time.monotonic()
            a.send("prepare", "c-warm", thread="")
            a.reply("c-warm")
            times["warm ready"] = time.monotonic() - began
            pid = log.read_text().split()
            # Warming starts the conversation itself, hooks included.
            assert len(pid) == 1 and hooks.read_text().split() == ["ran", "ran"]
            time.sleep(2)
            rss = int(subprocess.run(["/bin/ps", "-o", "rss=", "-p", pid[0]], capture_output=True, text=True).stdout)
            sessions = list((config / "projects").rglob("*.jsonl"))
            began = time.monotonic()
            events = a.turn("r-warm", "hello")
            times["warm first reply"] = time.monotonic() - began
            assert text(events) == "Local reply." and log.read_text().split() == pid
            assert len(list((config / "projects").rglob("*.jsonl"))) == len(sessions) + 1, "warming wrote a transcript"
            a.close()
            server.shutdown()
    finally:
        shutil.rmtree(root, ignore_errors=True)
    version = subprocess.run([cli, "--version"], capture_output=True, text=True).stdout.strip()
    print("Claude Code", version)
    for name, seconds in times.items():
        print(f"{name:18} {seconds * 1000:7.0f} ms")
    print(f"{'idle warm process':18} {rss / 1024:7.0f} MiB RSS")
    print("Handshake, discovery by origin, confirmed settings, command by name, pending approval, child output and warm reuse OK")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(strict=True))
