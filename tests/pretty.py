"""One JSON value per physical line. Check visible rows, colours and spans."""
import json
from pathlib import Path
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pager


def rows(trial, key, marker, height=12):
    body = trial.frame(key, height=height, marker=marker)
    return [pager.CSI.sub(b"", line).rstrip() for line in body.values()]


def exercise():
    path = Path("items.jsonl")
    value = {"id": [True, {"text": 'a":, } [ \\ wow'}, None], "empty": {}}
    first = json.dumps(value, separators=(",", ":")).encode()
    second = b'{"id":-0.00E+02,"id":[]}'
    path.write_bytes(first + b"\r\n" + second)
    expected = json.dumps(value, indent=2).encode().splitlines()
    with pager.run("--paging=always", path, height=12) as trial:
        assert rows(trial, b"", b"line 1")[0] == first
        assert rows(trial, b"p", b"p source") == expected + [b"{"]
        assert b"38;2;" in trial.screen.body[2]
        assert rows(trial, b"j", b"p source")[0] == expected[1]
        assert rows(trial, b"k", b"p source")[0] == b"{"
        assert rows(trial, b"2g", b"line 2")[:4] == [
            b"{", b'  "id": -0.00E+02,', b'  "id": []', b"}"]
        assert rows(trial, b"n", b"line 2")[0] == b"   2 {"
        assert rows(trial, b"p", b"p pretty")[0] == b"   2 " + second
        rows(trial, b"t", b"JSONL byte")
        assert rows(trial, b"p", b"p source")[0] == b"   2 {"
        rows(trial, b"t", b"JSONL byte")
        assert rows(trial, b"t", b"cell ")[0] == b"   2 " + second
        trial.finish()
    path.write_bytes(b'{"a": "broken\x1b]52;no\x07\n' + second)
    with pager.run("--paging=always", path, height=12) as trial:
        rows(trial, b"", b"line 1")
        body = rows(trial, b"p", b"p source")
        assert b'  "id": []' in body and b"\x1b]" not in trial.trace
        trial.finish()
    settings = Path("config")
    settings.write_text("paging=always\ntoggle_pretty=P\ntoggle_numbers=p\n")
    with pager.run("--config", settings, "-ljsonl", pipe=True, mono=True, height=12) as trial:
        trial.child.stdin.write(b'{"key": [ 1, 2 ]}\n')
        rows(trial, b"", b"live  0..18")
        assert rows(trial, b"P", b"P source")[:4] == [
            b"{", b'  "key": [', b"    1,", b"    2"]
        assert b"38;2;" not in trial.trace
        assert rows(trial, b"p", b"P source")[0] == b"   1 {"
        trial.child.stdin.close()
        rows(trial, b"", b"EOF")
        trial.finish()
    large(path)


def large(path):
    path.write_bytes(b'{}\n{"items":[{"v":"' + b',[:}' * 50000 + b'","target":12}]}')
    with pager.run("--paging=always", path, height=12) as trial:
        rows(trial, b"", b"line 1")
        rows(trial, b"p", b"p source")
        assert rows(trial, b"G", b"find  file")[-4:] == [
            b'      "target": 12', b"    }", b"  ]", b"}"]
        rows(trial, b"g", b"line 1")
        # The original position still fits after dropping optional hints.
        termios.tcsetwinsize(1, (12, 75))
        rows(trial, b"", b"line 1")
        rows(trial, b"/", b"/ ")
        match = rows(trial, b"target\r", b"match  []")
        assert match[:4] == [b'      "target": 12', b"    }", b"  ]", b"}"], match
        assert b"\x1b[7m" in trial.screen.body[1]
        trial.finish()


if __name__ == "__main__":
    pager.suite(exercise)
