"""Exercise the actual composer, provider catalog, trace and cursor on a private PTY."""
import json
import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
import shutil
from smoke import cli, check, directory, env, root, Terminal


def live_edits():
    old=env.copy()
    (directory/"stream").symlink_to(root/"tests/helper.py")
    env.update(ROOST_STT=str(directory/"stream"),ROOST_COPY=str(directory/"copy"))
    try:
        cli("ask","seed")
        check(1,"Completed seed")
        t=Terminal("attach","1")
        t.expect(b"1/1")
        t.send(b" d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\x01"+b"\x1b[1;2C"*5+b"blue")
        t.expect("blue café".encode(),plain=True)
        t.send(b"\x17d")
        t.expect(b"Dictated into slot 1")
        t.send(b"\x17e\x19")
        t.expect(b"Copied")
        assert json.loads((directory/"copy.json").read_text())["text"]=="blue café on Tuesday"
        assert "Tuesday" not in cli("show","1")
        t.send(b"replace me")
        t.expect(b"replace me",plain=True)
        t.send(b"\x1b[<0;12;20M\x1b[<32;13;20M\x1b[<0;13;20mthis")
        t.expect(b"replace this",plain=True)
        t.send(b"\x15\x17d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\x1b")
        t.expect(b"Dictation cancelled")
        # Enter drains the recognizer, including words missing from partials.
        # Repeated Enter during drain must send the final draft only once.
        hold = directory/"hold-final"
        hold.touch()
        t.send(b"prefix: \x17d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\r\r")
        t.expect(b"Transcribing")
        assert "prefix:" not in cli("show","1")
        hold.unlink()
        final = "prefix: Green café on Tuesday"
        t.expect(("Completed "+final).encode(),plain=True)
        assert cli("show","1").count(final) == 2,cli("show","1")
        # A failed final must preserve the partial, and never send it.
        failure = directory/"fail-final"
        failure.touch()
        t.send(b"unsent \x17d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\r")
        t.expect(b"Final recognition failed")
        t.send(b"!")
        t.expect("unsent green café!".encode(),plain=True)
        assert "unsent" not in cli("show","1")
        failure.unlink()
        # Editing after Enter withdraws the pending send.
        hold.touch()
        t.send(b"\x15edit \x17d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\r")
        t.expect(b"Transcribing")
        t.send(b"!")
        t.expect("green café!".encode(),plain=True)
        hold.unlink()
        t.expect(b"Dictated into slot 1")
        assert "edit " not in cli("show","1")
        hold.touch()
        t.send(b"\x15cancelled \x17d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\r")
        t.expect(b"Transcribing to send")
        t.send(b"\x1b")
        t.expect(b"Dictation cancelled")
        hold.unlink()
        assert "cancelled" not in cli("show","1")
        (directory/"final").write_text("/new")
        t.send(b"\x15\x17d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\r")
        t.expect(b"Completed /new")
        assert len(json.loads(cli("list","--json"))["slots"]) == 1
        (directory/"final").unlink()
        second=cli("ask","two")
        check(second,"Completed two")
        t.expect(b"1/2")
        hold.touch()
        t.send(b"original \x17d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\r\t")
        t.expect(b"2/2")
        hold.unlink()
        t.expect(b"Dictated into slot 1")
        for slot in ("1",second):
            assert "original " not in cli("show",slot)
        t.send(b"\t")
        t.expect("original Green café on Tuesday".encode(),plain=True)
        # Returning before a slow helper exits must not resurrect Send.
        hold.touch()
        t.send(b"\x15returned \x17d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\r\t")
        t.expect(b"2/2")
        t.send(b"\t")
        t.expect(b"1/2")
        hold.unlink()
        t.expect(b"Dictated into slot 1")
        assert "returned " not in cli("show","1")
        t.send(b"\x15question\r")
        t.expect(b"/answer ")
        t.send(b"queued \x17d")
        t.expect("green café".encode(),plain=True)
        t.send(b"\x11")
        t.expect(b"1 queued")
        state = json.loads(cli("list","--json"))["slots"][0]
        assert state["queued"] == 1 and state["request"]
        assert "queued Green" not in cli("show","1")
        cli("reply","1",f'answer {state["request"]} blue')
        t.expect("Completed queued Green café on Tuesday".encode(),plain=True)
        t.detach()
        print("Dictation sends or queues once on final, cancellation and late edits keep drafts OK",flush=True)
        print("Editable partial speech, final reconciliation, Shift-arrow and drag replacement OK",flush=True)
    finally:
        cli("stop","--force")
        env.clear()
        env.update(old)

