#!/usr/bin/env python3
"""Keep with nothing selected means the final answer of the newest turn.

A real Roost client and the real ts binary, with an offline launcher. Roost
starts this file as its Touchstone backend. It relays every line to and from
`ts --stdio` apart from one broken reply and one gated save. For two scripted turns
it adds the events a provider shows before it fails: commentary, or part of an answer. The identities are
the settled ones: `commentary-N` for commentary and `answer` for the reply,
both of kind `agent` within the run.
"""
import fcntl
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import threading
import time


def relay():
    real = subprocess.Popen([os.environ["TOUCHSTONE_FIXTURE_TS"], "--stdio"],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            env=dict(os.environ, PATH=os.environ['HOME'] + ':' + os.environ['PATH']))
    prompts = {}
    bad_ack = Path(os.environ["TOUCHSTONE_FIXTURE_BAD_ACK"])

    def requests():
        for line in sys.stdin.buffer:
            packet = json.loads(line)
            if packet.get("op") == "send":
                prompts[packet["run"]] = packet["text"]
            # Do not forward this one revision. A truncated decode would say
            # it had been saved even though the worker never saw it.
            if packet.get("action") == "revise" and bad_ack.exists():
                bad_ack.unlink()
                reply = dict(event="control", run=packet["run"],
                             result="Saved " + "a" * 40 + "\ud800not confirmed")
                sys.stdout.buffer.write(json.dumps(reply).encode() + b"\n")
                sys.stdout.buffer.flush()
                continue
            if packet.get("action") == "revise":
                # The test releases this lock after seeing the old baseline.
                with bad_ack.with_name("save-gate").open("a+b") as gate:
                    fcntl.flock(gate, fcntl.LOCK_SH)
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


