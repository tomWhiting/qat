"""Exercise JSONL from a public PTY, with source spans as the oracle."""
import json
import os
import re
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
    nested_cells(path)
    nested_filter(path)
    nested_rewrite(path)
    nested_schema(path)
    nested_pieces(path)
    nested_limits(path)
    filtering(path)
    filter_errors(path)
    filter_projection(path)
    filter_presence(path)
    filter_objects(path)
    filter_decimal(path)
    filtered_search(path)
    filtered_keys(path)
    filtered_key_rewrite(path)
    filtered_repeat_rewrite(path)
    search_boundaries(path)
    search_pressure()
    filter_limits(path)
    filter_pages(path)
    filter_live()
    corpus(path)
    changing_schema(path)
    large(path)
    live()
    retention()


def nested_cells(path):
    # The selected second occurrence expands in place. A neighbouring
    # array and the spelling of a nested decimal must survive intact.
    first = b'{"v":1,"v":{"s":[2.0,3]},"raw":[4,5]}'
    path.write_bytes(first + b'\r\n{"extra":true}\nbad\n{"v":null}\n{"v":""}\n')
    selection = b"byte 0 col 2 bytes 11..24"
    with pager.run("--table=jsonl", path, height=9) as trial:
        frame(trial, height=9)
        original = trial.frame(b"l", height=9, marker=selection)
        assert b"^K expand" in trial.screen.pending
        opened = frame(trial, b"\x0b", b"expanded cell 11..24", 9)
        assert opened[:6] == [
            b'{"v":1,"v":{', b'  "s": [', b"    2.0,", b"    3", b"  ]", b'},"raw":[4,5]}'
        ], opened
        assert b"38;2;" in trial.screen.body[3]
        assert frame(trial, b"\x1b[B", b"expanded cell", 9)[0] == opened[1]
        assert trial.frame(b"\x1b", height=9, marker=selection) == original
        for key in (b"\x0b", b"t"):
            frame(trial, b"\x0b", b"expanded cell", 9)
            assert trial.frame(key, height=9, marker=selection) == original
        assert frame(trial, b"p", b"p source", 9)[0] == b"{"
        frame(trial, b"t", selection, 9)
        assert frame(trial, b"\r", b"cell 11..24", 9)[0] == first
        frame(trial, b"t", selection, 9)
        frame(trial, b"h", b"col 1 bytes 5..6", 9)
        for i, expected in enumerate((b"1", b"missing", b"malformed", b"null", b'""')):
            if i:
                frame(trial, b"j", b"col 1", 9)
            assert b"^K expand" not in trial.screen.pending
            # Ctrl-K leaves a scalar or diagnostic alone. Synchronise
            # with a gutter toggle instead of waiting for no output.
            body = frame(trial, b"\x0bn", b"col 1", 9)
            assert body[2].split()[1 - i % 2] == expected, body
        trial.finish()


def nested_filter(path):
    row = b'{"show":true,"body":{"s":[2.0,3]}}'
    last = b'{"show":true,"body":[42]}'
    path.write_bytes(row + b'\n{"show":false}\n' + last)
    with pager.run("--table=jsonl", path, height=7) as trial:
        frame(trial)
        frame(trial, b"f.show\r", b"filtered byte 0")
        key = row.index(b'"s"') + 1
        saved = b"filtered key match byte %d " % key
        frame(trial, b"/", b"filtered / ")
        original = trial.frame(b"\x0bs\r", height=7, marker=saved)
        frame(trial, b"\x0b", b"expanded cell")
        assert trial.frame(b"t", height=7, marker=saved) == original
        # A filter edit belongs to the suspended table. Cancelling it
        # must recover the earlier key with its original predicates.
        frame(trial, b"\x0b", b"expanded cell")
        frame(trial, b"f", b"filter jq")
        assert trial.frame(b"\x1b", height=7, marker=saved) == original
        frame(trial, b"t", b"byte %d " % key)
        frame(trial, b"\x0b", b"byte %d " % row.index(b"["))
        trial.finish()