def interactions():
    old=env.copy()
    helper=directory/"copy"
    if not helper.exists():
        helper.symlink_to(root/"tests/helper.py")
    (directory/"tts").symlink_to(root/"tests/helper.py")
    env["ROOST_TTS"]=str(directory/"tts")
    keyfile=directory/"keys"
    keyfile.write_text("Ctrl-W z z = stash\nCtrl-Enter = send\nEnter = newline\n")
    env.update(ROOST_COPY=str(helper),ROOST_TOP="name model slot state activity",
               ROOST_BOTTOM="user help", ROOST_USER="Local")
    cli("start")
    try:
        cli("ask","private-original")
        check(1,"Completed private-original")
        cli("name","1","Rook")
        t=Terminal("attach","1")
        screen=t.expect(b"F1 help")
        assert b"Rook" in screen and b"fixture" in screen and b"Local" in screen
        assert b"\x1b[?1002h" in screen and b"\x1b[>1u" in screen
        t.send(b"\x1b[<0;3;3M\x1b[<32;6;3M\x1b[<0;6;3m")
        t.expect(b"Ctrl-Y copy selection")
        t.send(b"\x19")
        t.expect(b"Copied")
        assert json.loads((directory/"copy.json").read_text())["text"]=="priv"
        t.send(b"\x17r")
        t.expect(b"Speech finished")
        speech=json.loads((directory/"tts.json").read_text())
        assert speech["text"]=="priv", speech
        t.send(b"\x1b")
        # The indentation belongs to the line too. Cross a spacer and a
        # heading into the next message, then use the same range for speech.
        t.send(b"\x1b[<0;1;3M\x1b[<32;8;4M\x1b[<0;11;6m")
        t.expect(b"Ctrl-Y copy selection")
        t.send(b"\x19")
        t.expect(b"Copied")
        copied=json.loads((directory/"copy.json").read_text())["text"]
        assert copied=="private-original\nCompleted", copied
        t.send(b" r")
        t.expect(b"Speech finished")
        assert json.loads((directory/"tts.json").read_text())["text"]==copied
        t.send(b"\x1b")
        # Starting on a speaker's heading must not steal the drag for details.
        t.send(b"\x1b[<0;4;2M\x1b[<32;7;5M\x1b[<0;11;6m")
        t.expect(b"Ctrl-Y copy selection")
        t.send(b"\x19")
        t.expect(b"Copied")
        assert json.loads((directory/"copy.json").read_text())["text"]==copied
        t.mouse(4,2)
        t.expect(b"Message details")
        t.send(b"\x1b")
        t.expect(b"private-original")
        t.send(b"/record\r")
        t.expect(b"Timing capture")
        t.send("ab界".encode()+b"\x1b[D\x13")
        t.expect(b"1 stashed")
        t.send(b"mid\x13")
        t.expect(b"2 stashed")
        t.send(b"/na\tFinch\r")
        t.expect(b"Message Finch")
        t.send(b"\r")
        t.expect(b"Completed mid")
        t.send(b"!\x1b[13;2uhello\x1b\rworld")
        t.expect("world界".encode())
        t.send(b"\x15private-draft")
        t.expect(b"private-draft")
        t.send(b"\x17a")
        t.expect(b"Speak new replies")
        t.send(b"\x1b[<0;4;20M\x1b[<32;10;20M\x1b[<0;10;20m")
        t.expect(b"Ctrl-Y copy selection")
        t.send(b"\x19")
        t.expect(b"Copied")
        assert json.loads((directory/"copy.json").read_text())["text"]=="private"
        # Another client sends a turn while this view has selected a
        # fragment of its unsent draft. Only manual Read may speak it.
        cli("send","1","public")
        t.expect(b"Speech finished")
        speech=json.loads((directory/"tts.json").read_text())
        assert speech["text"]=="Completed public 🪶",speech
        t.send(b"\x17r")
        t.expect(b"Speech finished")
        speech=json.loads((directory/"tts.json").read_text())
        assert speech["text"]=="private" and not speech["id"],speech
        t.send(b"\x17a")
        t.mouse(3,1)
        t.expect(b"Rename agent")
        t.send(b"Kite\r")
        t.expect(b"Message Kite")
        t.send(b"\x0b")
        t.expect(b"Saved .roost/perf-")
        path,=(directory/".roost").glob("perf-*.jsonl")
        raw=path.read_text()
        assert not path.stat().st_mode & 0o077
        assert all(x not in raw for x in ["private","Kite","Finch","Rook","Completed","room-"])
        rows=[json.loads(line) for line in raw.splitlines()]
        assert rows[0]["event"]=="start" and rows[0]["paths"] is False
        frames=[row for row in rows if row["event"]=="frame"]
        assert any(r["wire_bytes"]>0 for r in frames)
        assert any(r["input_us"] is not None and r["wrapped"]==0 and r["first"] for r in frames)
        assert rows[-1]==dict(event="end",dropped=0)
        output=cli("timings")
        assert "p95" in output and "Worst input frame" in output and "complete" in output
        assert output==cli("timings",str(path))
        t.send(b"\x15/")
        t.expect(b"Browse saved threads")
        t.send(b"skills\r")
        catalog=t.expect(b"Inspect current work")
        assert b"disabled-skill" not in catalog and b"obsolete" not in catalog
        t.send(b"work\t")
        t.expect(b"/skill review-work ")
        t.send(b"check\r")
        t.expect(b"skill received")
        t.mouse(9,1)
        assert b"hidden" not in t.expect(b"Fast fixture")
        t.send(b"\x1b")
        t.expect(b"\x1b[20;4H")
        # The typed form still supports Tab completion independently.
        t.send(b"/model\r")
        t.expect(b"Fast fixture")
        t.send(b"fast\t")
        t.expect(b"/model fixture-fast")
        t.send(b"\r")
        t.expect(b"fixture-fast")
        t.send(b"question\r")
        t.expect(b"/answer ")
        t.send(b"queued-text\x11")
        t.expect(b"1 queued")
        assert "queued-text" not in cli("show","1")
        request=json.loads(cli("list","--json"))["slots"][0]["request"]
        assert request
        cli("reply","1",f"answer {request} blue")
        t.expect(b"Completed queued-text")
        check(1,"model fixture-fast")
        t.send(b"/resumee\r")
        t.expect(b"Unknown command")
        assert "resumee" not in cli("show","1")
        t.send(b"\x15/record\r")
        t.expect(b"Timing capture")
        t.detach()
        assert len(list((directory/".roost").glob("perf-*.jsonl")))==2
        env["ROOST_KEYS"]=str(keyfile)
        t=Terminal("attach","1")
        t.expect(b"Message Kite")
        t.send(b"save-me\x17zz")
        t.expect(b"1 stashed")
        t.send(b"hello\rworld\x1b[13;5u")
        t.expect(b"Completed hello")
        assert "hello\nworld" in cli("show","1")
        t.send(b"\x13\x04")
        t.expect(b"Unsaved drafts")
        t.detach()
        print("Stash, configurable keys, cursor, drag copy, custom bars, skill/model, queue, private trace OK",flush=True)
    finally:
        cli("stop","--force")
        env.clear()
        env.update(old)


