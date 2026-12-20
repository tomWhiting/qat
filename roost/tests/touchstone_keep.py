#!/usr/bin/env python3
"""Keep with nothing selected means the final answer of the newest turn.

A real Roost client and the real ts binary, with an offline launcher. Roost
starts this file as its Touchstone backend. It relays every line to and from
`ts --stdio` unchanged, and for two scripted turns adds the events a provider
shows before it fails: commentary, or part of an answer. The identities are
the settled ones: `commentary-N` for commentary and `answer` for the reply,
both of kind `agent` within the run.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import threading
import time


def relay():
    real = subprocess.Popen([os.environ["TOUCHSTONE_FIXTURE_TS"], "--stdio"],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    prompts = {}

    def requests():
        for line in sys.stdin.buffer:
            packet = json.loads(line)
            if packet.get("op") == "send":
                prompts[packet["run"]] = packet["text"]
            real.stdin.write(line)
            real.stdin.flush()
        real.stdin.close()

    threading.Thread(target=requests, daemon=True).start()

    def shown(run, event, ident, text):
        frame = dict(event=event, run=run, id=ident, kind="agent", text=text)
        sys.stdout.buffer.write(json.dumps(frame).encode() + b"\n")

    for line in real.stdout:
        event = json.loads(line)
        run = event.get("run")
        prompt = prompts.get(run, "")
        if event.get("event") == "error" and prompt.startswith("commentary"):
            shown(run, "delta", "commentary-1", "Look")
            shown(run, "delta", "commentary-1", "ing")
            shown(run, "item", "commentary-1", "Looking")
        elif event.get("event") == "error" and prompt.startswith("partial"):
            shown(run, "delta", "answer", "half")
            shown(run, "delta", "answer", " an ans")
        elif event.get("event") == "item" and prompt.startswith("long"):
            # Enough commentary to push the prompt out of what a view retains.
            for n in range(1, 10):
                shown(run, "item", f"commentary-{n}", "x" * 32000)
        sys.stdout.buffer.write(line)
        sys.stdout.buffer.flush()
    sys.exit(real.wait())


if sys.argv[1:] == ["--stdio"]:
    relay()

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, cli, directory, env

LAUNCHER = """#!/bin/sh
printf '%s\\n' "$1" >> "$HOME/calls"
case "$1" in
    *stop) printf 'half an ans'; exit 1 ;;
    *) printf 'answer to %s' "$1" ;;
