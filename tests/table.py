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
        assert [x.strip() for x in rows[0].split("│".encode())] == [b"id", b"id"], rows
        assert rows[2].startswith(b"001") and b"a\\r\\nb" in rows[2], rows
        assert b'he said "yes"' in rows[3], rows
        table(trial, b"j", b"row 2 col 1")
        selected = table(trial, b"\x1b[C", b"row 2 col 2  bytes 11..17")
        assert selected[2].endswith("│ ".encode() + b"a\\r\\nb"), selected
        body = trial.frame(b"t", marker=b"cell 11..17")
        assert b"\x1b[7m" in body[1] and b"\x1b[7m" in body[2], body
        assert visible(body)[:2] == [b'001,"a', b'b"']
        assert table(trial, b"t", b"row 2 col 2") == selected
        rows = table(trial, b"n", b"row 2 col 2")
        assert rows[2].startswith(b"2 001") and rows[3].startswith(b"4 002"), rows
        table(trial, b"4g", b"row 4 col 2 missing")
        table(trial, b"t", b"n numbers")
        table(trial, b"t", b"row 4 col 2 missing")
        table(trial, b"G", b"row 5 col 2 empty")
        table(trial, b"t", b"cell 49..49")
        table(trial, b"t", b"row 5 col 2 empty")
        table(trial, b"\x1b[D", b"row 5 col 1")
        table(trial, b"b", b"row 3 col 1")
        table(trial, b" ", b"row 5 col 1")
        trial.finish()


def source():
    path = Path("values.TSV")
    path.write_bytes(b'first\tsecond\n001\t"3\t4"\n002\tneedle\n')
    config = Path("read.conf")
    config.write_bytes(b"paging=always\ntable=off\nheader_row=off\nheader_column=off\ntoggle_table=v\n")
    with pager.run("--config", config, path, mono=True) as trial:
        trial.frame()
        table(trial, b"v", b"TSV row 1 col 1")
        table(trial, b"l", b"row 1 col 2")
        rows = table(trial, b"j", b"row 2 col 2")
        assert rows[0].endswith("│ ".encode() + b"3\\t4"), rows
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
        assert rows[0].startswith(b"a") and not any(rows[1:]), rows
        trial.child.stdin.write(b'done"\r')
        rows = table(trial, b"", b"row 1 col 1")
        assert not any(rows[1:]), rows
        trial.child.stdin.write(b'\nend\tfinal')
        rows = table(trial, b"", b"row 1 col 1")
        assert b"half\\ndone" in rows[2] and not rows[3], rows
        trial.child.stdin.close()
        assert b"final" in table(trial, b"", b"row 1 col 1")[3]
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
        # The physical line beginning with newline is still in the ring,
        # but its logical row lost its opening quote.
        trial.frame(b"?\x06newline\r", marker=b"start")
        trial.frame(b"[", marker=b"no match in retained bytes")
        trial.finish()


def large():
    path = Path("long.csv")
    path.write_bytes(b'x,y\n"' + b"z" * (1 << 20) + b'","\x1b]52;secret\x07"\n' +
                     b"v," * 50000 + b"target\n" + b"1,2\n" * 30000 + b"end,here\n")
    with pager.run("--table=csv", path) as trial:
        rows = table(trial, b"", b"row 1 col 1")
        assert rows[0].startswith(b"x")
        rows = table(trial, b"2g", b"row 2 col 1")
        assert "…".encode() in rows[2] and b"^[]52;secret^G" in rows[2], rows
        assert b"\x1b]" not in trial.trace
        table(trial, b"G", b"row 30004 col 1")
        table(trial, b"k", b"row 30003 col 1")
        trial.frame(b"?", marker=b"? ")
        trial.frame(b"target\r", marker=b"match  []")
        assert table(trial, b"t", b"row 3 col 50001")[2].split("│".encode())[-1].strip() == b"target"
        trial.finish()


def entry_and_cancellation():
    path = Path("eligibility.csv")
    path.write_bytes(b"a,b\n1,2\n")
    for args in [("--table=off",), ("--paging=never",), ("--plain",), ("--table=csv", "--paging=never"), ("--table=csv", "--plain")]:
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
    with pager.run("--table=csv", path) as trial:
        table(trial, b"", b"CSV scanning")
        # A non-prefix byte after Escape must execute in source mode.
        rows = table(trial, b"\x1bn", b"n numbers")
        assert rows[0].lstrip().startswith(b"1 "), rows
        trial.finish()


