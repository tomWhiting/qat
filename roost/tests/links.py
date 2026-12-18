#!/usr/bin/env python3
"""Transcript links in an isolated terminal. The open and copy helpers only record arguments."""
import json
from pathlib import Path
import shutil
import sys

if Path(sys.argv[0]).name == "open":
    Path("opened.json").write_text(json.dumps(sys.argv[1:]))
    sys.exit()

# The fixture resumes a room whose project differs from the host directory.
if sys.argv[1:] == ["app-server"]:
    for line in sys.stdin:
        req = json.loads(line)
        if "id" not in req:
            continue
        result = {}
        if req["method"] == "thread/resume":
            result = dict(thread=dict(id="saved-1", cwd=str(Path.cwd() / "other project")),
                          model="fixture", initialTurnsPage={"data": [{"items": [
                              dict(type="agentMessage", id="old",
                                   text='[Report](out/my report.html)\n"chart $(echo 1).svg"\n(https://example.test/a?x=1&y=2).')
                          ]}]})
        print(json.dumps(dict(id=req["id"], result=result)), flush=True)
    sys.exit()

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, check, cli, directory, env, root


def links():
    origin = directory / "other project"
    origin.mkdir()
    opened = directory / "opened.json"
    copied = directory / "copy.json"
    (directory / "open").symlink_to(Path(__file__).resolve())
    (directory / "copy").symlink_to(root / "tests/helper.py")
    env.update(ROOST_CODEX=str(Path(__file__).resolve()), ROOST_OPEN=str(directory / "open"),
               ROOST_COPY=str(directory / "copy"), HOME=str(directory))
    cli("start")
    try:
        n = cli("resume", "saved-1")
        check(n, "my report.html")
        t = Terminal("attach", n)
        t.expect(b"report.html")
        t.send(b"draft")
        t.expect(b"draft")
        t.mouse(15, 3)
        t.expect(b"Copy path")
        assert not opened.exists() and not copied.exists()
        t.send(b"\r")
        t.expect(b"Copied")
        assert json.loads(copied.read_text())["text"] == str(origin / "out/my report.html")
        t.mouse(6, 4)
        t.expect(b"Open in default app")
        assert not opened.exists()
        t.send(b"\x1b[B\r")
        t.expect(b"Opened")
        assert json.loads(opened.read_text()) == [str(origin / "chart $(echo 1).svg")]
        t.mouse(12, 5)
        t.expect(b"Copy URL")
        t.send(b"\r")
        t.expect(b"Copied")
        assert json.loads(copied.read_text())["text"] == "https://example.test/a?x=1&y=2"
        t.mouse(12, 5)
        t.expect(b"Copy URL")
        t.send(b"\x1b[B\r")
        t.expect(b"Opened")
        assert json.loads(opened.read_text()) == ["https://example.test/a?x=1&y=2"]
        # A drag that ends where it started still selects. Escape clears the selection.
        t.send(b"\x1b[<0;12;5M\x1b[<32;16;5M\x1b[<0;12;5m")
        t.expect(b"copy selection")
        t.send(b"\x19")
        t.expect(b"Copied")
        assert json.loads(copied.read_text())["text"] == "e"
        t.send(b"\x1b")
        t.expect(b"Message ")
        t.send(b"!")
        t.expect(b"draft!")
        t.send(b"\x15")
        t.detach()
    finally:
        cli("stop", "--force")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        links()
    finally:
        shutil.rmtree(directory)
    print("Transcript link actions, resumed project, literal arguments and selection OK")
