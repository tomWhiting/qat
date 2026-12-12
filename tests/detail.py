"""Inspect a selected field without disturbing source identity or table order."""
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
    path = Path("detail.jsonl")
    value = 'a "quote" and a literal \\n\n' + 'z' * 241
    record = json.dumps(dict(id=1, value=value)).encode()
    token = json.dumps(value).encode()
    offset = record.index(token)
    path.write_bytes(record + b'\n{"id":2,"value":""}\n{"id":3}\n' +
                     b'{"id":4,"value":"\\u001b]52;no\\u0007"}\n' +
                     b'{"id":5,"value":"\\ud83e\\udd80"}\n{"id":6,"value":null}\n')
    with pager.run(path, "--table=jsonl", height=12) as trial:
        compact = rows(trial, b"", b"byte 0 col 1")
        assert b"z" * 40 not in compact[2]
        rows(trial, b"l", b"byte 0 col 2")
        body = rows(trial, b"w", b"w close")
        assert body[0] == compact[0] and body[1] == compact[1]
        assert body[-4:] == [b'a "quote" and a literal \\n', b'z'*80, b'z'*80,
                            b'z'*79 + "…".encode()], body
        raw = rows(trial, b"u", b"w close")
        assert b"".join(raw[-4:]) == token, raw
        rows(trial, b"u", b"w close")
        source = trial.frame(b"t", 12, b"cell %d..%d" % (offset, offset+len(token)))
        assert b"\x1b[7m" in source[1] and record[:60] in pager.CSI.sub(b"", source[1])
        assert rows(trial, b"t", b"w close") == body
        assert rows(trial, b"j", b"w close")[-4] == b"empty"
        assert rows(trial, b"j", b"w close")[-4] == b"missing"
        assert rows(trial, b"j", b"w close")[-4] == b"^[]52;no^G"
        assert b"\x1b]" not in trial.trace
        assert rows(trial, b"j", b"w close")[-4] == "🦀".encode()
        assert rows(trial, b"j", b"w close")[-4] == b"null"
        rows(trial, b"g", b"byte 0 col 2")
        assert rows(trial, b" ", b"w close")[-4] == "🦀".encode()
        rows(trial, b"b", b"byte 0 col 2")
        rows(trial, b"h", b"byte 0 col 1")
        assert rows(trial, b"w", b"w wrap") == compact
        trial.finish()
    live()
    delimited()
    oversized(path)


def live():
    settings = Path("live-config")
    settings.write_text("table_wrap=on\ntable_decode=off\n")
    with pager.run("--table=jsonl", "--config", settings, pipe=True, height=12) as trial:
        rows(trial, b"", b"waiting live")
        record = b'{"x":"a\\r\\nb\\rc"}\n'
        trial.child.stdin.write(record)
        body = rows(trial, b"", b"bytes 5..")
        assert body[-4] == b'"a\\r\\nb\\rc"', body
        assert rows(trial, b"u", b"w close")[-4:-2] == [b"a", b"b^Mc"]
        trial.child.stdin.write(b'{"x":1}junk\n')
        rows(trial, b"", b"live 0..%d" % (len(record) + 12))
        assert rows(trial, b"j", b"malformed")[-4] == b"malformed"
        trial.finish()


def delimited():
    config = Path("config")
    config.write_text("table_wrap=on\npreview_rows=2\ntoggle_wrap=W\ntoggle_decode=U\n")
    for ext, sep in [('csv', b','), ('tsv', b'\t')]:
        path = Path("fields." + ext)
        path.write_bytes(b'id' + sep + b'value\n42' + sep + b'"one ""two""\nthree"\n')
        with pager.run(path, "--config", config, height=12, mono=True) as trial:
            rows(trial, b"", b"W close")
            rows(trial, b"j", b"row 2 col 1")
            body = rows(trial, b"l", b"row 2 col 2")
            assert body[-2:] == [b'one "two"', b"three"], body
            raw = rows(trial, b"U", b"W close")
            assert raw[-2:] == [b'"one ""two""', b'three"'], raw
            termios.tcsetwinsize(1, (5, 80))
            assert rows(trial, b"", b"W close", 5)[-1].endswith("…".encode())
            termios.tcsetwinsize(1, (12, 80))
            assert rows(trial, b"", b"W close") == raw
            assert rows(trial, b"W", b"W wrap")[-1] == b""
            trial.finish()


def oversized(path):
    path.write_bytes(b'{"long":"' + b'X'*(2 << 20) + b'"}\n')
    with pager.run(path, "--table=jsonl", height=12) as trial:
        rows(trial, b"", b"byte 0 col 1")
        assert rows(trial, b"w", b"w close")[-1] == b'X'*79 + "…".encode()
        trial.finish()


if __name__ == "__main__":
    pager.suite(exercise)