def nested_rewrite(path):
    # A write with restored mtime can invalidate both the cell and
    # admission of the entire record. Check before entry and on return.
    row = b'{"show":true,"body":{"s":[2.0,3]}}\n'
    tail = b'{"show":true,"body":[42]}'
    for action in (b"open", b"t", b"resize"):
        path.write_bytes(row + tail)
        with pager.run("--table=jsonl", path, height=7) as trial:
            frame(trial)
            frame(trial, b"f.show\rl", b"filtered byte 0 col 2")
            if action != b"open":
                frame(trial, b"\x0b", b"expanded cell")
            pager.rewrite(path, row.index(b"show"), b"x")
            send = b"\x0b" if action == b"open" else action
            if action == b"resize":
                termios.tcsetwinsize(1, (7, 79))
                send = b""
            changed = b"selection changed  filtered byte %d col 2" % len(row)
            body = frame(trial, send, changed)
            assert b"[42]" in body[2] and not any(body[3:]), body
            here = b"expanded cell %d.." % (len(row) + tail.index(b"["))
            assert frame(trial, b"\x0b", here)[1] == b"  42"
            frame(trial, b"\x1b", b"filtered byte %d col 2" % len(row))
            trial.finish()

    # Joining the two leading records leaves the container bytes
    # untouched. Returning to the old row start would still admit it.
    path.write_bytes(row + row + tail)
    with pager.run("--table=jsonl", "-n", path, height=7) as trial:
        frame(trial)
        frame(trial, b"f.show\rl", b"filtered byte 0 col 2")
        frame(trial, b"j", b"filtered byte %d col 2" % len(row))
        frame(trial, b"\x0b", b"expanded cell")
        pager.rewrite(path, len(row) - 1, b" ")
        body = frame(trial, b"\x1b", b"selection changed  filtered byte 0 col 2")
        assert body[2] == b"1 malformed" and b"[42]" in body[3], body
        assert b"^K expand" not in trial.screen.pending
        trial.finish()


def nested_schema(path):
    # Force a schema rebase, then a duplicate with an escaped spelling
    # beyond several source windows and many terminal wraps.
    prefix = b"{" + b",".join(b'"key%d":1' % i for i in range(128)) + b"}\n"
    row = b'{"v":"' + b"x" * 70000 + br'","\u0076":{"tag":[-0.0,3]}}'
    path.write_bytes(prefix + row)
    start = len(prefix) + row.index(b'{"tag"')
    span = b"col 2 bytes %d..%d" % (start, len(prefix + row) - 1)
    with pager.run("--table=jsonl", path, height=7) as trial:
        frame(trial)
        frame(trial, b"j", b"byte %d col 1" % len(prefix))
        original = trial.frame(b"l", height=7, marker=span)
        assert b"#2" in original[1]
        nested = b"expanded cell %d.." % start
        opened = frame(trial, b"\x0b", nested)
        assert opened[0].endswith(b"{") and opened[1:3] == [b'  "tag": [', b"    -0.0,"], opened
        termios.tcsetwinsize(1, (7, 36))
        assert frame(trial, marker=nested)[1] == opened[1]
        frame(trial, b"j", nested)
        frame(trial, b"t", b"col 2")
        termios.tcsetwinsize(1, (7, 80))
        assert trial.frame(height=7, marker=span) == original
        trial.finish()


def nested_pieces(path):
    # One array element per display piece, enough to evict the oldest
    # layout positions. Reverse several pages without losing the table.
    record = bytearray(b'{"v":[')
    for n in range(16):
        record.extend(b"%d," % n)
        record.extend(b" " * ((n + 1) * (16384 - 4) - len(record)))
    record.extend(b'16],"raw":[3]}')
    path.write_bytes(record + b'\n{"v":null}\n')
    expected = [b'{"v":['] + [b"  %d," % i for i in range(16)]
    expected += [b"  16", b'],"raw":[3]}', b'{"v":null}']
    with pager.run("--table=jsonl", path, mono=True) as trial:
        table = trial.frame(marker=b"^K expand")
        opened = b"expanded cell 5.."
        for key, top in [(b"\x0b", 0), (b" ", 4), (b" ", 8), (b" ", 12), (b" ", 16),
                         (b"b", 12), (b"b", 8), (b"b", 4), (b"b", 0)]:
            actual = frame(trial, key, opened, 5)
            assert actual == expected[top:top+4], (top, actual)
        assert trial.frame(b"jjjkk\x0b", marker=b"^K expand") == table
        trial.finish()