def state(wanted, timeout=10, number=1):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        slots = json.loads(client("list", "--json"))["slots"]
        slot, = [row for row in slots if row["slot"] == number]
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
               ROOST_TOUCHSTONE=str(Path(__file__).resolve()), TOUCHSTONE_FIXTURE_TS=str(ts),
               TOUCHSTONE_FIXTURE_BAD_ACK=str(directory / "bad-ack"))
    copy = directory / 'mock-copy'
    copy.write_text('#!/bin/sh\ncat > "$HOME/clipboard"\n')
    copy.chmod(0o700)
    env['ROOST_COPY'] = str(copy)
    speech = directory / 'mock-dictate'
    speech.write_text('#!/bin/sh\ntouch "$HOME/dictated"\nprintf "hidden typing"\n')
    speech.chmod(0o700)
    env['ROOST_STT'] = str(speech)
    clipboard = directory / 'clipboard'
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
    view.send(b"private draft")
    view.expect(b"private draft")
    # A selected draft must not accidentally resolve to the latest reply.
    view.send(b"\x17e\x17g")
    view.expect(b"Select conversation text first", plain=True)
    assert pinned() == [chosen, again, first]
    view.send(b"\x1b")
    view.expect(b"private draft", plain=True)
    view.send(b"\x17g")
    view.expect(b"Kept")
    view.send(b"\x1b")
    view.expect(b"answer to last")
    newest = pinned()[0]
    view.send(b"\x17v")
    view.expect(b"pinned", plain=True)
    # Choosing a row reads it. Nothing is sent to a model.
    view.send(b"\r")
    view.expect(b"Touchstone " + newest.encode(), plain=True)
    view.send(b"\x1b")
    view.expect(b"private draft", plain=True)
    view.send(b"\x15")
    view.detach()
    assert body(newest) == "answer to last" and pinned() == [newest, chosen, again, first]

    # Mark a visible subrange, not the whole message or the draft.
    from tools import View
    view = View("--provider", "touchstone", "attach", "1")
    view.until("answer to last")
    row, start = view.find("answer to last")
    a, b = start + 10, start + 13
    view.send(f"\x1b[<0;{a};{row}M\x1b[<32;{b};{row}M\x1b[<0;{b};{row}m".encode())
    view.until("Ctrl-W g keep")
    before = (directory / 'calls').read_bytes()
    view.send(b'/comment Why last / not first?  \r')
    view.until('Comment saved')
    comment = pinned()[0]
    assert body(comment) == 'last\nWhy last / not first?'
    note, = [p for p in repo.glob('*/*/*/*.md') if p.read_bytes() == b'Why last / not first?  ']
    assert (directory / 'calls').read_bytes() == before
    view.press(b'\x1b')
    view.send(b'/comment unselected\r')
    view.until('Select conversation text first')
    assert pinned()[0] == comment
    view.press(b'\x15')
    row, start = view.find('answer to last')
    a, b = start + 10, start + 13
    view.send(f"\x1b[<0;{a};{row}M\x1b[<32;{b};{row}M\x1b[<0;{b};{row}m".encode())
    view.until('Ctrl-W g keep')
    view.press(b"\x17g")
    view.until("Kept")
    assert body(pinned()[0]) == "last"
    view.detach()

    # An ordinary editor save is independent of the immutable comment.
    note.write_text('A revised question.')
    # The history's own pages, a dated path and a saved revision.
    page = client("touchstone", 1, "messages").splitlines()
    assert body(comment) == 'last\nWhy last / not first?'
    assert note.read_text() == 'A revised question.'
    assert page[0] == str(repo.resolve()) and len(page) > 4, page
    # The picker can edit just the note. The chat draft is independent, and
    # Enter and pasted commands remain Markdown rather than chat operations.
    view = View('--provider', 'touchstone', 'attach', '1')
    view.until('answer to last')
    # Cold client: only the *working file* now contains this phrase. An
    # empty history search should lead to a private lookup, not import it.
    def tip():
        return subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=repo, env=env)
    prior = tip()
    view.send(b'\x06revised question')
    view.until('/comments TEXT')
    view.press(b'\x1b')
    view.send(b'/comments revised question\r')
    view.until('current · A revised question.')
    view.send(b'\r')
    screen = view.until('Current note ' + comment)
    assert 'A revised question.' in screen and '[Save]' not in screen and tip() == prior
    view.click('o original')
    screen = view.until('Touchstone ' + comment)
    assert 'Pinned version' in screen and 'Why last / not first?' in screen
    assert 'A revised question.' not in screen and tip() == prior
    view.send(b'w')
    assert 'A revised question.' in view.until('Current note ' + comment) and tip() == prior
    view.press(b'\x1b')
    view.send(b':comments\r')
    view.until('original notes, working files and passages')
    view.send(b'Why last\r')
    view.until('original · Why last / not first?')
    view.press(b'\r')
    view.until('Touchstone ' + comment)
    view.press(b'\x1b')
    assert (directory / 'calls').read_bytes() == before and tip() == prior
    view.send(b'continue this later')
    view.until('continue this later')
    view.send(b'\x17v')
    view.until('pinned')
    view.press(b'comment', b'\r')
    view.until('Touchstone ' + comment)
    view.click('edit current note')
    view.until('A revised question.')
    # A second, default-layout view can edit independently. Its unsaved
    # text and base must not track a save made by the first client.
    del env['ROOST_LAYOUT']
    peer = View('--provider', 'touchstone', 'attach', '1')
    env['ROOST_LAYOUT'] = 'classic'
    peer.until('answer to last')
    peer.send(('/longhand edit ' + comment + '\r').encode())
    peer.until('A revised question.')
    peer.send(b'\x15second view draft')
    peer.until('second view draft')
    # A mouse drag selects document cells, not the chat behind the editor.
    row, start = view.find('revised')
    view.send(f'\x1b[<0;{start};{row}M\x1b[<32;{start+6};{row}M\x1b[<0;{start+6};{row}m'.encode())
    view.send(b'\x19')
    view.until('Copied selection')
    assert clipboard.read_bytes() == b'revised'
    # A click into the reader and back must preserve exactly this drag.
    view.click('[View saved]')
    assert 'A revised question.' in view.until('Read only')
    view.send(b'\x15\x1b[200~/new\x1b[201~\r\x1b[18~\x1b[19~\x1bOS\x19')
    view.click('[Edit]')
    assert 'Copied selection' in view.until('[Save]') and clipboard.read_bytes() == b'revised'
    view.send('new 🌋'.encode())
    view.until('A new 🌋 question.')
    view.send(b'\x1b[15~')  # F5 never substitutes the old revision for unsaved text.
    view.until('Save the note before copying its ID')
    assert clipboard.read_bytes() == b'revised'
    view.send(b'\x1b[18~')  # F7 undo the single replacement, including UTF-8.
    view.until('A revised question.')
    view.send(b'\x1b[19~')  # F8 redo.
    view.until('A new 🌋 question.')
    view.send(b'\x05')  # End of note.
    view.send(b'\r\x1b[200~/new\n  second line  \x1b[201~')
    view.until('second line')
    (directory / 'bad-ack').touch()
    view.send(b'\x1bOS')
    screen = view.until('invalid reference reply')
    assert 'Modified' in screen and 'second line' in screen
    assert note.read_text() == 'A revised question.' and not (directory / 'bad-ack').exists()
    initial = re.search('Modified  ([0-9a-f]{40})', screen)[1]
    with (directory / 'save-gate').open('ab') as gate:
        fcntl.flock(gate, fcntl.LOCK_EX)
        view.send(b'\x1bOS')  # F4 saves without closing.
        view.until('Saving…')
        view.send(b'\x1b[200~later edits\x1b[201~\x1bOR')  # F3 while saving
        screen = view.until('Baseline ' + initial)
        assert 'Saving…' in screen and 'A revised question.' in screen and 'later edits' not in screen
    screen = view.until('more edits not saved')
    revised = re.search('Saved ([0-9a-f]{40})', screen)[1]
    assert 'Baseline ' + revised in screen and 'second line' in screen and 'later edits' not in screen
    view.send(b'\x1bOR')
    view.until('later edits')
    view.send(b'\x1b[18~')
    view.until('Markdown  ' + revised)
    expected = 'A new 🌋 question.\n/new\n  second line  '.encode()
    assert note.read_bytes() == expected
    view.click('[Copy ID]')
    view.until('Copied saved ID')
    assert clipboard.read_text() == revised
    peer.click('[Save]')
    assert 'second view draft' in peer.until('Note changed')
    peer.click('[View saved]')
    screen = peer.until('Baseline ' + initial)
    assert 'A revised question.' in screen and 'Note changed' in screen and 'second view draft' not in screen
    peer.send(b'\x1b[17~\x13\x04\x15')  # No conflict-copy, save, detach or delete.
    peer.press(b'\x1b')
    screen = peer.until('[Save a copy]')
    assert 'second view draft' in screen and 'Note changed' in screen and 'Esc again' not in screen
    peer.send(b'\x04')  # Ctrl-D must not bypass unsaved-note protection.
    peer.until('second view draft')
    peer.press(b'\x1b')
    peer.until('Esc again')
    peer.press(b'\x1b')
    peer.until('answer to last')
    peer.detach()
    assert note.read_bytes() == expected
    assert body(comment) == 'last\nWhy last / not first?'
    view.press(b'\x1b')
    view.until('continue this later')
    view.press(b'\x15')
    # Return from the original selection. Merely reading the link must
    # neither add a binding nor silently open the current draft instead.
    kept_before = pinned()
    row, start = view.find('answer to last')
    a, b = start + 10, start + 13
    view.send(f'\x1b[<0;{a};{row}M\x1b[<32;{b};{row}M\x1b[<0;{b};{row}m'.encode())
    view.until('Ctrl-W g keep')
    view.send(b'/comments\r')
    view.until('Comments on selection')
    view.send(b'\r')
    view.until('Touchstone ' + comment)
    assert 'Why last / not first?' in view.text() and pinned() == kept_before
    view.press(b'\x1b')
    view.send(('/longhand edit ' + comment + '\r').encode())
    view.until('second line')
    # Scrolling is not editing and text resembling a footer is inert.
    view.send(b'\x1b[200~\n[Save]' + b'\nrow' * 30 + b'\nlast row\x1b[201~')
    view.until('last row')
    view.mouse(4, 4, 64)
    assert 'last row' not in view.text()
    view.send(b'\x1b[5~' * 2)
    view.until('A new 🌋 question.')
    view.click('[Save]')  # First occurrence is in the document.
    assert 'Modified' in view.text() and note.read_bytes() == expected
    view.send(b'\x1b[6~' * 2)
    view.until('last row')
    view.click('[Undo]')
    view.until('second line')
    assert 'Modified' not in view.text()
    view.send(b'\x15another draft')
    view.until('another draft')
    note.write_text('Someone else changed it.')
    view.send(b'\x13')
    view.until('Note changed')
    assert 'another draft' in view.text() and note.read_text() == 'Someone else changed it.'
    view.click('[Save a copy]')  # F6 explicitly saves a separate copy.
    view.until('Saved copy ')
    assert note.read_text() == 'Someone else changed it.'
    assert body(pinned()[0]) == 'another draft'
    view.press(b'!')
    view.press(b'\x1b')
    view.until('Esc again')
    view.press(b'\x1b')
    view.until('answer to last')
    view.detach()
    assert body(pinned()[0]) == 'another draft'
    assert (directory / 'calls').read_bytes() == before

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
        assert f"Longhand does not offer {action}" in error, error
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

    # Neither save rewrites the other reference. Only explicit assignments
    # can deliver either version to an offline worker.
    def session(*args, data=None):
        source = dict(stdin=subprocess.DEVNULL) if data is None else dict(input=data)
        return subprocess.check_output([ts, *args], env=dict(env, TOUCHSTONE_HISTORY=str(repo)),
                                       cwd=directory, timeout=10, **source)

    source, directions = session('members', comment).decode().splitlines()
    assert session('text', source) == b'last'
    assert session('text', directions) == b'Why last / not first?  '
    assert session('text', revised) == expected
    calls = (directory / 'calls').read_bytes()
    for chosen_id, wording in [(directions, b'Why last / not first?  '), (revised, expected)]:
        assignment = session('agent', '--anchor', source, '--instructions', chosen_id,
                             '--', 'Check the passage.').decode().strip()
        limit = time.monotonic() + 10
        while True:
            row, = json.loads(session('show', assignment))['items']
            if row['status'] != 'unknown':
                break
            assert time.monotonic() < limit, row
            time.sleep(.05)
        submitted = wording + b'\n\n---\n\nCheck the passage.'
        assert row['status'] == 'done' and row['text'].encode() == b'answer to ' + submitted, row
        assert (directory / 'calls').read_bytes() == calls + submitted + b'\n'
        calls += submitted + b'\n'

    # The editor limit is measured in Markdown bytes, not terminal cells
    # or escaped JSON bytes. Exercise both sides through the default layout.
    del env['ROOST_LAYOUT']
    wrapped = ('界🌋' * 30 + 'after wrap\n').encode()
    prefix = (b'\tMarkdown  \r\n' + wrapped + b'"\\ ' * 35000).ljust(128 * 1024 - 4, b'x')
    raw = prefix + b'tail'
    original = session('text', '-', data=raw).decode().strip()
    view = View('--provider', 'touchstone', 'attach', '1')
    view.until('answer to long question')
    # A new document starts local, not as a synthetic comment or chat turn.
    previous = tip()
    view.send(b'/note selection\r')
    view.until('Highlight text first')
    view.press(b'\x15')
    view.send(b'hold this draft')
    view.until('hold this draft')
    view.send(b'\x17cnew markdown note\r')
    view.until('New note · not saved')
    view.send(b'\x1bOS')
    view.until('Empty note')
    view.send(b'unpublished\x1bOR!')
    screen = view.until('unpublished!')
    assert 'No saved revision' in screen and '[View saved]' not in screen
    view.press(b'\x1b')
    view.until('Esc again')
    view.press(b'\x1b')
    view.until('hold this draft')
    assert tip() == previous
    view.press(b'\x15')
    # Reject only the binding update after a real first save. This Git
    # wrapper is visible to the worker alone and removed before the retry.
    shim = directory / 'git'
    shim.write_text('''#!/bin/sh
case " $* " in
    *" update-ref --no-deref --stdin "*)
        if [ "$(/usr/bin/git rev-parse HEAD)" != "''' + previous.decode().strip() + '''" ]; then
            cat >/dev/null
            exit 73
        fi ;;
esac
exec /usr/bin/git "$@"
''')
    shim.chmod(0o700)
    view.send(b'/note\r')
    view.until('New note · not saved')
    view.send(b'unlisted text\x1bOS')
    failed = view.until('saved but not listed')
    shim.unlink()
    unlisted = tip().decode().strip()
    assert unlisted in failed and session('text', unlisted) == b'unlisted text'
    view.send(b'!\x1bOS\x13')  # F4 and Ctrl-S must not repeat new-note.
    screen = view.until('Check history')
    assert 'unlisted text!' in screen and '[View saved]' not in screen
    view.click('[Copy reported ID]')
    view.until('Copied reported ID')
    assert clipboard.read_text() == unlisted and tip().decode().strip() == unlisted
    restored = session('bind', unlisted).decode().strip()
    assert session('members', restored).decode().splitlines() == [unlisted]
    assert body(restored) == 'unlisted text'
    view.press(b'\x1b')
    view.until('Esc again')
    view.press(b'\x1b')
    view.until('answer to long question')
    previous = tip()
    row, start = view.find('answer to long question')
    a, b = start + 10, start + 13
    view.send(f'\x1b[<0;{a};{row}M\x1b[<32;{b};{row}M\x1b[<0;{b};{row}m'.encode())
    view.until('Ctrl-W g keep')
    view.send(b'/note selection\r')
    assert 'long' in view.until('New note · not saved')
    view.send(' 🌋\r/new  '.encode())
    view.until('/new')
    assert tip() == previous
    view.send(b'\x1b[Z')
    view.until('Note actions')
    view.send(b's')
    first_save = re.search('Saved ([0-9a-f]{40})', view.until('Saved '))[1]
    saved_body = 'long 🌋\n/new  '.encode()
    assert session('text', first_save) == saved_body
    group = pinned()[0]
    assert session('members', group).decode().splitlines() == [first_save]
    view.send(b'v2')
    view.until('Modified')
    view.click('[Actions]')
    view.until('Note actions')
    view.click('s Save')
    next_save = re.search('Saved ([0-9a-f]{40})', view.until('Saved '))[1]
    assert session('text', next_save) == saved_body + b'v2'
    assert session('text', first_save) == saved_body and pinned()[0] == group
    view.press(b'\x1b')
    view.until('answer to long question')
    assert (directory / 'calls').read_bytes() == calls
    view.send(f'/longhand edit {original}\r'.encode())
    view.until('[Save]')
    view.send('🌋'.encode())
    view.until('nothing inserted')
    view.send(b'\x1bOS')
    view.until('Saved ' + original)
    view.send(b'\x7f' * 4 + '🌋'.encode())
    view.until('Modified')
    view.send(b'\x1bOR')
    screen = view.until('Baseline ' + original)
    assert 'Read only' in screen and '界🌋' in screen and 'after wrap' in screen
    assert '\n' in screen[screen.index('界🌋'):screen.index('after wrap')]
    view.send(b'\x1b[F')
    view.until('tail')
    view.send(b'\x1bOR')
    assert '🌋' in view.until('Modified')
    view.send(b'\x1bOS')
    latest = re.search('Saved ([0-9a-f]{40})', view.until('Saved '))[1]
    assert session('text', original) == raw
    assert session('text', latest) == prefix + '🌋'.encode()
    view.press(b'\x1b')
    too_long = session('text', '-', data=raw + b'x').decode().strip()
    view.send(f'/longhand edit {too_long}\r'.encode())
    view.until('128 KiB')
    view.press(b'\x1b')
    view.detach()
    assert session('text', too_long) == raw + b'x'
    assert (directory / 'calls').read_bytes() == calls

    # Come back through a new host: no copied comment ID, no surviving
    # selection or picker, and no assumption about the binding's position.
    client('stop')
    deadline = time.monotonic() + 5
    while (directory / '.roost/host.sock').exists():
        assert time.monotonic() < deadline, 'old private host still present'
        time.sleep(.03)
    view = View('browse', 'longhand')
    view.until('long question')
    view.press(b'\r')
    header = view.until('answer to long question').splitlines()[0]
    assert 'longhand' in header and 'touchstone' not in header, header
    view.send(b'\x17copen notes\r')
    view.until('pinned · Note ' + first_save[:12])
    view.press(b'\x1b')
    view.send(b' n')  # Space, then n on a Longhand host.
    view.until('pinned · Note ' + first_save[:12])
    view.press(first_save[:12].encode(), b'\r')
    assert 'not the working file' in view.until('Touchstone ' + group)
    prior = tip()
    view.click('w working file')
    screen = view.until('Current note ' + group)
    assert 'Working file · read only' in screen and '/new  v2' in screen
    view.send(b'\x1bOR')
    view.until('Esc back to chat')
    view.send(b'\x1bOS')
    view.until('Esc back to chat')
    view.send(b'o')
    screen = view.until('Touchstone ' + group)
    assert not (directory / 'dictated').exists()
    assert '/new  v2' not in screen and tip() == prior
    view.send(b'e')
    view.until('/new  v2')
    view.press(b'\x1b')
    view.until('answer to long question')
    view.send(b'/comments Someone else\r')
    view.until('current · Someone else changed it.')
    view.press(b'\r')
    matched = view.until('Working file · read only')
    assert 'Someone else changed it.' in matched and 'Current note ' + comment in matched
    view.send(b'e')
    assert 'Someone else changed it.' in view.until('[Save]')
    view.press(b'\x1b')
    view.detach()
    # Browse can leave a fresh draft in slot 1 and restore into another.
    slots = json.loads(client('list', '--json'))['slots']
    assert sum(row['thread'] == thread for row in slots) == 1
    assert session('members', comment).decode().splitlines() == [source, directions]
    assert session('text', directions) == b'Why last / not first?  '
    assert (directory / 'calls').read_bytes() == calls

    # Rendered copying does not invent hidden delimiters. Select in Plain
    # text to preserve them. Neither opening writes a file or starts a turn.
    slot, = [row['slot'] for row in slots if row['thread'] == thread]
    client('send', slot, 'Keep **blue** lights.')
    # A streamed answer can be visible before its Git revision is durable.
    assert state('ready', number=slot) == thread
    view = View('--provider', 'touchstone', 'attach', str(slot))
    view.until('answer to Keep blue lights.')
    prior = tip()
    for text in ('Keep blue lights.', 'Keep **blue** lights.'):
        if '**' in text:
            view.press(b'\x1b[20~')  # F9
            view.until('Plain text')
        row, start = view.find('answer to ' + text)
        a, b = start + 10, start + 9 + len(text)
        view.send(f'\x1b[<0;{a};{row}M\x1b[<32;{b};{row}M\x1b[<0;{b};{row}m'.encode())
        view.until('/note selection')
        view.send(b'/note selection\r')
        screen = view.until('New note · not saved')
        assert text in screen, screen
        if '**' not in text:
            assert 'before selecting for source' in screen, screen
        view.press(b'\x1b')
        view.until('Esc again')
        view.press(b'\x1b')
        view.until('answer to ' + text)
    view.detach()
    assert tip() == prior, subprocess.check_output(['git', 'log', '--oneline', prior.decode().strip() + '..HEAD'], cwd=repo, env=env)
    assert (directory / 'calls').read_bytes() == calls + b'Keep **blue** lights.\n', (directory / 'calls').read_bytes()[len(calls):]

    # The backend offered these actions in its greeting. Roost only asked.
    assert "references" in client("capabilities").split()
    assert not list((directory / ".roost").glob("touchstone-*"))
    print("Longhand cold return, standalone note, selection copy, read-only preview, broken save refusal, edit, conflict copy, both instruction revisions, "
          "keep, open, list, preview, messages, append, refusal after a failed turn "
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