def scroll_burst():
    # A single write crosses a record longer than one scan batch. CSI and
    # SS3 directions must not cancel the scan or collapse into one move.
    for kind in ("jsonl", "csv", "tsv"):
        path = Path(f"scroll.{kind}")
        data = [str(n).encode() for n in range(1, 11)]
        data[4] = b'"' + b"x" * (8 << 20) + b'"'
        if kind == "jsonl":
            data = [b'{"v":' + value + b'}' for value in data]
        path.write_bytes(b"\n".join(data))

        def marker(n):
            if kind == "jsonl":
                start = sum(len(record) + 1 for record in data[:n-1])
                return b"JSONL byte %d col 1" % start
            return b"%s row %d col 1" % (kind.upper().encode(), n)

        with pager.run("--table", kind, path) as trial:
            table(trial, b"", marker(1))
            rows = table(trial, b"4g" + b"\x1b[B" * 3, marker(7))
            assert rows[2:] == [b"7", b"8"], rows
            rows = table(trial, b"\x1bOA" * 4, marker(3))
            assert rows[2:] == [b"3", b"4"], rows
            rows = table(trial, b"\x1b[6~" * 2, marker(7))
            assert rows[2:] == [b"7", b"8"], rows
            rows = table(trial, b"3g" + b"\x1b[B" * 12, marker(10))
            assert rows[2:] == [b"10", b""], rows
            rows = table(trial, b"k", marker(9))
            assert rows[2:] == [b"9", b"10"], rows
            assert b"n numbers" not in trial.trace
            trial.finish()


def automatic():
    path = Path("prices.CsV")
    path.write_bytes(b'id,"place\nname",qty,note,price,tax,total\r\n'
                     b'001,"a,b",2,ok,3,4,seven\n002,c,5,ok,6,7,thirteen\n'
                     b'003,d,6,ok,7,8,fifteen\n004,e,7,ok,8,9,seventeen\n')
    def cells(rows, index):
        return [s.strip() for s in rows[index].decode().split("│")]
    with pager.run(path, height=6) as trial:
        def view(keys, marker):
            return table(trial, keys, marker, 6)
        rows = view(b"", b"CSV row 1 col 1")
        assert cells(rows, 0) == ["id", "place\\nname", "qty", "note"], rows
        assert "┼".encode() in rows[1] and rows[1].decode().count("─") > 50
        assert b"38;2;" in trial.screen.body[1] and b"38;2;" in trial.screen.body[3]
        assert cells(rows, 2)[1] == "a,b"
        rows = view(b"j", b"row 2 col 1")
        assert cells(rows, 0)[0] == "id" and cells(rows, 2)[0] == "001"
        rows = view(b" ", b"row 5 col 1")
        assert cells(rows, 2)[0] == "004"
        view(b"b", b"row 2 col 1")
        rows = view(b"llll", b"row 2 col 5")
        assert cells(rows, 0) == ["id", "price", "tax", "total"], rows
        assert cells(rows, 2) == ["001", "3", "4", "seven"]
        assert b"\x1b[7m3" in trial.screen.body[3]
        rows = view(b"j", b"row 3 col 5")
        assert cells(rows, 2) == ["002", "6", "7", "thirteen"]
        view(b"t", b"cell ")
        rows = view(b"t", b"row 3 col 5")
        assert cells(rows, 0)[1] == "price"
        rows = view(b"C", b"row 3 col 5")
        assert cells(rows, 0) == ["price", "tax", "total"], rows
        rows = view(b"H", b"row 3 col 5")
        assert cells(rows, 0) == ["6", "7", "thirteen"], rows
        view(b"C", b"row 3 col 5")
        rows = view(b"H", b"row 3 col 5")
        assert cells(rows, 0)[0] == "id"
        termios.tcsetwinsize(1, (2, 28))
        rows = table(trial, b"", b"row 3 col 5", 2)
        assert rows[0].strip() == b"6", rows
        termios.tcsetwinsize(1, (6, 80))
        rows = view(b"", b"row 3 col 5")
        assert cells(rows, 0)[1] == "price"
        view(b"/", b"/ ")
        view(b"seventeen\r", b"match  []")
        rows = view(b"t", b"row 5 col 7")
        assert cells(rows, 0)[0] == "id" and cells(rows, 0)[-1] == "total", rows
        assert cells(rows, 2)[-1] == "seventeen"
        trial.finish()
    other = Path("short.TSV")
    other.write_bytes(b"id\tname\n1\tParis\n")
    with pager.run(other, mono=True) as trial:
        rows = table(trial, b"", b"TSV row 1 col 1")
        assert cells(rows, 0) == ["id", "name"]
        assert b"38;" not in trial.trace and b"48;" not in trial.trace
        trial.finish()
    with pager.run("--table=csv", "--table=off", other) as trial:
        trial.finish(b"")
        assert trial.trace.replace(b"\r\n", b"\n") == other.read_bytes().expandtabs(8), trial.trace
    with pager.run("-l", "json", "--paging=always", other) as trial:
        trial.frame(marker=b"/ find")
        table(trial, b"t", b"TSV row 1 col 1")
        trial.finish()
    with pager.run("--table=off", "--table=csv", other) as trial:
        rows = table(trial, b"", b"CSV row 1 col 1")
        assert cells(rows, 0) == ["id\\tname"]
        trial.finish()
    with pager.run("--paging=always", path, other) as trial:
        assert b"prices.CsV" in trial.frame()[1]
        table(trial, b"t", b"CSV row 1 col 1")
        trial.finish()
    config = Path("layout.conf")
    config.write_bytes(b"table=off\nheader_row=off\nheader_column=off\n"
                       b"toggle_header_row=r\ntoggle_header_column=c\n")
    with pager.run("--config", config, "--table=auto", path) as trial:
        rows = table(trial, b"", b"CSV row 1 col 1")
        assert cells(rows, 1)[0] == "001"
        rows = table(trial, b"jllll", b"row 2 col 5")
        assert cells(rows, 0) == ["3", "4", "seven"]
        table(trial, b"r", b"row 2 col 5")
        rows = table(trial, b"c", b"row 2 col 5")
        assert cells(rows, 0) == ["id", "price", "tax", "total"]
        trial.finish()