def nested_limits(path):
    # An over-wide or invalid record exposes no provisional containers.
    path.write_bytes(b'{"v":[0],' + b'"x":1,' * 127 + b'"x":1}\n{"v":[0]}!\n')
    with pager.run("--table=jsonl", path) as trial:
        for key, note in ((b"", b"wide"), (b"j", b"malformed")):
            trial.frame(key, marker=note)
            assert b"^K expand" not in trial.screen.pending
            trial.frame(b"\x0bn", marker=note)
        assert b"expanded cell" not in trial.trace
        trial.finish()
    # A live record can expire. The table keeps the ordinary source path.
    with pager.run("--table=jsonl", pipe=True) as trial:
        trial.child.stdin.write(b'{"v":[1]}\n')
        trial.frame(marker=b"bytes 5..8")
        assert b"^K expand" not in trial.screen.pending
        trial.frame(b"\x0b\r", marker=b"cell 5..8")
        assert b"expanded cell" not in trial.trace
        trial.finish()

    # A step beyond the visited file must end the visit, even if the
    # next file has a different container at precisely the same span.
    path.write_bytes(b'{"v":[1]}\n')
    second = Path("second.jsonl")
    second.write_bytes(b'{"v":[2]}\n')
    with pager.run("--table=jsonl", path, second) as trial:
        table = trial.frame(marker=b"^K expand")
        body = frame(trial, b"\x0b", b"expanded cell 5..8", 5)
        assert body[1] == b"  1", body
        assert trial.frame(b" ", marker=b"^K expand") == table
        trial.finish()


def filtering(path):
    records = [
        b'{"id":1,"kind":"skip"}',
        b'{"id":2,"kind":"yes"}',
        b'{"id":3,"kind":"yes","k\\u0069nd":"no"}',
        b'{"id":4,"kind":"y\\u0065s"}',
        b'{"id":5,"kind":"no"}',
    ]
    path.write_bytes(b"\n".join(records))
    first = len(records[0])+1
    last = sum(len(r)+1 for r in records[:3])
    with pager.run("--paging=always", "-n", path, height=7) as trial:
        original = frame(trial, marker=b"line 1")
        frame(trial, b"f", b"filter jq")
        frame(trial, b".[\r", b"syntax")
        assert frame(trial, b"\x1b", b"line 1") == original
        rows = frame(trial, b'fselect(.kind == "yes")\r', b"filtered byte %d " % first)
        assert rows[2].split()[:2] == [b"2", b"2"], rows
        assert rows[3].split()[:2] == [b"4", b"4"] and not any(rows[4:]), rows
        frame(trial, b"j", b"filtered byte %d " % last)
        frame(trial, b"k", b"filtered byte %d " % first)
        frame(trial, b"G", b"filtered byte %d " % last)
        frame(trial, b"g", b"filtered byte %d " % first)
        frame(trial, b"jl", b"filtered byte %d col 2" % last)
        frame(trial, b"f.missing\r", b"filtered empty")
        rows = frame(trial, b"f\r", b"JSONL byte %d col 2" % last)
        assert rows[2].split()[:2] == [b"4", b"4"] and rows[3].split()[:2] == [b"5", b"5"], rows
        frame(trial, b"\r", b"cell %d.." % (last + records[3].index(b'"y')))
        trial.finish()


