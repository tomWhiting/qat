"""Exercise JSONL from a public PTY, with source spans as the oracle."""
import json
import os
from pathlib import Path
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pager


def frame(trial, key=b"", marker=b"JSONL byte", height=7):
    body = trial.frame(key, height=height, marker=marker)
    return [pager.CSI.sub(b"", row).rstrip() for row in body.values()]


def exercise():
    path = Path("events.NdJsOn")
    path.write_bytes(b'{"v":null}\r\nbad\n{}\n{"v":""}\n')
    with pager.run("--paging=always", path, height=7) as trial:
        frame(trial, marker=b"line 1")
        rows = frame(trial, b"t", b"bytes 5..9")
        assert rows[0] == b"v" and rows[2:] == [b"null", b"malformed", b"missing", b'""'], rows
        assert frame(trial, b"n")[3] == b"2 malformed"
        assert frame(trial, b"j", b"byte 12 col 1 malformed")[2] == b"2 malformed"
        assert frame(trial, b"3g", b"byte 16 col 1 missing")[2] == b"3 missing"
        assert frame(trial, b"G", b"byte 19 col 1")[2] == b'4 ""'
        assert frame(trial, b"k", b"byte 16 col 1")[2] == b"3 missing"
        frame(trial, b"g", b"byte 0 col 1")
        assert b'{"v":null}' in frame(trial, b"\r", b"cell 5..9")[0]
        frame(trial, b"t", b"bytes 5..9")
        trial.finish()

    data = (b'{"junk":1}oops\n{"x":1e+15,"x":[2,3],"ok":true}\n'
            b'{"ok":false,"\\u0078":9}\n[1,2]')
    path.write_bytes(data)
    with pager.run("--table", "jsonl", path, height=7) as trial:
        rows = frame(trial, marker=b"malformed")
        assert b"junk" not in rows[0] and b"#2" in rows[0] and b"1e+15" in rows[3], rows
        assert rows[4].startswith(b"9 ") and b"false" in rows[4] and b"[1,2]" in rows[5], rows
        frame(trial, b"j", b"byte 15 col 1")
        at = data.index(b"[2,3]")
        frame(trial, b"l", b"bytes %d..%d" % (at, at+5))
        body = trial.frame(b"t", height=7, marker=b"cell %d..%d" % (at, at+5))
        assert b"\x1b[7m" in body[1] and b"[2,3]" in pager.CSI.sub(b"", body[1]), body[1]
        frame(trial, b"t", b"byte 15 col 2")
        frame(trial, b"/", b"/ ")
        frame(trial, b"false\r", b"match  []")
        assert b"false" in frame(trial, b"t", b"col 3")[2]
        termios.tcsetwinsize(1, (6, 24))
        assert frame(trial, b"", b"byte 47", 6)[0] == b"ok"
        trial.finish()
    corpus(path)
    changing_schema(path)
    large(path)
    live()
    retention()


def corpus(path):
    values = [b'{"v":' + v + b'}' for v in (
        b'1.000e-90', b'-0', b'"\\uD800"', b'["a",{}]', b'false', b'0.0',
        b'00', b'+1', b'.5', b'1E+', b'"\x1b]52;test\x07"', b'{"x"}',
        b'["\\u00xx"]', b'["\\/"]', b'"\xed\xa0\x80"', b'"\xf0\x90\x80\x80"',
    )]
    expected = []
    for record in values:
        try:
            json.loads(record.decode("utf-8"))
            expected.append(record[5:-1])
        except ValueError:
            expected.append(b"malformed")
    path.write_bytes(b"\n".join(values))
    height = len(values) + 3
    with pager.run("--table=jsonl", path, height=height) as trial:
        result = frame(trial, height=height)
        assert result[2:] == expected, result
        assert b"\x1b]" not in trial.trace
        trial.finish()


def changing_schema(path):
    # Old headings must never permanently exhaust the active projection.
    raw = b"{" + b",".join(b'"key%d":1' % i for i in range(128)) + b"}\n"
    path.write_bytes(raw + b'{"new":2}\n')
    with pager.run("--table=jsonl", path, height=7) as trial:
        frame(trial, marker=b"byte 0 col 1")
        rows = frame(trial, b"j", b"byte %d col 1" % len(raw))
        assert rows[0] == b"new" and rows[2] == b"2", rows
        rows = frame(trial, b"k", b"byte 0 col 1")
        assert rows[0].startswith(b"key0 "), rows
        trial.finish()


def large(path):
    prefix = b'{"key":"' + b"x" * 200000 + b'","next":42}\n'
    path.write_bytes(prefix + b'{"key":"last"}')
    with pager.run("--table=jsonl", path, height=7) as trial:
        rows = frame(trial, marker=b"bytes 7..200009")
        assert rows[2].endswith(b"42"), rows
        frame(trial, b"l", b"col 2")
        assert b"42" in frame(trial, b"t", b"cell 200017..200019")[0]
        frame(trial, b"t", b"bytes 200017..200019")
        assert b'"last"' in frame(trial, b"G", b"byte %d col 2 missing" % len(prefix))[2]
        frame(trial, b"k", b"byte 0 col 2")
        trial.finish()
    path.write_bytes(b'{"' + b"x" * 17000 + b'":1}\n' + b"[" * 1025 + b"\n\xff\ntrue")
    with pager.run("--table=jsonl", path, height=7) as trial:
        rows = frame(trial, marker=b"wide")
        assert rows[2].startswith(b"wide") and rows[3].startswith(b"depth"), rows
        assert rows[4:] == [b"malformed", b"true"], rows
        trial.finish()


def live():
    with pager.run("--table=jsonl", pipe=True, height=7) as trial:
        frame(trial, marker=b"waiting live")
        trial.child.stdin.write(b'{"v":1}\n{"other":2')
        rows = frame(trial, marker=b"bytes 5..6")
        assert rows[0] == b"v" and not any(rows[3:]), rows
        trial.child.stdin.write(b'}\nnull')
        rows = frame(trial)
        assert b"other" in rows[0] and rows[3].endswith(b"2") and not rows[4], rows
        trial.child.stdin.close()
        assert frame(trial, marker=b"  t source")[4].endswith(b"null")
        trial.finish()


def retention():
    history = (1 << 20) - 2 * (1 << 14) - 9
    with pager.run("--table=jsonl", pipe=True, height=7) as trial:
        frame(trial, marker=b"waiting live")
        remaining = memoryview(b'"' + b"x" * (history - 1))
        while remaining:
            n = os.write(trial.child.stdin.fileno(), remaining[:16384])
            remaining = remaining[n:]
            marker = b"0..%d" % (history - len(remaining)) if remaining else b"paused: Space"
            assert not any(frame(trial, marker=marker)[2:])
        frame(trial, b" ", b"waiting live")
        trial.child.stdin.write(b'"\n{"key":"after"}\n')
        rows = frame(trial, marker=b"expired prefix")
        assert rows[2:4] == [b"expired prefix", b'"after"'], rows
        frame(trial, b"j", b"byte %d col 1" % (history+2))
        trial.finish()


if __name__ == "__main__":
    pager.suite(exercise)