def wide_header():
    path = Path("wide.csv")
    path.write_bytes(b'id,' + b'"long' + b'x' * 100000 + b'",a,b,"price,USD",last\n'
                     b'001,aa,bb,cc,dd,ee\n002,ff,gg,hh,ii,jj\n')
    with pager.run(path) as trial:
        table(trial, b"", b"row 1 col 1")
        table(trial, b"j", b"row 2 col 1")
        start = path.read_bytes().index(b"dd")
        rows = table(trial, b"llll", b"row 2 col 5  bytes %d..%d  t source" % (start, start+2))
        assert b"loading header" in trial.trace
        assert rows[0].startswith(b"id") and b"price,USD" in rows[0], rows
        assert rows[2].startswith(b"001") and b"dd" in rows[2], rows
        trial.finish()


def live_header():
    # Move the protected anchor, then force byte zero out of the pipe.
    with pager.run("--table=csv", pipe=True) as trial:
        table(trial, b"", b"waiting  live")
        prefix = b"name,city\n" + b"same,here\n" * 8
        trial.child.stdin.write(prefix)
        table(trial, b"", b"row 1 col 1")
        table(trial, b"5g", b"row 5 col 1")
        history = (1 << 20) - 2 * (1 << 14) - 9
        size = len(prefix)
        while size < history + 40:
            block = b"r,data\n" * 1024
            size += os.write(trial.child.stdin.fileno(), block[:history+40-size])
            marker = b"paused: Space advance" if size == history + 40 else b"..%d" % size
            rows = table(trial, b"", marker)
        rows = table(trial, b"j", b"live 40..%d" % size)
        assert rows[0].startswith(b"name") and b"city" in rows[0], rows
        assert rows[2].startswith(b"same"), rows
        trial.finish()