def filtered_search(path):
    records = [
        b'{"id":1,"keep":true,"v":"left"}',
        b'{"id":2,"keep":false,"v":"hidden hit"}',
        b'{"id":3,"keep":true,"v":"right hit hit"}',
        b'{bad hit',
        b'{"id":5,"keep":true,"v":"last hit"}',
    ]
    raw = b"\n".join(records)
    path.write_bytes(raw)
    hits = [i for i in range(len(raw)) if raw.startswith(b"hit", i)][1:]

    def match(trial, keys, index):
        return frame(trial, keys, b"match byte %d " % hits[index], 8)

    with pager.run("--table=jsonl", "-n", path, height=8) as trial:
        frame(trial, height=8)
        before = frame(trial, b"f.keep\r", b"filtered byte 0 ", 8)
        preview = frame(trial, b"/hit", b"filtered byte %d  / hit  ^N next" % hits[0], 8)
        assert preview[2].split()[:2] == [b"3", b"3"], preview
        frame(trial, b"\x0e", b"filtered byte %d  / hit  ^N next" % hits[1], 8)
        assert frame(trial, b"\x1b", b"filtered byte 0 ", 8) == before
        match(trial, b"/hit\r", 0)
        match(trial, b"]", 1)
        assert b"malformed" in match(trial, b"]", 2)[2]
        match(trial, b"]", 3)
        frame(trial, b"]", b"filtered end", 8)
        match(trial, b"]", 0)
        frame(trial, b"[", b"filtered start", 8)
        match(trial, b"[", 3)
        match(trial, b"?hit\r", 3)
        frame(trial, b"g/hidden\r", b"filtered no match", 8)
        # A comment restriction must never fall through to a record regex.
        frame(trial, b"/\x14\x12hit\r", b"comments unavailable", 8)
        frame(trial, rb"/" + b"\x12" + rb"left[\s\S]*right" + b"\r", b"filtered no match", 8)
        match(trial, b"/\x12(?<=right )hit\r", 0)
        frame(trial, b"t", b"byte %d" % hits[0], 8)
        trial.finish()


def filtered_keys(path):
    # Ctrl-K compares the decoded text of a whole key. Only rows the
    # filter shows are searched and a malformed row has no keys.
    records = [
        rb'{"id":1,"keep":true,"names":"name","v":["name"]}',
        rb'{"id":2,"keep":false,"name":0}',
        rb'{"id":3,"keep":true,"a":[{"n\u0061me":"name"}]}',
        rb'{"name":4,"keep":true,}',
        rb'{"id":5,"keep":null,"name":0}',
        rb'[{"name":"name"}]',
        rb'{"id":7,"keep":true,"v":"name"}',
    ]
    raw = b"\n".join(records)
    path.write_bytes(raw)
    start = [sum(len(r) + 1 for r in records[:i]) for i in range(len(records))]
    valid = []
    for record in records:
        try:
            valid.append(json.loads(record) is not None)
        except ValueError:
            valid.append(False)
    assert valid == [True, True, True, False, True, True, True]
    nested = raw.index(rb"n\u0061me")
    array = start[5] + 3
    assert raw[array-1:array+5] == b'"name"' and start[2] < nested < start[3]

    def hit(trial, keys, at, skipped=False):
        note = b"skipped malformed, " if skipped else b""
        rows = frame(trial, keys, b"filtered %skey match byte %d " % (note, at), 8)
        line = b"3" if at == nested else b"6"
        assert rows[2].split()[0] == line, rows
        assert at == nested or b"filter type" in rows[2], rows
        return rows

    with pager.run("--table=jsonl", "-n", path, height=8) as trial:
        frame(trial, height=8)
        rows = frame(trial, b"f.keep\r", b"filtered byte 0 ", 8)
        assert [row.split()[0] for row in rows[2:]] == [b"1", b"3", b"4", b"6", b"7"], rows
        assert rows[4] == b"4 malformed" and b"filter type" in rows[5], rows
        frame(trial, b"/", b"/ ", 8)
        hit(trial, b"\x0bname\r", nested)
        hit(trial, b"]", array, True)
        hit(trial, b"[", nested, True)
        frame(trial, b"G", b"filtered byte %d " % start[6], 8)
        frame(trial, b"?", b"? ", 8)
        hit(trial, b"\x0bname\r", array)
        hit(trial, b"[", nested, True)
        # Revealing the admitted row preserves the exact nested occurrence.
        frame(trial, b"t", b"byte %d " % nested, 8)
        value = raw.index(b'"name"', nested)
        frame(trial, b"\x0b", b"byte %d " % value, 8)
        assert b"skipped malformed, JSON value" in trial.screen.pending
        selected = re.findall(rb"\x1b\[7m([^\x1b]*)", trial.screen.body[1])
        assert b"".join(selected) == b'"name"', selected
        frame(trial, b"\x0b", b"byte %d " % nested, 8)
        trial.finish()


