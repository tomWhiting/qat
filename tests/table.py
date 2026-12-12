"""Projection, source anchors and public terminal behaviour for CSV and TSV."""
import os
from pathlib import Path
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pager


def visible(frame):
    return [pager.CSI.sub(b"", row).rstrip() for row in frame.values()]


def table(trial, key, marker, height=5):
    return visible(trial.frame(key, height=height, marker=marker))


def select():
    path = Path("selection.csv")
    path.write_bytes(b'id,id\r\n001,"a\r\nb"\r\n002,"he said ""yes"""\n003\n004,')
    with pager.run("--table=csv", path) as trial:
        rows = table(trial, b"", b"CSV row 1 col 1  bytes 0..2")
        assert [x.strip() for x in rows[0].split(b"|")] == [b"id", b"id"], rows
        assert rows[1].startswith(b"001") and b"a\\r\\nb" in rows[1], rows
        assert b'he said "yes"' in rows[2], rows
        table(trial, b"j", b"row 2 col 1")
        selected = table(trial, b"\x1b[C", b"row 2 col 2  bytes 11..17")
        assert selected[0].endswith(b"|a\\r\\nb"), selected
        body = trial.frame(b"t", marker=b"cell 11..17")
        assert b"\x1b[7m" in body[1] and b"\x1b[7m" in body[2], body
        assert visible(body)[:2] == [b'001,"a', b'b"']
        assert table(trial, b"t", b"row 2 col 2") == selected
        rows = table(trial, b"n", b"row 2 col 2")
        assert rows[0].startswith(b"2 001") and rows[1].startswith(b"4 002"), rows
        table(trial, b"4g", b"row 4 col 2 missing")
        table(trial, b"t", b"n numbers")
        table(trial, b"t", b"row 4 col 2 missing")
        table(trial, b"G", b"row 5 col 2 empty")
        table(trial, b"t", b"cell 49..49")
        table(trial, b"t", b"row 5 col 2 empty")
        table(trial, b"\x1b[D", b"row 5 col 1")
        table(trial, b"b", b"row 1 col 1")
        table(trial, b" ", b"row 5 col 1")
        trial.finish()


def source():
    path = Path("values.TSV")
    path.write_bytes(b'first\tsecond\n001\t"3\t4"\n002\tneedle\n')
    config = Path("read.conf")
    config.write_bytes(b"paging=always\ntoggle_table=v\n")
    with pager.run("--config", config, path, mono=True) as trial:
        trial.frame()
        table(trial, b"v", b"TSV row 1 col 1")
        table(trial, b"l", b"row 1 col 2")
        rows = table(trial, b"j", b"row 2 col 2")
        assert rows[0].endswith(b"|3\\t4"), rows
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"needle\r", marker=b"match  []")
        assert table(trial, b"v", b"row 3 col 2")[0] == b"needle"
        table(trial, b"h", b"row 3 col 1")
        termios.tcsetwinsize(1, (7, 24))
        assert table(trial, b"", b"row 3 col 1", 7)[0] == b"002"
        trial.finish()


def malformed():
    for raw, error in [(b'bad"x,0\n', 3), (b'"x"y', 3), (b'"abc', 4), (b'abc\r?', 3)]:
        path = Path("untrusted")
        path.write_bytes(b"ok\n" + raw)
        with pager.run("--table", "csv", path) as trial:
            marker = b"error byte %d" % (3 + error)
            rows = table(trial, b"", marker)
            assert rows == [b"ok", b"", b"", b""], rows
            rows = table(trial, b"j", marker)
            assert not any(rows), rows
            trial.frame(b"t", marker=b"n numbers")
            trial.finish()


def live():
    with pager.run("--table", "tsv", pipe=True) as trial:
        table(trial, b"", b"waiting  live")
        trial.child.stdin.write(b'a\tb\n001\t"half\n')
        rows = table(trial, b"", b"row 1 col 1")
        assert rows[0].startswith(b"a") and not rows[1], rows
        trial.child.stdin.write(b'done"\r')
        rows = table(trial, b"", b"row 1 col 1")
        assert not rows[1], rows
        trial.child.stdin.write(b'\nend\tfinal')
        rows = table(trial, b"", b"row 1 col 1")
        assert b"half\\ndone" in rows[1] and not rows[2], rows
        trial.child.stdin.close()
        assert b"final" in table(trial, b"", b"row 1 col 1")[2]
        trial.finish()


def retention():
    history = (1 << 20) - 2 * (1 << 14) - 9
    with pager.run("--table=csv", pipe=True) as trial:
        table(trial, b"", b"waiting  live")
        remaining = memoryview(b'"' + b"x" * (history - 1))
        while remaining:
            n = os.write(trial.child.stdin.fileno(), remaining[:16384])
            remaining = remaining[n:]
            marker = b"0..%d" % (history - len(remaining)) if remaining else b"paused: Space skip"
            assert not any(table(trial, b"", marker))
        table(trial, b" ", b"skipping row")
        trial.child.stdin.write(b'escaped\nnewline",rest\r\nsafe,tail\n')
        rows = table(trial, b"", b"row 2 col 1")
        assert rows[0].startswith(b"safe") and b"tail" in rows[0], rows
        trial.frame(b"t", marker=b"cell ")
        # Returning from the expired prefix must resume inside the quote.
        trial.frame(b"g", marker=b"n numbers")
        rows = table(trial, b"t", b"row 2 col 1")
        assert rows[0].startswith(b"safe"), rows
        trial.finish()


def large():
    path = Path("long.csv")
    path.write_bytes(b'x,y\n"' + b"z" * (1 << 20) + b'","\x1b]52;secret\x07"\n' +
                     b"v," * 50000 + b"target\n" + b"1,2\n" * 30000 + b"end,here\n")
    with pager.run("--table=csv", path) as trial:
        rows = table(trial, b"", b"row 1 col 1")
        assert rows[0].startswith(b"x")
        rows = table(trial, b"2g", b"row 2 col 1")
        assert "…".encode() in rows[0] and b"^[]52;secret^G" in rows[0], rows
        assert b"\x1b]" not in trial.trace
        table(trial, b"G", b"row 30004 col 1")
        table(trial, b"k", b"row 30003 col 1")
        trial.frame(b"?", marker=b"? ")
        trial.frame(b"target\r", marker=b"match  []")
        assert table(trial, b"t", b"row 3 col 50001")[0] == b"target"
        trial.finish()


def entry_and_cancellation():
    path = Path("eligibility.csv")
    path.write_bytes(b"a,b\n1,2\n")
    for args in [(), ("--table=csv", "--paging=never"), ("--table=csv", "--plain")]:
        with pager.run(*args, path, mono=True) as trial:
            trial.finish(b"")
            assert trial.trace.replace(b"\r\n", b"\n") == path.read_bytes(), trial.trace

    with pager.run("--table=csv", path) as trial:
        table(trial, b"", b"row 1 col 1")
        path.write_bytes(b"changed")
        # Horizontal movement hits the span cache but must verify the file.
        trial.finish(b"l", expected=1)

    # Wait for the public busy frame, before a record has been committed.
    with path.open("wb") as stream:
        stream.truncate(1 << 30)
    with pager.run("--table=csv", path) as trial:
        assert not any(table(trial, b"", b"CSV scanning"))
        trial.frame(b"\x1b", marker=b"n numbers")
        trial.finish()


def exercise():
    entry_and_cancellation()
    select()
    source()
    malformed()
    live()
    retention()
    large()


if __name__ == "__main__":
    pager.suite(exercise)