def column_search():
    # A source search would stop at the opening quote at byte 2. Column 2
    # decodes each "" to one quote, at [7,9) and later at [29,31). Row 3
    # column 1 decodes to a lone quote at [23,25) between them.
    fixture = b'a,"b\r\nc""d",e\r\nx,y,z\r\n"""","s""t",v'
    for name, separator in [("scope.csv", b","), ("scope.tsv", b"\t")]:
        path = Path(name)
        path.write_bytes(fixture.replace(b",", separator))
        with pager.run(path) as trial:
            table(trial, b"", b"row 1 col 1")
            original = table(trial, b"l", b"row 1 col 2")
            trial.frame(b"/\x06", marker=b"/ column 2 ")
            first = trial.frame(b'"\r', marker=b"byte 7 ")
            assert b'\x1b[7m""' in first[1], first
            later = trial.frame(b"]", marker=b"byte 29 ")
            assert b'\x1b[7m""' in later[1], later
            back = trial.frame(b"[", marker=b"byte 7 ")
            assert b'\x1b[7m""' in back[1], back
            assert table(trial, b"t", b"row 1 col 2") == original
            trial.frame(b'/\x06s"t', marker=b'/ column 2 s"t')
            assert table(trial, b"\x1b", b"row 1 col 2") == original
            trial.frame(b'/\x06s"t\r', marker=b"byte 28 ")
            trial.frame(b"/\x06", marker=b"column unavailable")
            trial.frame(b"\x1b")
            table(trial, b"t", b"row 3 col 2")
            # Reverse includes the current cell, then the prior one.
            trial.frame(b'?\x06"', marker=b'? column 2 "  ^N next')
            earlier = trial.frame(b"\x10", marker=b"^N next")
            assert earlier == first
            trial.frame(b"\x0e\r", marker=b"byte 29 ")
            trial.finish()


def column_burst():
    # The third hit takes more than one grant. A reversal must start
    # from that hit, not from the visible second one.
    path = Path("burst.csv")
    raw = b"x,hit\nx,hit\nx," + b"z" * (256 << 10) + b"\nx,hit\n"
    path.write_bytes(raw)
    with pager.run(path) as trial:
        table(trial, b"", b"row 1 col 1")
        table(trial, b"jl", b"row 2 col 2")
        trial.frame(b"/\x06hit\r", marker=b"byte 8 ")
        trial.frame(b"][", marker=b"column match  []")
        assert b"byte 8 " in trial.screen.pending, trial.screen.pending
        trial.frame(b"]", marker=b"byte %d " % raw.rindex(b"hit"))
        table(trial, b"t", b"row 4 col 2")
        # Queue Escape in the same write. Assert on the trace so the
        # scanning frame need not be the last paint in a terminal read.
        before = len(trial.trace)
        table(trial, b"?\x06h\x1b", b"row 4 col 2")
        assert b"scanning" in trial.trace[before:]
        trial.finish()


def column_restart():
    # The final viewport has nearby logical row starts. A backward miss
    # there must still reach the only earlier match, across quoted LFs.
    path = Path("restart.csv")
    head = b'1,"a\nz",first\r\n'
    gap = b'z,"b\nq""b",z\r\n' * 2048
    tail = b'3,"a\nz",last\r\n4,y,end'
    path.write_bytes(head + gap + tail)
    near = b"byte %d " % (len(head) + len(gap) + tail.index(b"z"))
    with pager.run(path) as trial:
        table(trial, b"", b"row 1 col 1")
        table(trial, b"G", b"row 2051 col 1")
        table(trial, b"l", b"row 2051 col 2")
        trial.frame(b"?\x06z\r", marker=near)
        earlier = trial.frame(b"[", marker=b"byte 5 ")
        assert b'\x1b[7mz\x1b[27m",first' in earlier[1], earlier
        trial.frame(b"[", marker=b"start  [ wrap")
        trial.frame(b"[", marker=near)
        table(trial, b"t", b"row 2050 col 2")
        trial.finish()


def column_rewrite():
    # Length and mtime cannot show a same-size write whose mtime is put
    # back. A row boundary validated before it must not be reused after.
    # The inode change time does move, also for a harmless replacement.
    def row(cell):
        return (b"a," + cell + b",z").ljust(63, b".") + b"\n"

    data = row(b"@") + row(b"b") * 2046 + row(b"@")
    last = len(data) - 64 + 2
    assert len(data) > 1 << 16 and data[last:last+1] == data[2:3] == b"@"
    # A whole even second survives any timestamp resolution.
    stamp = 1_600_000_000 * 10**9

    for name in ("quote", "forward", "tail", "replaced"):
        path = Path(name + ".csv")
        path.write_bytes(data)
        os.utime(path, ns=(stamp, stamp))
        with pager.run(path) as trial:
            table(trial, b"", b"row 1 col 1")
            table(trial, b"G", b"row 2048 col 1")
            table(trial, b"l", b"row 2048 col 2")
            direction = b"/" if name == "forward" else b"?"
            prompt = direction + b" column 2 "
            trial.frame(direction + b"\x06", marker=prompt)
            if name in ("quote", "forward"):
                # The first field now opens a quote that never closes.
                # Neither the earlier restart nor the selected row is valid.
                pager.rewrite(path, 0, b'"')
                frame = trial.frame(b"@", marker=prompt + b"@  malformed row")
                assert b"\x1b[7m" not in b"".join(frame.values()), frame
                trial.frame(b"\r", marker=b"malformed row")
            elif name == "tail":
                # The last row no longer matches. Only the first one does.
                pager.rewrite(path, last, b"#")
                hit = trial.frame(b"@\r", marker=b"byte 2 ")
                assert b"\x1b[7m@" in b"".join(hit.values()), hit
            else:
                # A new file under the same name. The open one is unchanged.
                other = Path("other.csv")
                other.write_bytes(data.replace(b"@", b"#"))
                os.replace(other, path)
                hit = trial.frame(b"@\r", marker=b"byte %d " % last)
                assert b"\x1b[7m@" in b"".join(hit.values()), hit
            trial.finish()