def filtered_key_rewrite(path):
    # A draft settles on the original bytes. One byte of the first row
    # then changes with equal length and mtime. The next edit must read
    # the file again, skip that row and match the key in the second.
    line = b'{"keep":true,"id":1}'
    assert line[8:12] == b"true" and line[14:16] == b"id"
    # Also join the current row to the preceding one. A fresh cache
    # alone would still admit the stale row start at byte 21.
    for rows, at, byte, expected in [(2, 8, b"x", 35), (3, 20, b" ", 56)]:
        path.write_bytes((line + b"\n") * rows)
        os.utime(path, (1_600_000_000, 1_600_000_000))
        with pager.run("--table=jsonl", "-n", path, height=7) as trial:
            frame(trial)
            frame(trial, b"f.keep\r", b"filtered byte 0 ")
            if rows == 3:
                frame(trial, b"j", b"filtered byte 21 ")
            frame(trial, b"/", b"/ ")
            frame(trial, b"\x0bi", b"not found" if rows == 2 else b"^N wrap")
            pager.rewrite(path, at, byte)
            marker = b"filtered skipped malformed, key match byte %d " % expected
            body = frame(trial, b"d\r", marker)
            assert body[2].split()[0] == b"2", body
            if rows == 2:
                # A second rewrite invalidates the selected key before
                # switching out of the filtered projection.
                pager.rewrite(path, expected + 1, b"x")
                source = frame(trial, b"t", b"selection changed")
                assert b'"ix":1' in source[0], source
                assert b"\x1b[7m" not in trial.screen.body[1]
            trial.finish()


def filtered_repeat_rewrite(path):
    # No later hit will replace the first row. The viewport still has
    # to check its membership again when the search observes an edit.
    path.write_bytes(b'{"keep":true,"id":1}\n{"keep":true}\n')
    os.utime(path, (1_600_000_000, 1_600_000_000))
    with pager.run("--table=jsonl", "-n", path, height=7) as trial:
        frame(trial)
        frame(trial, b"f.keep\r", b"filtered byte 0 ")
        frame(trial, b"/", b"/ ")
        rows = frame(trial, b"\x0bid", b"/ key id  ^N next")
        assert [row.split()[0] for row in rows[2:] if row] == [b"1", b"2"], rows
        pager.rewrite(path, 5, b"x")
        rows = frame(trial, b"\x0e", b"^N wrap")
        assert [row.split()[0] for row in rows[2:] if row] == [b"2"], rows
        trial.finish(b"\rq")

    # The saved top now lies inside a joined, malformed row. Starting
    # at the old byte would still admit the second object on its own.
    line = b'{"keep":true}\n'
    path.write_bytes(line + b'{"keep":true,"id":1}\n' + line)
    os.utime(path, (1_600_000_000, 1_600_000_000))
    with pager.run("--table=jsonl", "-n", path, height=7) as trial:
        frame(trial)
        frame(trial, b"f.keep\r", b"filtered byte 0 ")
        frame(trial, b"j", b"filtered byte 14 ")
        frame(trial, b"/", b"/ ")
        rows = frame(trial, b"\x0bid", b"/ key id  ^N next")
        assert rows[2].split()[0] == b"2", rows
        pager.rewrite(path, len(line) - 1, b" ")
        for key, marker in [(b"\x0e", b"^N wrap"), (b"\x1b", b"filtered byte 0 ")]:
            rows = frame(trial, key, marker)
            assert rows[2] == b"1 malformed" and rows[3].startswith(b"2 true"), rows
        trial.finish()


def search_boundaries(path):
    # A materialised reference. Keep each record's original base and
    # enumerate overlapping starts before reversing the result.
    data = [
        (True, b'{"v":"' + b"a" * (16384 - 7) + b'ababa"}'),
        (False, b'{"v":false,"x":"aba"}' + b" " * 70000),
        (True, b'{"v":"aba"}'),
    ]
    path.write_bytes(b"\r\n".join(row for _, row in data))
    starts, ends, hits = [], [], []
    at = 0
    for keep, row in data:
        if keep:
            starts.append(at)
            ends.append(at + len(row))
            hits.extend(at+i for i in range(len(row)) if row.startswith(b"aba", i))
        at += len(row) + 2

    with pager.run("--table=jsonl", path, height=7) as trial:
        frame(trial)
        frame(trial, b"f.v\r", b"filtered byte 0 ")
        for query in (b"/aba\r", b"/\x12aba\r"):
            frame(trial, b"g", b"filtered byte 0 ")
            for key, expected in zip([query, b"]", b"]", b"[", b"["], hits + hits[-2::-1], strict=True):
                frame(trial, key, b"match byte %d " % expected)
        for query, offsets in [(b"^", starts), (b"$", ends)]:
            for key, expected in zip([b"/\x12" + query + b"\r", b"]", b"["], offsets + offsets[:1], strict=True):
                frame(trial, key, b"empty match byte %d " % expected)
        trial.finish()


