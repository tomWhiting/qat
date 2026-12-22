"""A real Roost client, the real ts binary and an offline launcher."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, cli, directory, env, wait_for_daemon


def client(*args):
    return cli("--provider", "touchstone", *map(str, args))


def startup_snapshot():
    # D142: capture before stopping the host. The writer and Git are not
    # descendants of Follow. Limit probes to this fixture, never argv or env.
    try:
        writer, launcher = map(int, (directory/"launch-pids").read_text().split())
        if min(writer, launcher) <= 1:
            return "invalid launcher marker"
    except (OSError, ValueError):
        return "no launcher marker"

    report = [f"writer={writer} launcher={launcher}"]
    try:
        group = os.getpgid(writer)
    except (OSError, OverflowError):
        return report[0] + " writer unavailable"

    def probe(*args):
        try:
            return subprocess.run(args, capture_output=True, text=True, errors="replace",
                                  timeout=1).stdout
        except (OSError, subprocess.TimeoutExpired) as error:
            report.append(f"{args[0]}: {type(error).__name__}")
            return ""

    # Darwin pgrep omits zombies. The private host group also includes
    # reparented children that can hold a pipe open after Git exits.
    roots = f"{writer},{launcher}"
    select = ["-p", roots]
    if sys.platform == "darwin" and group != os.getpgrp():
        select = ["-g", str(group)]
    elif sys.platform.startswith("linux"):
        select.extend(["--ppid", roots])
    rows = probe("ps", *select, "-o", "pid,ppid,state,ucomm").splitlines()
    report.extend(rows)
    pids = ",".join(row.split()[0] for row in rows if row.lstrip()[:1].isdigit()) or roots
    # Darwin pairs PIPE device -> peer; Linux reports FIFO inode numbers.
    # Retain only known names, not paths or the contents of any descriptor.
    lsof = "/usr/sbin/lsof" if sys.platform == "darwin" else "lsof"
    files = probe(lsof, "-nP", "-a", "-p", pids, "-d", "0-63", "-Fpftaldin")
    for field in files.splitlines():
        if field.startswith("p"):
            report.append(f"pid {field[1:]}:")
        elif field.startswith("f"):
            report.append(f"  fd {field[1:]}")
        elif field.startswith("n"):
            name = Path(field[1:]).name
            if name in ("ts-turn", "ts-publish", "index.lock", "seen", "null") or name.startswith("->0x"):
                report[-1] += " " + name
        elif field[1:].strip():
            report[-1] += " " + (field[1:] if field.startswith("t") else field)
    return "\n".join(report)


def ready(timeout=10):
    deadline = time.monotonic() + timeout
    state = "not polled"
    while time.monotonic() < deadline:
        try:
            slot = json.loads(client("list", "--json"))["slots"][0]
        except subprocess.TimeoutExpired:
            state = "list timed out"
            break
        state = slot["state"]
        if state == "ready":
            (directory/"launch-pids").unlink(missing_ok=True)
            return slot["thread"]
        time.sleep(.03)
    # A turn can be waiting in the fixture's first Follow, not in Roost.
    # Preserve stage names and lengths, never file contents, before cleanup.
    markers = ("first-system", "seen", "binding", "job", "child-input",
               "child-effective", "child-result", "second-system")
    reached = {p.name: p.stat().st_size for p in (directory/name for name in markers) if p.is_file()}
    sessions = directory/"private/sessions"
    pending = any(p.is_file() for p in sessions.glob("*/prime/.git/ts-pending/**/*"))
    raise AssertionError(f"{state}, pending={pending}, {reached}\n{startup_snapshot()}")


def test():
    home = directory / "private"
    registry = directory / "registry"
    launcher = directory / "launcher"
    home.mkdir(mode=0o700)
    env.update(HOME=str(directory), TOUCHSTONE_HOME=str(home),
               ROOST_TOUCHSTONE=str(Path(sys.argv[1]).resolve(strict=True)),
               TOUCHSTONE_AGENT=str(launcher), ROOST_DEVICE_DIR=str(registry))
    (home/"settings.json").write_text(json.dumps({"system_prompt": "Only this root."}))
    (home/"profiles").mkdir()
    (home/"profiles/reviewer.md").write_text("Review just this.")
    launcher.write_text("""#!/bin/sh
set -eu
test "$PWD" = "$HOME"
test -x "$TOUCHSTONE_TOOLS"
if test -f "$TOUCHSTONE_HISTORY/.git"; then
    cat > anchor-input
    printf %s "$TOUCHSTONE_SYSTEM_PROMPT" > child-system
    printf %s "$1" > child-input
    "$TOUCHSTONE_TOOLS" --prompt </dev/null > child-effective
    "$TOUCHSTONE_TOOLS" shell '{"description":"Check child access","command":"pwd"}' </dev/null > child-result
    printf 'reviewed'
    exit