def column_errors():
    path = Path("late.csv")
    path.write_bytes(b'k,"""",ok\nk,"""",e"f\n')
    with pager.run(path) as trial:
        table(trial, b"", b"error byte 18")
        table(trial, b"l", b"row 1 col 2")
        trial.frame(b'/\x06"\r', marker=b"byte 3 ")
        trial.frame(b"]", marker=b"malformed row at byte 18")
        # Reverse wrap reads the bad tail but retains the previous row's hit.
        trial.frame(b"[", marker=b"[ wrap")
        trial.frame(b"[", marker=b"byte 3 ")
        trial.finish()


def column_live():
    with pager.run("--table=tsv", pipe=True) as trial:
        table(trial, b"", b"waiting  live")
        trial.child.stdin.write(b"id\tid\n")
        table(trial, b"", b"row 1 col 1")
        table(trial, b"l", b"row 1 col 2")
        trial.frame(b'/\x06"\r', marker=b"waiting for input")
        trial.child.stdin.write(b'k\t"c"')
        trial.frame(marker=b"0..11")
        trial.child.stdin.write(b'"d"\tx\r')
        trial.frame(marker=b"0..17")
        assert b"waiting for input" in trial.screen.pending
        assert b"\x1b[7m" not in trial.screen.body[2]
        trial.child.stdin.write(b"\n")
        trial.frame(marker=b"byte 10 ")
        trial.frame(b"]", marker=b"waiting for input")
        trial.child.stdin.write(b'k\t""""')
        trial.frame(marker=b"0..24")
        assert b"waiting for input" in trial.screen.pending
        trial.child.stdin.close()
        trial.frame(marker=b"byte 21 ")
        trial.finish()

    # Preserve the whole first record for t, even though the selected
    # source line starts at 3. A later row has a provisional hit but
    # cannot finish within history.
    history = (1 << 20) - 2 * (1 << 14) - 9
    with pager.run("--table=csv", pipe=True) as trial:
        termios.tcsetwinsize(1, (5, 128))
        table(trial, b"", b"waiting  live")
        trial.frame(b"/\x06hit\r", marker=b"waiting for input")
        first = b'"a\nhit",qq\n'
        trial.child.stdin.write(first)
        trial.frame(marker=b"byte 3 ")
        remaining = memoryview(b'hit,"'.ljust(history - len(first), b"x"))
        while remaining:
            n = os.write(trial.child.stdin.fileno(), remaining[:16384])
            remaining = remaining[n:]
            trial.frame(marker=b"0..%d" % (history - len(remaining)))
        assert b"paused: Space" in trial.screen.pending, trial.screen.pending
        table(trial, b"t", b"row 1 col 1")
        trial.frame(b"/\x06hit\r", marker=b"byte 3 ")
        trial.frame(b"]", marker=b"waiting for input")
        trial.frame(b" ", marker=b"waiting for input")
        trial.child.stdin.write(b"x" * len(first))
        trial.frame(marker=b"record exceeds live history")
        assert b"\x1b[7m" not in trial.screen.body[1]
        trial.finish()


def exercise():
    column_search()
    column_burst()
    column_restart()
    column_rewrite()
    column_errors()
    column_live()
    scroll_burst()
    automatic()
    wide_header()
    entry_and_cancellation()
    select()
    source()
    malformed()
    live()
    retention()
    live_header()
    large()


if __name__ == "__main__":
    pager.suite(exercise)