def search_pressure():
    # Release only complete records before an incomplete live candidate.
    history = (1 << 20) - 2 * (1 << 14) - 9
    with pager.run("--table=jsonl", pipe=True, height=7) as trial:
        frame(trial, marker=b"waiting live")
        trial.child.stdin.write(b'{"v":1}\n')
        frame(trial, b"f.v\r", b"filtered byte 0 ")
        frame(trial, b"/needle\r", b"filtered waiting for input")
        prefix = b'{"v":"nee'
        gap = history - 8 - len(prefix)
        block = b"{}" + b" " * (16384-3) + b"\n"
        remaining = memoryview(block * (gap//len(block)) + block[:gap%len(block)-1] + b"\n" + prefix)
        while remaining:
            n = os.write(trial.child.stdin.fileno(), remaining[:16384])
            remaining = remaining[n:]
            marker = b"0..%d" % (history - len(remaining)) if remaining else b"paused: Space"
            frame(trial, marker=marker)
        frame(trial, b" ", b"filtered waiting for input  live")
        trial.child.stdin.write(b'dle"}\n')
        frame(trial, marker=b"filtered match byte %d " % (history-3))
        trial.finish()


def filter_errors(path):
    # A record stays once if any .[] result is truthy. null and false are
    # falsy, 0 and "" are not. Errors stay visible with their own label.
    records = [
        b"[null,false]",
        b"[0]",
        b'[""]',
        b"[1,2]",
        b"{bad",
        b"7",
        b"[]",
    ]
    path.write_bytes(b"\n".join(records))
    start = [sum(len(r) + 1 for r in records[:i]) for i in range(len(records))]
    with pager.run("--table", "jsonl", "-n", path, height=8) as trial:
        frame(trial, height=8)
        frame(trial, b"f", b"filter jq", 8)
        rows = frame(trial, b".[]\r", b"filtered byte %d " % start[1], 8)
        assert rows[2:5] == [b"2 [0]", b'3 [""]', b"4 [1,2]"], rows
        assert rows[5] == b"5 malformed", rows
        assert rows[6].startswith(b"6 ") and b"filter type" in rows[6], rows
        assert len(rows) == 7, rows
        # Two truthy results in line 4 still make one member.
        frame(trial, b"jj", b"filtered byte %d " % start[3], 8)
        frame(trial, b"j", b"filtered byte %d " % start[4], 8)
        frame(trial, b"G", b"filtered byte %d " % start[5], 8)
        trial.finish()


def filter_projection(path):
    # Alias keys overwrite earlier values. A later type error only matters
    # when no truthy result has decided the membership of this record.
    records = [
        rb'{"id":1,"a":[{"k":"yes","v":0,"\u006b":"no"}]}',
        rb'{"id":2,"a":[{"k":"yes","v":false},{"k":"yes","v":0},9]}',
        rb'{"id":3,"a":[{"k":"yes"},{"k":"yes","v":null}]}',
        rb'{"id":4,"a":[{"v":false,"\u0076":{"x":[1]},"k":"y\u0065s"}]}',
        rb'{"id":5,"a":[9,{"k":"yes","v":1}]}',
    ]
    path.write_bytes(b"\n".join(records))
    first = len(records[0]) + 1
    last = sum(len(r)+1 for r in records[:4])
    with pager.run("--table", "jsonl", "-n", path, height=7) as trial:
        frame(trial)
        rows = frame(trial, b'f.a[]|select(.k=="yes")|.v\r', b"filtered byte %d " % first)
        assert [row.split()[:2] for row in rows[2:4]] == [[b"2", b"2"], [b"4", b"4"]], rows
        assert not any(rows[5:]) and rows[4].startswith(b"5 ") and b"filter type" in rows[4], rows
        frame(trial, b"jj", b"filtered byte %d " % last)
        frame(trial, b"kk", b"filtered byte %d " % first)
        trial.finish()


def filter_presence(path):
    # The table tests the whole selected record for truth. Testing the
    # value of .decision instead would drop both of the first two hits.
    records = [
        b'{"id":1}',
        b'{"id":2,"decision":null}',
        b'{"id":3,"decision":false}',
        b'{"id":4,"nested":{"decision":true}}',
        rb'{"id":5,"decisi\u006fn":0,"decision":1}',
        b'[]',
    ]
    path.write_bytes(b"\n".join(records))
    first = len(records[0]) + 1
    last = sum(len(r) + 1 for r in records[:4])
    with pager.run("--table=jsonl", "-n", path, height=7) as trial:
        frame(trial)
        body = frame(trial, b'fselect( has("decision") )\r', b"filtered byte %d " % first)
        assert [r.split()[:2] for r in body[2:5]] == [[b"2", b"2"], [b"3", b"3"], [b"5", b"5"]], body
        assert b"null" in body[2] and b"false" in body[3], body
        assert body[5].startswith(b"6 ") and b"filter type" in body[5], body
        frame(trial, b"jj", b"filtered byte %d " % last)
        frame(trial, b"kk", b"filtered byte %d " % first)
        trial.finish()


def filter_objects(path):
    # The nested object walks first key positions with the last decoded
    # value. Scalar rows and scalar children are skipped only at a '?'.
    rows = [
        rb'{"id":1,"v":{"a":[true],"\u0061":[false]}}',
        rb'{"id":2,"v":{"a":[false],"b":0,"\u0061":[true]}}',
        rb'{"id":3,"v":42}',
        rb'{"id":4,"v":{"a":[],"b":[false,0]}}',
        rb'{"id":5,"v":{"a":[true,false]}}',
    ]
    path.write_bytes(b"\n".join(rows))
    first = len(rows[0]) + 1
    second = sum(len(row)+1 for row in rows[:3])
    with pager.run("--table=jsonl", "-n", path, height=7) as trial:
        frame(trial)
        body = frame(trial, b"f.v[]? | .[-1]?\r", b"filtered byte %d " % first)
        assert [r.split()[:2] for r in body[2:] if r] == [[b"2", b"2"], [b"4", b"4"]], body
        frame(trial, b"j", b"filtered byte %d " % second)
        frame(trial, b"k", b"filtered byte %d " % first)
        trial.finish()


def filter_decimal(path):
    # Adjacent JSON integers above 2^53 collapse in a binary64 comparison.
    # Keep the scientific spelling, but never coerce a string or use a
    # value shadowed by a later escape-equivalent key.
    rows = [
        rb'{"id":1,"v":9007199254740992}',
        rb'{"id":2,"v":900719925474099.3e1}',
        rb'{"id":3,"v":"9007199254740993"}',
        rb'{"id":4,"v":9007199254740993,"\u0076":null}',
        rb'{"id":5,"v":9007199254740993.0}',
    ]
    path.write_bytes(b"\n".join(rows))
    first = len(rows[0]) + 1
    last = sum(len(r) + 1 for r in rows[:-1])
    with pager.run("--table=jsonl", "-n", path, height=7) as trial:
        frame(trial)
        body = frame(trial, b"fselect(.v == 9007199254740993)\r", b"filtered byte %d " % first)
        assert [r.split()[:2] for r in body[2:] if r] == [[b"2", b"2"], [b"5", b"5"]], body
        frame(trial, b"j", b"filtered byte %d " % last)
        frame(trial, b"k", b"filtered byte %d " % first)
        trial.finish()


def filter_limits(path):
    # A full window can end inside the candidate. No prefix decides it.
    limit = 1 << 20
    full = b'["' + b'a' * (limit - 4) + b'"]'
    path.write_bytes(full + b'\n ' + full + b'\n[' + b'null,' * 65536 + b'true]\n')
    with pager.run("--table=jsonl", path, height=7) as trial:
        frame(trial, marker=b"byte 0 col 1")
        before = len(trial.trace)
        frame(trial, b"f.[]\r", b"filtered byte 0 ")
        assert b"scanning" in trial.trace[before:]
        frame(trial, b"j", b"filter byte limit")
        frame(trial, b"j", b"filter output limit")
        frame(trial, b"k", b"filter byte limit")
        frame(trial, b"\x1b", b"JSONL byte %d " % (limit + 1))
        trial.finish()


def filter_pages(path):
    # No match between the two groups, even across many batch boundaries.
    settings = Path("bindings")
    settings.write_text("search_forward=f\nmax_query_bytes=2\n")
    row = b'{"v":0}\n'
    gap = b'{}\n' * 33000
    last = 4 * len(row) + len(gap)
    path.write_bytes(4 * row + gap + row + gap)
    with pager.run("--table=jsonl", "--config", settings, path, height=7) as trial:
        frame(trial)
        frame(trial, b"/.vv\r", b"too long")
        frame(trial, b"\x15.v\r", b"filtered byte 0 ")
        frame(trial, b" ", b"filtered byte %d " % last)
        frame(trial, b"b", b"filtered byte 0 ")
        frame(trial, b"33006g", b"filtered byte %d " % last)
        # Down cannot pass the last match. Up must still move, even
        # when the tail is being scanned as the arrow arrives.
        frame(trial, b"j\x1b[A", b"filtered byte %d " % (3 * len(row)))
        # An entire scan can finish in one PTY read. The intermediate
        # status must be emitted even if the screen has moved on.
        before = len(trial.trace)
        os.write(pager.master, b"/.x\r")
        trial.observe(lambda: b"scanning" in trial.trace[before:])
        frame(trial, b"\x1b", b"JSONL byte %d " % (3 * len(row)))
        trial.finish()


def filter_live():
    with pager.run("--table=jsonl", "-n", pipe=True, height=7) as trial:
        frame(trial, marker=b"waiting live")
        frame(trial, b"f.v\r", b"filtered waiting")
        trial.child.stdin.write(b'{}\n{"v":0}')
        rows = frame(trial, marker=b"filtered waiting live 0..10")
        assert not any(rows[2:]), rows
        trial.child.stdin.write(b'\n{"v":1}')
        assert frame(trial, marker=b"filtered byte 3 ")[2:] == [b"2 0", b"", b"", b""]
        frame(trial, b"/1\r", b"filtered waiting for input")
        frame(trial, b"f.missing\r", b"filtered waiting live")
        frame(trial, b"f.v\r", b"filtered byte 3 ")
        frame(trial, b"/1\r", b"filtered waiting for input")
        trial.child.stdin.close()
        assert frame(trial, marker=b"filtered match byte 16 ")[2] == b"3 1"
        trial.finish()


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
    tail = b'{"new":2,"n\\u0065w":3}\n'
    path.write_bytes(raw + tail)
    with pager.run("--table=jsonl", path, height=7) as trial:
        frame(trial, marker=b"byte 0 col 1")
        before = frame(trial, b"f.\rl", b"filtered byte 0 col 2")
        preview = frame(trial, b"/new", b"/ new  ^N next")
        assert b"#2" in preview[0], preview
        assert frame(trial, b"\x1b", b"filtered byte 0 col 2") == before
        frame(trial, b"f\rh", b"JSONL byte 0 col 1")
        rows = frame(trial, b"j", b"byte %d col 1" % len(raw))
        assert b"#2" in rows[0] and rows[2].split()[0] == b"2", rows
        second = len(raw) + tail.index(b"3")
        span = b"col 2 bytes %d..%d" % (second, second+1)
        frame(trial, b"l", span)
        frame(trial, b"f.new\r", b"filtered byte %d " % len(raw) + span)
        frame(trial, b"f\r", b"JSONL byte %d " % len(raw) + span)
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
        # Replacing a filter after releasing the prefix must not make
        # the retained suffix into an independent value.
        frame(trial, b"f.key\r", b"filtered waiting")
        trial.child.stdin.write(b'"\n{"key":"after"}\n')
        rows = frame(trial, marker=b"expired prefix")
        assert rows[2:4] == [b"expired prefix", b'"after"'], rows
        # The expired fragment ends with a quote. Start at the next
        # complete record even though that quote looks searchable.
        frame(trial, b'/"\r', b"filtered match byte %d " % (history+3))
        frame(trial, b"g", b"expired prefix")
        rows = frame(trial, b"\x1b", b"JSONL byte ")
        assert rows[2:4] == [b"expired prefix", b'"after"'], rows
        frame(trial, b"j", b"byte %d col 1" % (history+2))
        trial.finish()


if __name__ == "__main__":
    pager.suite(exercise)