def cross_pane_voice():
    old=env.copy()
    (directory/"stt").symlink_to(root/"tests/helper.py")
    env.update(ROOST_STT=str(directory/"stt"),ROOST_TTS=str(directory/"tts"))
    cli("start")
    try:
        first=cli("ask","one")
        second=cli("ask","two")
        check(first,"Completed one")
        check(second,"Completed two")
        t=Terminal("attach", first)
        t.expect(b"1/2")
        t.send(b"\x17d")
        t.expect(b"Dictating")
        # Split, focus the second pane, then collapse onto the second
        # pane. The original take must stay visible and stoppable.
        t.send(b"\x17s\x17f s\x17s")
        screen=t.expect(b"2/2")
        if b"Mic #1" not in screen:
            t.expect(b"Mic #1")
        t.send(b"visible")
        t.expect(b"visible")
        t.send(b"\x17d")
        t.expect(b"Dictated into slot 1")
        t.send(b"\x17f")
        t.expect(b"second line")
        assert "second line" not in cli("show",first)
        assert "second line" not in cli("show",second)
        t.send(b"\x15\x17d")
        t.expect(b"Dictating")
        t.send(b"\x17f\x1b")
        t.expect(b"Dictation cancelled")
        t.send(b"\x15")
        t.detach()
        print("Dictation follows its original draft across hidden panes, finish and cancel OK",flush=True)
    finally:
        cli("stop","--force")
        env.clear()
        env.update(old)


if __name__=="__main__":
    directory.mkdir(mode=0o700)
    interactions()
    live_edits()
    cross_pane_voice()
    shutil.rmtree(directory)