esac
"""


def client(*args):
    return cli("--provider", "touchstone", *map(str, args))


def state(wanted, timeout=10):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        slot = json.loads(client("list", "--json"))["slots"][0]
        if slot["state"] == wanted:
            return slot["thread"]
        time.sleep(.03)
    raise AssertionError((wanted, client("show", 1)))


def refused(*args):
    reply = subprocess.run([binary, "--provider", "touchstone", *map(str, args)],
                           cwd=directory, env=env, capture_output=True, timeout=10)
    assert reply.returncode != 0 and not reply.stdout, (args, reply)
    return reply.stderr.decode()


def items():
    rows = map(json.loads, client("events", 1, "--once").splitlines())
    return [row for row in rows if row["event"] == "item"]


def kept(reply):
    word, ident = reply.split()
    assert word == "Kept" and len(ident) == 40, reply
    return ident


def pinned():
    rows = client("touchstone", 1, "list").splitlines()[1:]
    return [row.split()[0] for row in rows if " pinned " in row]


def body(ident):
    head, text = client("touchstone", 1, "open", ident).split("\n", 1)
    assert head == "Touchstone " + ident
    return text


def test(ts):
    home = directory / "private"
    launcher = directory / "launcher"
    home.mkdir(mode=0o700)
    launcher.write_text(LAUNCHER)
    launcher.chmod(0o700)
    env.update(HOME=str(directory), TOUCHSTONE_HOME=str(home), TOUCHSTONE_AGENT=str(launcher),
               ROOST_TOUCHSTONE=str(Path(__file__).resolve()), TOUCHSTONE_FIXTURE_TS=str(ts))
    client("ask", "first")
    thread = state("ready")
    first = kept(client("touchstone", 1, "keep"))
    assert body(first) == "answer to first"
    assert pinned() == [first]
    repo = home / "sessions" / thread / "prime"

    for prompt, visible in (("partial then stop", "half an ans"),
                            ("commentary then stop", "Looking")):
        client("send", 1, prompt)
        state("error")
        assert visible in client("show", 1)
        # The failed turn left text under the answer's own key.
        assert any(p.read_text() == "half an ans" for p in repo.glob("*/*/*/*.md"))
        error = refused("touchstone", 1, "keep")
        # Nothing was bound, and least of all the earlier turn's answer.
        assert pinned() == [first], (prompt, error)
        assert client("touchstone", 1, "preview") == client("touchstone", 1, "open", first)
        assert "nothing kept" in error, error
    # Choosing the failed turn's partial text by hand does not make it an
    # answer. The view shows exactly the bytes on record under that key.
    partial, = [row for row in items() if row["id"] == "answer" and row["text"] == "half an ans"]
    error = refused("touchstone", 1, "keep", partial["local"])
    assert "nothing kept" in error and pinned() == [first], error
    # Its prompt, and the answer of the earlier turn, are still choices.
    asked, = [row for row in items() if row["kind"] == "you" and row["text"] == "partial then stop"]
    again = kept(client("touchstone", 1, "keep", asked["local"]))
    assert body(again) == "partial then stop" and pinned() == [again, first]

    view = Terminal("--provider", "touchstone", "attach", "1")
    view.expect(b"Looking")
    view.send(b"\x17ckeep as touchstone\r")
    view.expect(b"nothing kept", plain=True)
    view.detach()
    assert pinned() == [again, first]

    # A person can still choose the earlier answer themselves.
    chosen = kept(client("touchstone", 1, "keep", "2"))
    assert body(chosen) == "answer to first" and pinned() == [chosen, again, first]

    client("send", 1, "last")
    state("ready")
    view = Terminal("--provider", "touchstone", "attach", "1")
    view.expect(b"answer to last")
    view.send(b"\x17ckeep as touchstone\r")
    view.expect(b"Kept")
    view.send(b"\x1b")
    view.expect(b"answer to last")
    newest = pinned()[0]
    view.send(b"\x17ctouchstone history\r")
    view.expect(b"pinned", plain=True)
    # Choosing a row reads it. Nothing is sent to a model.
    view.send(b"\r")
    view.expect(b"Touchstone " + newest.encode(), plain=True)
    view.send(b"\x1b")
    view.expect(b"answer to last")
    view.detach()
    assert body(newest) == "answer to last" and pinned() == [newest, chosen, again, first]

    # The history's own pages, a dated path and a saved revision.
    page = client("touchstone", 1, "messages").splitlines()
    assert page[0] == str(repo.resolve()) and len(page) > 4, page
    document, = [p for p in repo.glob("*/*/*/*.md") if p.read_text() == "answer to last"]
    dated = document.relative_to(repo).as_posix()
    passage = kept(client("touchstone", 1, "keep", dated + ":10..14"))
    assert body(passage) == "last"
    saved = client("touchstone", 1, "append", passage, newest).splitlines()
    assert saved[0].startswith("Saved ") and saved[1] == str(repo.resolve() / dated), saved
    assert document.read_text() == "answer to lastlast"
    assert body(newest) == "answer to last", "a kept reference changed"

    # What this backend does not do, it says by name, and binds nothing.
    count = len(pinned())
    for action in ("work", "agent", "cancel", "accept", "decline"):
        error = refused("touchstone", 1, f"{action} {newest}")
        assert f"Touchstone does not offer {action}" in error, error
    assert "No unsent draft" in refused("touchstone", 1, "draft")
    assert "Expected list, open, preview, keep" in refused("touchstone", 1, "publish")
    refused("touchstone", 1, "keep", "99")
    refused("touchstone", 1, "open", "0" * 40)
    assert len(pinned()) == count
    # No reference request reached the launcher.
    assert (directory / "calls").read_text().splitlines() == [
        "first", "partial then stop", "commentary then stop", "last"]

    # A long turn pushes its own prompt and the earlier turns out of the
    # window the host holds, into its file of earlier entries. None leaves
    # the conversation, and Keep with nothing selected still finds the
    # newest answer.
    client("send", 1, "long question")
    state("ready")
    shown = items()
    assert shown[0]["kind"] == "system" and shown[0]["text"].endswith(
        "earlier entries are not shown here · the terminal view and the export reach them]"), shown[0]
    assert not [row for row in shown if row["text"] == "long question"], "the prompt is still held"
    exported = [json.loads(row) for row in client("export", 1).splitlines()]
    assert len([row for row in exported if row["kind"] == "you"]) == 5, "a prompt left the conversation"
    assert [row for row in shown if row["text"] == "answer to long question"]
    evicted = kept(client("touchstone", 1, "keep"))
    assert body(evicted) == "answer to long question"
    view = Terminal("--provider", "touchstone", "attach", "1")
    view.expect(b"answer to long question")
    view.send(b"\x17ckeep as touchstone\r")
    view.expect(b"Kept")
    view.detach()
    assert body(pinned()[0]) == "answer to long question" and len(pinned()) == count + 2
    # An answer that has left the window is still kept by its number, read
    # from the file.
    early = kept(client("touchstone", 1, "keep", "2"))
    assert body(early) == "answer to first"
    count = len(pinned())
    # A view names the generation it has seen, selection or not. One that
    # is behind keeps nothing.
    error = refused("touchstone", 1, f"{thread}\tkeep 1@")
    assert "Conversation or selection changed" in error and len(pinned()) == count, error

    # The backend offered these actions in its greeting. Roost only asked.
    assert "references" in client("capabilities").split()
    assert not list((directory / ".roost").glob("touchstone-*"))
    print("Touchstone keep, open, list, preview, messages, append, refusal after a failed turn "
          "and keep after a long turn OK")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test(Path(sys.argv[1]).resolve(strict=True))
    finally:
        try:
            cli("--provider", "touchstone", "stop", "--force",
                ok=(directory / ".roost/host.sock").exists())
        finally:
            shutil.rmtree(directory)