fi
test -d "$TOUCHSTONE_HISTORY/.git"
test -z "${TOUCHSTONE_PROFILE-}"
echo "$PPID $$" > launch-pids
printf %s "$TOUCHSTONE_SYSTEM_PROMPT" > "$1-system"
"$TOUCHSTONE_TOOLS" follow '{"description":"Read conversation","ref":"messages"}' > seen
if [ "$1" = first ]; then
    printf '%s' '{"system_prompt":"New sessions only."}' > "$TOUCHSTONE_HOME/settings.json"
    "$TOUCHSTONE_TOOLS" bind '{"description":"Keep the first message"}' < seen > binding
    "$TOUCHSTONE_TOOLS" agent '{"description":"Delegate review","prompt":"child","profile":"reviewer"}' < binding > job
fi
printf 'answer to %s' "$1"
""")
    launcher.chmod(0o700)
    client("ask", "first")
    thread = ready()
    assert "managed" in client("capabilities")
    assert "answer to first" in client("show", 1)
    repo = home / "sessions" / thread / "prime"
    job = json.loads((directory/"job").read_text())["ref"]
    branch = repo.parent / ("job-" + job)
    deadline = time.monotonic() + 10
    while not any(p.read_text()=="reviewed" for p in branch.glob("*/*/*/*.md")):
        assert time.monotonic() < deadline, "missing child response"
        time.sleep(.03)
    expected = (Path(__file__).resolve().parents[2]/"touchstone/tools/system.md").read_bytes() + b"\n---\n\nOnly this root."
    assert (directory/"first-system").read_bytes() == expected
    assert (directory/"child-system").read_bytes() == expected
    assert (directory/"child-effective").read_bytes() == expected + b"\n"
    assert (directory/"child-input").read_text() == "Review just this.\n\n---\n\nchild"
    assert (directory/"anchor-input").read_text().strip()
    assert any(p.read_text() == (directory/"child-input").read_text() for p in branch.glob("*/*/*/*.md"))
    result = json.loads((directory/"child-result").read_text())
    assert result["items"][0]["text"].strip() == str(directory)
    assert str(repo) == client("touchstone", 1, "path")
    assert str(repo) == cli("longhand", "1", "path")
    assert not list((directory/".roost").glob("touchstone-*"))
    assert len(json.loads((directory/"seen").read_text())["items"]) == 1
    view = Terminal("--provider", "touchstone", "attach", "1")
    view.expect(b"answer to first")
    view.detach()
    pin = client("touchstone", 1, "keep").split()[1]
    assert "answer to first" in client("touchstone", 1, "open", pin)
    def tool(verb, **args):
        raw = subprocess.check_output(
            [env["ROOST_TOUCHSTONE"], verb, json.dumps(dict(description="Check reference", **args))],
            cwd=directory, env=dict(env, TOUCHSTONE_HISTORY=str(repo)), stdin=subprocess.DEVNULL)
        return json.loads(raw)
    def member(binding):
        row, = tool("follow", ref=binding)["items"]
        ref, = [edge["ref"] for edge in row["links"] if edge["relation"] == "member"]
        return ref

    assert tool("follow", ref=member(pin))["items"][0]["text"] == "answer to first"
    passage = client("touchstone", 1, "keep", "2:7..9").split()[1]
    part = member(passage)
    assert tool("follow", ref=part)["items"][0]["text"] == "to"
    rebound = tool("bind", name="Snippet", refs=[part])["ref"]
    assert client("touchstone", 1, "open", rebound).splitlines()[1:] == ["to"]
    assert rebound in client("touchstone", 1, "list")
    assert client("touchstone", 1, "preview", rebound).splitlines()[1:] == ["to"]
    initial = json.loads((directory/"binding").read_text())["ref"]
    assert client("touchstone", 1, "open", initial).splitlines()[1:] == ["first"]
    assert len(list(repo.glob("*/*/*/*.md"))) == 2
    client("stop")
    wait_for_daemon(registry)
    env["ROOST_DEVICE_DIR"] = ""
    saved = json.loads(client("sessions", "first"))
    assert any(row["id"] == thread for row in saved["rows"]), saved
    picker = Terminal("browse", "longhand")
    picker.expect(b"first", plain=True)
    picker.send(b"\r")
    picker.expect(b"answer to first", plain=True)
    picker.detach()
    client("stop")
    client("resume", thread)
    assert ready() == thread
    assert "answer to first" in client("show", 1)
    assert not (directory/"second-system").exists()
    view = Terminal("touchstone")
    view.expect(b"answer to first")
    view.detach()
    assert "answer to first" in client("touchstone", 1, "open", pin)
    client("send", 1, "second")
    assert ready() == thread
    assert (directory/"second-system").read_bytes() == expected
    assert "answer to second" in client("show", 1)
    assert len(json.loads((directory/"seen").read_text())["items"]) == 3
    assert set(p.read_text() for p in repo.glob("*/*/*/*.md")) == {
        "first", "answer to first", "second", "answer to second"}
    assert "answer to first" in client("touchstone", 1, "open", pin)
    assert client("touchstone", 1, "open", rebound).splitlines()[1:] == ["to"]
    print("Touchstone launcher, terminal, private history, keep and resume OK")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test()
    finally:
        try:
            cli("stop", "--force", ok=(directory/".roost/host.sock").exists())
        finally:
            shutil.rmtree(directory)
