"""Public literal and regex search and context recovery on a private command PTY."""

import os
import re
from pathlib import Path
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pager

INVERSE = b"\x1b[7m"


def search(trial, key, query, marker=b"match"):
    trial.frame(key, marker=key + b" ")
    return trial.frame(query + b"\r", marker=marker)


def incremental():
    path = Path("preview")
    path.write_bytes(b"home\nbay\nnear\nmid\nfar\nbanana\nband\nbanana again\n")
    with pager.run(path) as trial:
        original = trial.frame()
        trial.frame(b"/", marker=b"/ ")
        first = trial.frame(b"ba", marker=b"/ ba")
        assert INVERSE + b"ba" in first[1] and b"y" in first[1], first
        hit = trial.frame(b"n", marker=b"/ ban")
        assert INVERSE + b"ban" in hit[1] and b"ana" in hit[1], hit
        later = trial.frame(b"\x0e", marker=b"/ ban")
        assert b"d" in later[1] and INVERSE + b"ban" in later[1], later
        assert trial.frame(b"\x10", marker=b"/ ban") == hit
        assert trial.frame(b"x", marker=b"not found") == original
        assert trial.frame(b"\x7f", marker=b"/ ban") == hit
        assert trial.frame(b"\x7f", marker=b"/ ba") == first
        assert trial.frame(b"\x15", marker=b"/ ") == original
        trial.frame(b"ban", marker=b"/ ban")
        assert trial.frame(b"\x0e", marker=b"/ ban") == later
        assert trial.frame(b"\r", marker=b"match") == later
        # Escape restores both the selected hit and the last committed query.
        trial.frame(b"?", marker=b"? ")
        assert b"home" in pager.CSI.sub(b"", trial.frame(b"home", marker=b"? home")[1])
        assert trial.frame(b"\x1b") == later
        last = trial.frame(b"]", marker=b"match")
        assert b"again" in last[1]
        trial.frame(b"/", marker=b"/ ")
        assert trial.frame(b"ban", marker=b"/ ban  ^N next") == last
        assert trial.frame(b"\x0e", marker=b"^N wrap") == last
        assert trial.frame(b"\x0e", marker=b"^N next") == hit
        assert trial.frame(b"\x1b") == last
        trial.finish()

    with pager.run("--paging=always", pipe=True) as trial:
        trial.frame()
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"needle", marker=b"/ needle")
        trial.child.stdin.write(b"head\nneedle\n")
        assert INVERSE + b"needle" in trial.frame(marker=b"/ needle")[1]
        assert b"head" in trial.frame(b"\x1b")[1]
        trial.finish()


def comments():
    path = Path("comments.rs")
    path.write_bytes(b'let s = "hit"; /* hit */ hit(); // hit\n' + b"tail\n" * 6)
    with pager.run(path) as trial:
        trial.frame()
        search(trial, b"/", b"hit", b"byte 9")
        for at in (18, 25, 35):
            trial.frame(b"]", marker=f"byte {at}".encode())
        trial.frame(b"G")
        search(trial, b"?", b"hit", b"byte 35")
        for at in (25, 18, 9):
            trial.frame(b"[", marker=f"byte {at}".encode())
        trial.frame(b"g")
        search(trial, b"/", b"\x14hit", b"byte 18")
        last = trial.frame(b"]", marker=b"byte 35")
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"hit", marker=b"/ hit  ^N next")
        trial.frame(b"\x14", marker=b"/ comments hit  ^N next")
        assert trial.frame(b"\x1b", marker=b"byte 35") == last
        # Escape followed by [ starts an arrow sequence. Wrap forward instead.
        trial.frame(b"]", marker=b"end")
        trial.frame(b"]", marker=b"byte 18")
        trial.frame(b"G")
        search(trial, b"?", b"", b"byte 35")
        trial.frame(b"[", marker=b"byte 18")
        trial.frame(b"[", marker=b"start")
        trial.frame(b"[", marker=b"byte 35")
        trial.frame(b"g")
        search(trial, b"/", b"\x14*/ hit", b"no match")
        trial.finish()

    plain = Path("notes.txt")
    plain.write_bytes(b"// hit\n" * 6)
    with pager.run(plain) as trial:
        trial.frame()
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"\x14hit", marker=b"comments unavailable")
        trial.frame(b"\x14", marker=b"/ hit  ^N next")
        trial.frame(b"\r", marker=b"byte 3")
        trial.finish()
    with pager.run(plain, path, plain) as trial:
        trial.frame()
        search(trial, b"/", b"\x14hit", b"byte 18")
        trial.frame(b"G")
        search(trial, b"?", b"\x14hit", b"byte 35")
        trial.finish()

    # The first hit straddles the lexer's unconsumed tail. The second is
    # inside the outer Rust comment after a nested close.
    data = (b"/*" + b"x" * 16120 + b"needle" + b"x" * 60000
            + b"\n/*inner*/ needle */ needle\n"
            + b'r###"// needle"### /*abc*//*def*/\n' + b"tail\n" * 14000)
    path.write_bytes(data)
    second = data.index(b"needle", 16123)
    with pager.run(path, mono=True) as trial:
        trial.frame()
        trial.frame(b"G")
        search(trial, b"?", b"\x14needle", f"byte {second}".encode())
        trial.frame(b"[", marker=b"byte 16122")
        trial.frame(b"]", marker=f"byte {second}".encode())
        trial.frame(b"g")
        search(trial, b"/", b"\x14*//*", b"no match")
        search(trial, b"/", b"\x14/*abc*/", f"byte {data.index(b'/*abc')}".encode())
        # Nested delimiters do not restart the outer domain. The first
        # hit straddles a lexer cut and the closing delimiter is much later.
        trial.frame(b"g")
        search(trial, b"/", b"\x14\x12needle", b"byte 16122 ")
        trial.frame(b"][", marker=b"comment match  [] prev/next  byte 16122 ")
        trial.frame(b"]", marker=f"byte {second} ".encode())
        trial.frame(b"]", marker=b"] wrap")
        trial.finish()

    with pager.run("--paging=always", "-lrs", pipe=True) as trial:
        trial.frame()
        search(trial, b"/", b"\x14needle", b"waiting")
        trial.child.stdin.write(b'let s = "needle"; /')
        trial.frame(marker=b"0..19")
        trial.child.stdin.write(b"* needle */\n")
        trial.frame(marker=b"byte 21")
        trial.child.stdin.close()
        trial.frame(marker=b"EOF")
        trial.finish()


def comment_hit(trial, key, at, text=None):
    """Distinguish an empty hit by its status and the absence of inverse."""
    # The prior span may have the same start while the new scan runs.
    label = b"comment match" if text else b"empty match"
    frame = trial.frame(key, marker=label + b"  [] prev/next  byte %d " % at)
    assert re.findall(rb"\x1b\[7m([^\x1b]*)", frame[1]) == ([text] if text else []), frame
    return frame


def comment_regex():
    # Each comment is its own haystack. The first ends at 7, where the
    # second begins, so $ and a match at the next start share byte 7.
    path = Path("blocks")
    path.write_bytes(b"/*abc*//*def*/")
    scoped = rb"$|/\*d" + b"\r"
    with pager.run("--paging=always", "-lrs", path, mono=True) as trial:
        trial.frame()
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"\x14\x12", marker=b"/ comments regex ")
        trial.frame(scoped[:-1], marker=b"/ comments regex " + scoped[:-1] + b"  empty")
        assert INVERSE + b"/*d" in trial.frame(b"\x0e", marker=b"^N next")[1]
        trial.frame(b"\x10", marker=b"  empty")
        comment_hit(trial, b"\r", 7)
        comment_hit(trial, b"]", 7, b"/*d")
        comment_hit(trial, b"[", 7)
        comment_hit(trial, b"]", 7, b"/*d")
        comment_hit(trial, b"]", 14)
        trial.frame(b"G")
        trial.frame(b"?", marker=b"? ")
        trial.frame(b"\x14\x12", marker=b"? comments regex ")
        comment_hit(trial, scoped, 14)
        comment_hit(trial, b"[", 7, b"/*d")
        comment_hit(trial, b"[", 7)
        comment_hit(trial, b"]", 7, b"/*d")
        # Two empty positions at 7 are one visit.
        trial.frame(b"g")
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"\x14\x12", marker=b"/ comments regex ")
        comment_hit(trial, b"^|$\r", 0)
        comment_hit(trial, b"]", 7)
        comment_hit(trial, b"]", 14)
        # A match cannot extend into the next comment, in either toggle order.
        trial.frame(b"g")
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"\x12\x14", marker=b"/ comments regex ")
        found = comment_hit(trial, b"c.*\r", 4, b"c*/")
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"\x14\x12", marker=b"/ comments regex ")
        assert trial.frame(b"\x1b", marker=b"byte 4 ") == found
        trial.frame(b"/", marker=b"/ ")
        assert b"comments regex" not in pager.CSI.sub(b"", trial.screen.pending)
        trial.frame(b"\x14\x12c.*", marker=b"/ comments regex c.*  ^N")
        trial.frame(b"\x12", marker=b"/ comments c.*  not found")
        trial.frame(b"\x12\x14", marker=b"/ regex c.*  ^N")
        trial.frame(b"\x15\x14" + rb"\*/(?=/\*)" + b"\r", marker=b"no match")
        trial.finish()

    # $ is the end of each comment, not an internal CRLF. A block can
    # match its CRLF. A line comment excludes its terminator.
    path = Path("crlf.rs")
    path.write_bytes(b"/*a\r\nb*/\r\n//cd\r\n" + b"tail\r\n" * 6)
    with pager.run(path, mono=True) as trial:
        trial.frame()
        for query, marker in [(b"a$", b"no match"), (rb"a\r\nb", b"byte 2 "),
                              (b"d$", b"byte 13 "), (rb"d\r", b"no match")]:
            trial.frame(b"g")
            search(trial, b"/", b"\x14\x12" + query, marker)
        trial.finish()

    # A comment closed by a later write is searched before the pipe ends.
    with pager.run("--paging=always", "-lrs", pipe=True) as trial:
        trial.frame()
        search(trial, b"/", b"\x14\x12" + rb"\*/$", b"waiting")
        trial.child.stdin.write(b"/*abc*")
        waiting = trial.frame(marker=b"0..6")
        assert b"waiting" in trial.screen.pending and INVERSE not in waiting[1], waiting
        trial.child.stdin.write(b"/\n")
        comment_hit(trial, b"", 5, b"*/")
        trial.child.stdin.close()
        trial.frame(marker=b"EOF")
        trial.finish()


def comment_resume():
    # A live open block may resolve a reverse anchor immediately, but its
    # internal LF is not a domain end. Only real EOF can settle the final $.
    with pager.run("--paging=always", "-lrs", pipe=True) as trial:
        trial.frame()
        trial.child.stdin.write(b"/*head\n")
        trial.frame(marker=b"0..7")
        search(trial, b"?", b"\x14\x12^", b"empty match")
        search(trial, b"/", b"\x14\x12$", b"waiting")
        trial.child.stdin.write(b"tail")
        trial.frame(marker=b"0..11")
        assert b"waiting" in trial.screen.pending
        trial.child.stdin.close()
        trial.frame(marker=b"byte 11 ")
        trial.finish()

    # A repeated query can restart inside a block. Never synthesise ^
    # at a cached lexer cut. Do preserve the bytes for lookbehind.
    path = Path("continued.rs")
    data = b"/*" + b"a" * 32000 + b"here!\nlast!*/\n" + b"x" * 90000
    path.write_bytes(data)
    with pager.run(path, mono=True) as trial:
        trial.frame()
        trial.frame(b"G")
        search(trial, b"?", b"\x14\x12" + rb"^|(?<=here)!", b"byte 32006 ")
        trial.frame(b"[", marker=b"empty match  [] prev/next  byte 0 ")
        trial.frame(b"]", marker=b"byte 32006 ")
        trial.finish()


def json_keys():
    path = Path("names.json")
    data = br'{"id":"id","\u0069d":2}'
    path.write_bytes(data)
    with pager.run("--paging=always", path) as trial:
        trial.frame()
        first = search(trial, b"/", b"\x0bid", b"key match")
        assert INVERSE + b"id" in first[1] and b"byte 2 " in trial.screen.pending, first
        last = trial.frame(b"]", marker=b"byte 12 ")
        # Syntax can split the escape and its remaining digits into
        # different colours. Inspect the entire selected spelling.
        assert b"".join(re.findall(rb"\x1b\[7m(.*?)\x1b\[27m", last[1])) == br"\u0069d", last
        trial.frame(b"]", marker=b"end")
        trial.frame(b"]", marker=b"byte 2 ")
        trial.frame(b"G")
        search(trial, b"?", b"", b"byte 12 ")
        trial.frame(b"[", marker=b"byte 2 ")
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"\x0bi", marker=b"not found")
        trial.frame(b"d", marker=b"/ key id  ^N next")
        assert trial.frame(b"\x0e", marker=b"^N next") == last
        assert trial.frame(b"\x10", marker=b"^N next") == first
        trial.frame(b"\x0b", marker=b"/ id  ^N next")
        trial.frame(b"\x0e", marker=b"^N next")
        assert trial.frame(b"\x1b", marker=b"byte 2 ") == first
        assert trial.frame(b"]", marker=b"byte 12 ") == last
        trial.finish()

    # Reject an early candidate even on reverse search. The aliases
    # control colour only. The grammar used for key search is strict.
    invalid = Path("strict.jsonc")
    invalid.write_bytes(data + b" // trailing comment\n")
    with pager.run("--paging=always", invalid) as trial:
        original = trial.frame()
        assert search(trial, b"/", b"\x0bid", b"invalid JSON") == original
        trial.frame(b"G")
        search(trial, b"?", b"", b"invalid JSON")
        trial.finish()

    # A large object needs multiple validation grants even after a hit.
    # JSONL can still use the containing row as a restart in either direction.
    path = Path("rows.ndjson")
    rows = [br'{"x":"id"}', br'{"id":1}!', br'{"id":0,"s":"' + b"a" * 85000
            + br'","items":[{"\u0069d":1}]}', br'{"id":2}']
    data = b"\r\n".join(rows)
    path.write_bytes(data)
    expected = [data.index(rows[2])+2, data.index(b"\\u"), data.index(rows[3])+2]
    def at(i):
        return b"byte %d " % expected[i]
    with pager.run("--paging=always", path) as trial:
        trial.frame()
        search(trial, b"/", b"\x0bid", at(0))
        assert b"skipped malformed, key match" in trial.screen.pending
        for key, i in [(b"]", 1), (b"]", 2), (b"[", 1), (b"[", 0)]:
            trial.frame(key, marker=at(i))
        trial.frame(b"G")
        search(trial, b"?", b"\x0bid", at(2))
        trial.frame(b"g")
        search(trial, b"/", b"\x0bmissing", b"skipped malformed, no match")
        trial.finish()


def json_member():
    # Every spelling is significant. The next nested k belongs to the
    # third value, and reverse from that value must skip its own key.
    path = Path("member.json")
    doc = br'{"k":1,"k":2.0,"\u006b":{"k":-1.2300e+04}}'
    assert doc[8:9] == b"k" and doc[11:14] == b"2.0"
    assert doc[16:22] == br"\u006b" and doc[24:41] == br'{"k":-1.2300e+04}'
    for mono in [True, False]:
        path.write_bytes(doc)
        with pager.run("--paging=always", path, mono=mono) as trial:
            def at(key, start, spelling):
                body = trial.frame(key, marker=b"byte %d " % start)
                assert pager.CSI.sub(b"", body[1]) == doc, body
                assert pager.CSI.sub(b"", body[1].split(INVERSE)[0]) == doc[:start], body
                assert b"".join(inverse(body)) == spelling, body
                return body

            trial.frame()
            at(b"/\x0bk\r", 2, b"k")
            second = at(b"]", 8, b"k")
            value = at(b"\x0b", 11, b"2.0")
            assert b"^K key" in trial.screen.pending
            trial.frame(b"/missing", marker=b"not found")
            assert at(b"\x1b", 11, b"2.0") == value
            assert at(b"\x0b", 8, b"k") == second
            assert b"^K value" in trial.screen.pending
            at(b"]", 16, br"\u006b")
            at(b"\x0b", 24, br'{"k":-1.2300e+04}')
            at(b"]", 26, b"k")
            at(b"\x0b", 29, b"-1.2300e+04")
            at(b"[", 16, br"\u006b")
            at(b"\x0b", 24, br'{"k":-1.2300e+04}')
            assert at(b"[", 8, b"k") == second
            if mono:
                # With a gutter the key and decimal wrap onto different rows.
                trial.frame(b"n", marker=b"byte 8 ")
                termios.tcsetwinsize(1, (5, 16))
                assert inverse(trial.frame()) == [b"k"]
                assert b"".join(inverse(trial.frame(b"\x0b"))) == b"2.0"
                termios.tcsetwinsize(1, (5, 80))
                trial.frame(marker=b"byte 11 ")
                assert at(b"n", 11, b"2.0") == value
                assert at(b"\x0b", 8, b"k") == second
            assert not inverse(trial.frame(b"\x1b", marker=b"find"))
            trial.finish()


def json_expand():
    path = Path("tree.json")
    data = br'{"k":1,"k":{"k":2.0,"more":[1,"}]"]},"tail":[3]}'
    expected = [br'{"k":1,"k":{', b'  "k": 2.0,', b'  "more": [', b'    1,',
                b'    "}]"', b'  ]', b'},"tail":[3]}']
    for mono in [True, False]:
        path.write_bytes(data)
        os.utime(path, (1_600_000_000, 1_600_000_000))
        with pager.run("--paging=always", path, mono=mono) as trial:
            def rows(body):
                result = [pager.CSI.sub(b"", row) for row in body.values()]
                while result and not result[-1]:
                    result.pop()
                return result

            trial.frame()
            search(trial, b"/", b"\x0bk", b"byte 2 ")
            key = trial.frame(b"]", marker=b"byte 8 ")
            value = trial.frame(b"\x0b", marker=b"byte 11 ")
            opened = trial.frame(b"p", marker=b"expanded")
            assert rows(opened) == expected[:4], opened
            assert rows(trial.frame(b"\x1b[B", marker=b"expanded")) == expected[1:5]
            assert trial.frame(b"k", marker=b"expanded") == opened
            trial.frame(b"jjj", marker=b"expanded")
            trial.observe(lambda: rows(trial.screen.body) == expected[3:])
            trial.frame(b"/missing", marker=b"/ missing  ^N wrap")
            assert rows(trial.frame(b"\x1b", marker=b"expanded")) == expected[3:]
            assert trial.frame(b"p", marker=b"byte 11 ") == value
            assert trial.frame(b"p", marker=b"expanded") == opened
            assert trial.frame(b"\x0b", marker=b"byte 8 ") == key
            trial.frame(b"\x0b", marker=b"byte 11 ")
            trial.frame(b"p", marker=b"expanded")
            if mono:
                # Accepting an unavailable scope abandons the expansion.
                trial.frame(b"/\x06x\r", marker=b"column unavailable")
                assert rows(trial.frame(b"j", marker=b"find")) == [data]
                search(trial, b"/", b"\x0bk", b"byte 2 ")
                trial.frame(b"]", marker=b"byte 8 ")
                trial.frame(b"\x0b", marker=b"byte 11 ")
                trial.frame(b"p", marker=b"expanded")
            inside = trial.frame(b"]", marker=b"byte 13 ")
            assert rows(inside) == [data] and inverse(inside) == [b"k"], inside
            trial.frame(b"[", marker=b"byte 8 ")
            trial.frame(b"\x0b", marker=b"byte 11 ")
            trial.frame(b"p", marker=b"expanded")
            if mono:
                pager.rewrite(path, 13, b"x")
                termios.tcsetwinsize(1, (5, 79))
                raw = trial.frame(marker=b"selection changed")
                assert rows(raw) == [data[:13] + b"x" + data[14:]]
            else:
                raw = trial.frame(b"\x1b", marker=b"find")
                assert rows(raw) == [data]
                search(trial, b"/", b"\x0bk", b"byte 2 ")
                trial.frame(b"]", marker=b"byte 8 ")
                trial.frame(b"\x0b", marker=b"byte 11 ")
                trial.frame(b"p", marker=b"expanded")
                trial.frame(b"/", marker=b"/ ")
                pager.rewrite(path, 13, b"x")
                termios.tcsetwinsize(1, (5, 79))
                draft = trial.frame(marker=b"/ ")
                assert rows(draft) == [data[:13] + b"x" + data[14:]]
                assert not inverse(draft)
                raw = trial.frame(b"\x1b", marker=b"find")
            assert not inverse(raw)
            trial.finish()


def json_expand_files():
    # The configured command has different scope in the next operand.
    config = Path("expand-config")
    config.write_text("paging=always\ntoggle_pretty=P\ntoggle_numbers=p\n")
    first, second = Path("tree.json"), Path("rows.jsonl")
    first.write_bytes(b'{"k":[1]}')
    second.write_bytes(b'{"k":[2]}\n')
    with pager.run("--config", config, first, second, mono=True) as trial:
        trial.frame()
        search(trial, b"/", b"\x0bk", b"byte 2 ")
        trial.frame(b"\x0b", marker=b"P expand")
        body = trial.frame(b"P", marker=b"expanded  P source")
        assert pager.CSI.sub(b"", body[3]) == b"]}", body
        raw = trial.frame(b" ", marker=b"P pretty")
        assert raw[1] == b'{"k":[2]}' and not inverse(raw), raw
        body = trial.frame(b"P", marker=b"P source")
        assert body[1] == b"{" and body[3] == b"    2", body
        trial.finish()


def json_expand_pieces():
    # One number per display piece. Earlier layout states are evicted
    # before reverse traversal, with several recovery grants still to go.
    path = Path("cuts.json")
    step = 16384 - 4
    data = bytearray(b'{"k":[')
    for i in range(16):
        data.extend(b"%d," % i)
        data.extend(b" " * ((i + 1) * step - len(data)))
    data.extend(b'16],"tail":[3]}')
    path.write_bytes(data)
    expected = [b'{"k":['] + [b"  %d," % i for i in range(16)] + [b"  16", b'],"tail":[3]}']
    with pager.run("--paging=always", path, mono=True) as trial:
        trial.frame()
        search(trial, b"/", b"\x0bk", b"byte 2 ")
        value = trial.frame(b"\x0b", marker=b"byte 5 ")
        for key, top in [(b"p", 0), (b" ", 4), (b" ", 8), (b" ", 12), (b" ", 16),
                         (b"b", 12), (b"b", 8), (b"b", 4), (b"b", 0)]:
            body = trial.frame(key, marker=b"expanded")
            actual = [pager.CSI.sub(b"", row) for row in body.values() if row]
            assert actual == expected[top:top+4], (top, actual)
            if key == b" " and top == 12:
                trial.frame(b"/missing", marker=b"/ missing  ^N wrap")
                trial.frame(b"\x1bj", marker=b"expanded")
                trial.observe(lambda: [pager.CSI.sub(b"", r) for r in
                                       trial.screen.body.values() if r] == expected[13:17])
                trial.frame(b"k", marker=b"expanded")
        assert trial.frame(b"p", marker=b"byte 5 ") == value
        trial.finish()


def json_member_revision():
    # The key and its value occupy different pages. A malformed suffix
    # after both cannot publish either half of the previous selection.
    path = Path("span.json")
    start = 65536
    doc = (b'{"k":1,"k":'.ljust(start) + b'2.0}').ljust(2 * start + 1)
    path.write_bytes(doc)
    os.utime(path, (1_600_000_000, 1_600_000_000))
    with pager.run("--paging=always", path, mono=True) as trial:
        trial.frame()
        trial.frame(b"G")
        key = search(trial, b"?", b"\x0bk", b"byte 8 ")
        assert key[1].startswith(INVERSE + b"k\x1b[27m", 8), key
        value = trial.frame(b"\x0b", marker=b"byte 65536 ")
        assert inverse(value) == [b"2.0"], value
        assert trial.frame(b"\x0b", marker=b"byte 8 ") == key
        pager.rewrite(path, len(doc) - 1, b"!")
        mark = len(trial.trace)
        assert not inverse(trial.frame(b"\x0b", marker=b"selection changed"))
        search(trial, b"/", b"", b"invalid JSON")
        # Ctrl-K on a rejected result cannot recover the old value.
        trial.frame(b"\x0bn", marker=b"invalid JSON")
        assert INVERSE not in trial.trace[mark:]
        trial.finish()


def json_member_retention():
    # Even with a fresh prompt open over the value, backpressure must
    # protect the piece containing the key until the jump is released.
    head = b'{"k":'.ljust(16384) + b'2.0}\n'
    with pager.run("--paging=always", "-ljsonl", pipe=True, mono=True) as trial:
        trial.frame()
        termios.tcsetwinsize(1, (5, 120))
        search(trial, b"/", b"\x0bk", b"waiting")
        trial.child.stdin.write(head[:16384])
        trial.frame(marker=b"0..16384")
        trial.child.stdin.write(head[16384:])
        key = trial.frame(marker=b"byte 2 ")
        value = trial.frame(b"\x0b", marker=b"byte 16384 ")
        assert inverse(value) == [b"2.0"], value
        # Subsequent records should not displace the beginning of this one.
        fill_history(trial, head.ljust(HISTORY), len(head))
        trial.frame(b"/", marker=b"/ ")
        trial.child.stdin.write(b"\n")
        trial.frame(b"\x1b", marker=b"paused: Space")
        assert trial.frame(b"\x0b", marker=b"byte 2 ") == key
        trial.frame(b"\x0b", marker=b"byte 16384 ")
        assert not inverse(trial.frame(b" ", marker=b"1..%d" % (HISTORY + 1)))
        trial.finish()


def json_key_reversal():
    # The two endpoint keys survive both edits. They cannot establish
    # adjacency or the validity of the rest of the document.
    path = Path("reverse.json")
    data = b'{"id":0,"ix":1,"id":2} '
    for edit, previous in ((None, 2), ((10, b"d"), 9), ((len(data) - 1, b"!"), None)):
        path.write_bytes(data)
        os.utime(path, (1_600_000_000, 1_600_000_000))
        with pager.run("--no-config", "--paging=always", path, mono=True) as trial:
            def hit(key, at):
                row = trial.frame(key, marker=b"/ key id  ^N next")[1]
                assert row.count(INVERSE) == 1 and row.startswith(INVERSE + b"id\x1b[27m", at), row

            trial.frame()
            trial.frame(b"/\x0bi", marker=b"/ key i  not found")
            hit(b"d", 2)
            hit(b"\x0e", 16)
            if edit:
                pager.rewrite(path, *edit)
            if previous is None:
                row = trial.frame(b"\x10", marker=b"/ key id  invalid JSON")[1]
                assert INVERSE not in row, row
            else:
                hit(b"\x10", previous)
            trial.finish(b"\rq")


def json_key_rewrite():
    path = Path("dense.json")
    data = b'{"id":"id","rows":[' + b'{"k":10},' * 512 + br'{}],"\u0069d":2} '
    path.write_bytes(data)
    os.utime(path, (1_600_000_000, 1_600_000_000))
    with pager.run("--paging=always", path, mono=True) as trial:
        trial.frame()
        trial.frame(b"/\x0bi", marker=b"/ key i  not found")
        # A permission change can invalidate cache reuse but leaves the
        # open document readable. The next edit invalidates the last byte.
        path.chmod(path.stat().st_mode ^ 0o100)
        hit = trial.frame(b"d", marker=b"/ key id  ^N next")
        assert INVERSE + b"id" in hit[1], hit
        trial.frame(b"\x7f", marker=b"/ key i  not found")
        pager.rewrite(path, len(data) - 1, b"!")
        invalid = trial.frame(b"d", marker=b"/ key id  invalid JSON")
        assert INVERSE not in b"".join(invalid.values()), invalid
        trial.finish(b"\rq")

    # In JSONL the matching record is the unit of validation. Renaming a
    # cached key in row one must select the occurrence in row two.
    path = Path("changed.jsonl")
    row = b'{"id":1}\n'
    path.write_bytes(row * 2)
    os.utime(path, (1_600_000_000, 1_600_000_000))
    with pager.run("--paging=always", path, mono=True) as trial:
        trial.frame()
        trial.frame(b"/\x0bi", marker=b"/ key i  not found")
        pager.rewrite(path, 3, b"x")
        hit = trial.frame(b"d\r", marker=b"byte 11 ")
        assert INVERSE + b"id" in hit[1], hit
        trial.frame(b"[", marker=b"start  [ wrap")
        trial.finish()


def json_key_restore():
    path = Path("bookmark.json")
    for change in ("rewrite", "chmod", "unchanged"):
        path.write_bytes(b'{"id":1}\n')
        os.utime(path, (1_600_000_000, 1_600_000_000))
        with pager.run("--paging=always", path, mono=True) as trial:
            trial.frame()
            first = trial.frame(b"/\x0bid\r", marker=b"key match  [] prev/next  byte 2 ")
            trial.frame(b"/\x0bi", marker=b"/ key i  not found")
            if change == "rewrite":
                pager.rewrite(path, 3, b"x")
                trial.frame(b"d", marker=b"/ key id  not found")
            elif change == "chmod":
                before = path.stat()
                path.chmod(before.st_mode ^ 0o100)
                if path.stat().st_ctime_ns == before.st_ctime_ns:
                    pager.restore_mtime(path, before)
            restored = trial.frame(b"\x1b")
            if change == "unchanged":
                assert restored == first and b"key match" in trial.screen.pending
            else:
                assert b"key match" not in trial.screen.pending
                assert restored[1] == (b'{"ix":1}' if change == "rewrite" else b'{"id":1}'), restored
            # Reuse the accepted key, not the abandoned draft.
            trial.frame(b"/\r", marker=b"no match" if change == "rewrite" else b"key match")
            if change == "chmod":
                trial.frame(b"/", marker=b"/ ")
                assert trial.frame(b"\x1b", marker=b"key match") == first
            trial.finish()


def json_keys_live():
    # One complete candidate on both pipes. Only the record stream
    # may commit at LF. The single document is invalidated by a suffix.
    for lang in ("json", "jsonl"):
        with pager.run("--paging=always", "-l", lang, pipe=True) as trial:
            trial.frame()
            search(trial, b"/", b"\x0bid", b"waiting")
            trial.child.stdin.write(b'{"\\u00')
            trial.frame(marker=b"0..6")
            trial.child.stdin.write(b'69d":0}\r\n')
            if lang == "json":
                trial.frame(marker=b"0..15")
                assert b"waiting" in trial.screen.pending and INVERSE not in trial.screen.body[1]
                trial.child.stdin.write(b"!")
                trial.frame(marker=b"invalid JSON")
            else:
                trial.frame(marker=b"byte 2 ")
                assert inverse(trial.frame(b"\x0b", marker=b"byte 11 ")) == [b"0"]
                trial.frame(b"]", marker=b"waiting")
                trial.child.stdin.write(b'{"id":2}')
                trial.frame(marker=b"0..23")
                assert b"waiting" in trial.screen.pending
                trial.child.stdin.close()
                trial.frame(marker=b"byte 17 ")
            trial.finish()

    with pager.run("--paging=always", "-ljson", pipe=True) as trial:
        trial.frame()
        search(trial, b"/", b"\x0bid", b"waiting")
        trial.child.stdin.write(b'{"id":1}')
        trial.frame(marker=b"0..8")
        trial.frame(b"\x1b", marker=b"live")
        trial.child.stdin.close()
        assert INVERSE not in trial.frame(marker=b"EOF")[1]
        search(trial, b"/", b"\x0bid", b"byte 2 ")
        trial.finish()


def json_key_pressure():
    history = (1 << 20) - 2 * (1 << 14) - 9
    for lang, prefix in [("json", b'{"id":1,'), ("json", b'{"other":1,'),
                         ("jsonl", b'{"other":1,')]:
        with pager.run("--paging=always", "-l", lang, pipe=True) as trial:
            trial.frame()
            search(trial, b"/", b"\x0bid", b"waiting")
            remaining = memoryview(prefix.ljust(history, b" "))
            while remaining:
                n = os.write(trial.child.stdin.fileno(), remaining[:16384])
                remaining = remaining[n:]
                marker = b"0..%d" % (history - len(remaining)) if remaining else b"paused: Space"
                trial.frame(marker=marker)
            if prefix.startswith(b'{"id"'):
                trial.observe(lambda: b"JSON exceeds live history" in trial.screen.pending)
                assert INVERSE not in trial.screen.body[1]
            else:
                trial.frame(b" ", marker=b"waiting")
                trial.child.stdin.write(b'"id":1}')
                trial.child.stdin.close()
                trial.frame(marker=b"byte %d " % (history+1))
                if lang == "json":
                    trial.frame(b"g")
                    search(trial, b"/", b"\x0bid", b"history expired")
            trial.finish()


def exercise():
    path = Path("code.rs")
    path.write_bytes(b"fn first() {}\n" * 6 + b"fn banana() {}\n" + b"fn last() {}\n" * 6)
    with pager.run(path) as trial:
        original = trial.frame()
        row = search(trial, b"/", b"ana")[1]
        assert INVERSE + b"ana" in row and b"38;2;" in row, row
        assert pager.CSI.sub(b"", row) == b"fn banana() {}"
        second = trial.frame(b"]", marker=b"match")[1]
        assert second != row and INVERSE + b"ana" in second, second
        trial.frame(b"]", marker=b"end")
        assert trial.frame(b"]", marker=b"wrapped")[1] == row
        trial.frame(b"[", marker=b"start")
        assert trial.frame(b"[", marker=b"wrapped")[1] == second
        assert trial.frame(b"n", marker=b"match")[1].startswith(b"   7 ")
        trial.frame(b"n", marker=b"match")
        trial.frame(b"\x1b")
        assert INVERSE not in trial.frame(b"g")[1]
        trial.frame(b"/", marker=b"/ ")
        assert trial.frame(b"cancel\x1b") == original
        trial.frame(b"G")
        assert INVERSE + b"last" in search(trial, b"?", b"last")[1]
        assert f"byte {path.read_bytes().rfind(b'last')}".encode() in trial.screen.pending, trial.screen.pending
        trial.frame(b"G")
        assert INVERSE + b"banana" in search(trial, b"?", b"bananx\x7fa")[1]
        trial.finish()



def markdown():
    path = Path("notes.md")
    path.write_bytes(b"**aaa**\n" + b"trailer\n" * 6)
    with pager.run(path) as trial:
        original = trial.frame()
        assert pager.CSI.sub(b"", original[1]) == b"aaa"
        hit = search(trial, b"/", b"**", b"raw source")
        assert INVERSE + b"**" in hit[1] and pager.CSI.sub(b"", hit[1]) == b"**aaa**"
        assert trial.frame(b"]", marker=b"raw source")[1] != hit[1]
        assert trial.frame(b"\x1b") == original
        hit = search(trial, b"/", b"aa")
        assert pager.CSI.sub(b"", hit[1]) == b"aaa" and INVERSE + b"aa" in hit[1]
        assert trial.frame(b"\x1b") == original
        trial.finish()


def inverse(frame):
    return re.findall(rb"\x1b\[7m([^\x1b]*)", b"".join(frame.values()))


def markdown_comments():
    # Only the comment inside the Rust fence is searchable with Ctrl-T.
    # The same spelling in prose stays ordinary source text.
    path = Path("fenced.md")
    data = b"~~~~rust\n/*\nfn\n*/\n~~~~\n**aaa**\n/*fn*/\n"
    path.write_bytes(data)
    assert data[12:14] == data[33:35] == b"fn"
    found = b"comment match  [] prev/next  byte 12 "
    with pager.run("--paging=always", path, mono=True) as trial:
        trial.frame()
        search(trial, b"/", b"fn", b"  match  [] prev/next  byte 12 ")
        trial.frame(b"]", marker=b"  match  [] prev/next  byte 33 ")
        for mode in (b"\x14", b"\x14\x12"):
            trial.frame(b"g")
            hit = search(trial, b"/", mode + b"fn", found)
            assert inverse(hit) == [b"fn"], hit
            trial.frame(b"]", marker=b"end  ] wrap")
            assert trial.frame(b"]", marker=b"wrapped " + found) == hit
            trial.frame(b"G")
            assert search(trial, b"?", mode + b"fn", found) == hit
            trial.frame(b"[", marker=b"start  [ wrap")
            assert trial.frame(b"[", marker=b"wrapped " + found) == hit
        trial.finish()


def markdown_live_closer(tail, text):
    # A run of tildes cannot close the fence, or become comment text,
    # until its line ends. The run spans more than one page and write.
    run = 16385
    with pager.run("--paging=always", "-lmd", pipe=True, mono=True) as trial:
        trial.frame()
        trial.child.stdin.write(b"~~~rust\n/*\n")
        trial.frame(marker=b"0..11")
        search(trial, b"/", b"\x14\x12~|$", b"waiting")
        remaining = memoryview(b"~" * run)
        while remaining:
            n = os.write(trial.child.stdin.fileno(), remaining[:16384])
            remaining = remaining[n:]
            frame = trial.frame(marker=b"0..%d" % (11 + run - len(remaining)))
            assert b"waiting" in trial.screen.pending and not inverse(frame), frame
        # A true closer ends the comment at 11, where only $ can match.
        # A late byte makes the line code, whose first tilde is at 11.
        trial.child.stdin.write(tail)
        label = b"comment match" if text else b"empty match"
        frame = trial.frame(marker=label + b"  [] prev/next  byte 11 ")
        assert inverse(frame) == ([text] if text else []), frame
        trial.child.stdin.close()
        trial.frame(marker=b"EOF")
        trial.finish()


def markdown_languages():
    # An alias with options selects Rust. Keep the same span in both
    # modes, ignoring metadata, strings, prose and unrecognised code.
    path = Path("modes.mdown")
    data = (b"~~~unknown\n/*hit*/\n~~~\n~~~jsonl\n//hit\n~~~\n"
            b"~~~~RS,ignore /*hit*/\r\n\"//hit\"\r\n/* hit\n~~~\n~~~~ hit\n~~~~~\r\n"
            b"~~~python\nhit #hit\n~~~\n~~~rust\n//hit")
    path.write_bytes(data)
    hits = [data.index(token) + token.index(b"hit")
            for token in (b"/* hit", b"~~~~ hit", b"#hit", b"~~~rust\n//hit")]
    with pager.run(path, mono=True) as trial:
        trial.frame()
        for mode in (b"\x14", b"\x14\x12"):
            trial.frame(b"g")
            search(trial, b"/", mode + b"hit", b"byte %d " % hits[0])
            for at in hits[1:]:
                comment_hit(trial, b"]", at, b"hit")
            trial.frame(b"]", marker=b"end  ] wrap")
            trial.frame(b"G")
            search(trial, b"?", mode + b"hit", b"byte %d " % hits[-1])
            for at in reversed(hits[:-1]):
                comment_hit(trial, b"[", at, b"hit")
            trial.frame(b"[", marker=b"start  [ wrap")
        trial.finish()


def markdown_replay():
    # Long lines cross several lexer grants. The first closing run is
    # disproved at its last byte. The second closes at EOF, even if a
    # reverse walk restarts inside the run with a pending block comment.
    path = Path("wide.md")
    run = b"~" * (5 * 16384 - 1)
    head = b"~~~rust\n/*\n"
    path.write_bytes(head + run + b"!\n" + run)
    last = len(head) + len(run) - 1
    with pager.run(path, mono=True) as trial:
        trial.frame()
        for mode in (b"\x14", b"\x14\x12"):
            trial.frame(b"G")
            search(trial, b"?", mode + b"~", b"byte %d " % last)
            trial.frame(b"]", marker=b"end  ] wrap")
        trial.frame(b"g")
        search(trial, b"/", b"\x14\x12$", b"empty match  [] prev/next  byte %d " % (last + 3))
        trial.finish()


def markdown_closers():
    # A closer is optional spaces, one unbroken run of the opener's marker
    # at least as long, optional spaces and the line end. Any other line
    # stays in the body, for paint and for comment search alike.
    page = 1 << 14
    data = (b"~~~~rust\n/*\nkey 1\n~~ ~~\nkey 2\n~~~~ ~\nkey 3\n"
            b"  ~~~~~  \nkey 4\n~~~rust\n/*\n")
    # Lexer fragments start relative to each line. Both kinds of
    # invalid split and the true CRLF closer span multiple fragments.
    data += b"~~" + b" " * page + b"~\nkey 5\n"
    data += b"~~~" + b" " * page + b"~\nkey 6\n"
    data += b"~" * (page + 1) + b"  \r\nkey 7\n"
    path = Path("closers.md")
    path.write_bytes(data)
    hits = [data.index(b"key %d" % n) for n in (1, 2, 3, 5, 6)]

    def prose(row, text):
        return pager.CSI.sub(b"", row) == text and b"38;2;" not in row

    with pager.run("--paging=always", path) as trial:
        trial.frame()

        def at(key, n):
            return trial.frame(key, marker=b"comment match  [] prev/next  byte %d " % n)

        for mode in (b"\x14", b"\x14\x12"):
            trial.frame(b"g")
            trial.frame(b"/", marker=b"/ ")
            at(mode + b"key\r", hits[0])
            trial.observe(lambda: b"38;2;" in trial.screen.body[1])
            paint = trial.screen.body[1].split(INVERSE)[0]
            assert b"38;2;" in paint, trial.screen.body
            for n in hits[1:]:
                # The row after each false closer is still comment text.
                # Paint may settle after the status, so wait for it.
                at(b"]", n)
                trial.observe(lambda: trial.screen.body[1].startswith(paint))
                if n == hits[2]:
                    assert prose(trial.screen.body[3], b"key 4"), trial.screen.body
            trial.frame(b"]", marker=b"end  ] wrap")
            trial.frame(b"G")
            trial.observe(lambda: b"38;2;" in trial.screen.body[3])
            assert prose(trial.screen.body[4], b"key 7"), trial.screen.body
            trial.frame(b"?", marker=b"? ")
            at(mode + b"key\r", hits[-1])
            for n in hits[-2::-1]:
                at(b"[", n)
            trial.frame(b"[", marker=b"start  [ wrap")
        trial.finish()


def boundaries():
    first, second = Path("one"), Path("two")
    first.write_bytes(b"alpha\nsplit")
    second.write_bytes(b"here\nalphabet\n")
    with pager.run("--paging=always", first, second) as trial:
        trial.frame()
        search(trial, b"/", b"splithere", b"no match")
        search(trial, b"/", b"\x12split(?=here)", b"no match")
        assert INVERSE + b"here" in search(trial, b"/", b"\x12^here")[1]
        trial.frame(b"g")
        assert INVERSE + b"alpha" in search(trial, b"/", b"alpha")[1]
        assert b"bet" in trial.frame(b"]", marker=b"match")[1]
        assert b"bet" not in trial.frame(b"[", marker=b"match")[1]
        trial.finish()

    path = Path("wrapped")
    path.write_bytes(b"token" + b"z" * 90 + b"token" + b"w" * 340)
    with pager.run(path) as trial:
        trial.frame()
        trial.frame(b"j")
        row = search(trial, b"/", b"token")[1]
        assert INVERSE + b"token" in row and row.startswith(b"z"), row
        termios.tcsetwinsize(1, (7, 39))
        assert INVERSE + b"token" in trial.frame(height=7, marker=b"match")[1]
        assert INVERSE + b"token" in trial.frame(b"n", height=7, marker=b"match")[1]
        trial.finish()

    # Both the display grid (16380) and the scan window (16384) cut this hit.
    path.write_bytes(b"z" * 16378 + b"abcdefghij" + b"z" * 400)
    with pager.run(path) as trial:
        trial.frame()
        hit = search(trial, b"/", b"abcdefghij")
        assert INVERSE + b"ab" in hit[1] and INVERSE + b"cdefghij" in hit[2], hit
        trial.frame(b"G")
        assert search(trial, b"?", b"abcdefghij") == hit
        trial.finish()


def config():
    settings = Path("config")
    settings.write_text("toggle_numbers=/\nnext_match=+\nprevious_match=-\nmax_query_bytes=4\n")
    path = Path("utf8")
    path.write_text("q n\né\né\nline\nline\n")
    with pager.run("--config", settings, path) as trial:
        trial.frame()
        trial.frame(b"n", marker=b"n ")
        trial.frame(b"12345\r", marker=b"too long")
        hit = trial.frame(b"\x15" + "😀".encode() + b"\x7f" + b"q n\r", marker=b"match")
        assert INVERSE + b"q n" in hit[1], hit
        assert INVERSE + "é".encode() in search(trial, b"n", "é".encode())[1]
        trial.frame(b"/", marker=b"match")
        assert trial.frame(b"+", marker=b"match")[1].startswith(b"   3 ")
        assert trial.frame(b"-", marker=b"match")[1].startswith(b"   2 ")
        trial.finish()


def configured_mode():
    # An old configuration giving f to search, with regex for fresh prompts.
    # As a regex, a.c first matches abc at byte 4. Literally it is at byte 8.
    settings = Path("mode")
    settings.write_text("search_forward=f\nsearch_mode=regex\n")
    path = Path("dots")
    path.write_bytes(b"top\nabc\na.c\nmid\nend\nlast\n")
    with pager.run("--config", settings, path) as trial:
        trial.frame()
        trial.frame(b"f", marker=b"f regex ")
        trial.frame(b"a.c", marker=b"f regex a.c")
        trial.observe(lambda: INVERSE + b"abc" in trial.screen.body[1])
        trial.frame(b"\x12", marker=b"f a.c")
        assert b"regex" not in trial.screen.pending, trial.screen.pending
        trial.observe(lambda: INVERSE + b"a.c" in trial.screen.body[1])
        trial.frame(b"\r", marker=b"byte 8")
        # A fresh prompt opens in regex mode, but an empty Enter reuses the
        # accepted query in its accepted literal mode.
        trial.frame(b"g")
        trial.frame(b"f", marker=b"f regex ")
        assert INVERSE + b"a.c" in trial.frame(b"\r", marker=b"byte 8")[1]
        trial.frame(b"g")
        assert INVERSE + b"abc" in search(trial, b"f", b"a.c", b"byte 4")[1]
        trial.frame(b"G")
        trial.frame(b"?", marker=b"? regex ")
        trial.frame(b"\x1b")
        trial.finish()


def live():
    with pager.run("--paging=always", pipe=True) as trial:
        trial.frame()
        trial.child.stdin.write(b"first\nprefix ne")
        trial.frame(marker=b"0..15")
        search(trial, b"/", b"needle", b"waiting")
        trial.child.stdin.write(b"edle\n")
        assert INVERSE + b"needle" in trial.frame(marker=b"match")[1]
        trial.frame(b"]", marker=b"waiting")
        trial.frame(b"\x1b", marker=b"live")
        trial.child.stdin.write(b"needle\n")
        assert INVERSE not in trial.frame(marker=b"0..27")[1]
        trial.child.stdin.close()
        trial.frame(marker=b"EOF")
        trial.finish()


HISTORY = (1 << 20) - 2 * (1 << 14) - 9


def fill_history(trial, data, sent=0):
    assert len(data) == HISTORY
    remaining = memoryview(data)[sent:]
    while remaining:
        n = os.write(trial.child.stdin.fileno(), remaining[:16384])
        remaining = remaining[n:]
        trial.frame(marker=b"0..%d" % (HISTORY - len(remaining)))
    assert b"paused" in trial.screen.pending


def markdown_unambiguous():
    # Without an open block, no comment can start in marker bytes alone.
    # A much later suffix can still disprove the close and start a comment.
    with pager.run("--paging=always", "-lmd", pipe=True, mono=True) as trial:
        trial.frame()
        search(trial, b"/", b"\x14ok", b"waiting")
        fill_history(trial, b"~~~rust\n".ljust(HISTORY, b"~"))
        trial.observe(lambda: b"waiting" in trial.screen.pending)
        trial.frame(b" ", marker=b"waiting")
        trial.child.stdin.write(b"! /*ok*/\n")
        trial.frame(marker=b"comment match  [] prev/next  byte %d " % (HISTORY + 4))
        trial.finish()


def markdown_pressure():
    # The whole prefix could still be code. After releasing the view,
    # even the candidate alone would overrun retained input.
    head = b"~~~rust\n/*\n"
    with pager.run("--paging=always", "-lmd", pipe=True, mono=True) as trial:
        trial.frame()
        search(trial, b"/", b"\x14~", b"waiting")
        fill_history(trial, head.ljust(HISTORY, b"~"))
        trial.observe(lambda: b"waiting" in trial.screen.pending)
        trial.frame(b" ", marker=b"waiting")
        trial.child.stdin.write(b"~" * len(head))
        trial.frame(marker=b"query exceeds live history")
        search(trial, b"/", b"\x14\x12~", b"query exceeds live history")
        trial.finish()


def retention(query, markdown=False):
    # Force expiry and backpressure. The next match begins in the
    # protected suffix and finishes after the user releases the old view.
    scoped_regex = query == b"\x14\x12needle"
    prefix = b"~~~rust\n/*old\n" if markdown else b"/*old\n"
    with pager.run("--paging=always", "-lmd" if markdown else "-lrs", pipe=True) as trial:
        trial.frame()
        # A greedy hit from the opener would need every byte retained.
        greedy = scoped_regex and not markdown
        initial = b"\x14\x12" + rb"^[\s\S]*" if greedy else query
        search(trial, b"/", initial, b"waiting")
        fill_history(trial, prefix.ljust(HISTORY - 3, b"x") + b"nee")
        if greedy:
            trial.observe(lambda: b"query exceeds live history" in trial.screen.pending)
            search(trial, b"/", query, b"waiting")
        trial.frame(b" ", marker=b"waiting")
        trial.child.stdin.write(b"dle\n*/\nfn tail() {}\n")
        hit = trial.frame(marker=b"match")
        assert INVERSE + b"need" in hit[1] and INVERSE + b"le" in hit[2], hit
        trial.observe(lambda: b"38;2;" in trial.screen.body[1] and b"38;2;" in trial.screen.body[4])
        trial.child.stdin.close()
        trial.frame(marker=b"EOF")
        expired = trial.frame(b"g")
        assert b"38;2;" in expired[1], expired
        search(trial, b"/", b"old", b"no match in retained")
        search(trial, b"/", b"\x14old", b"no match in retained")
        search(trial, b"/", b"\x14needle", f"byte {HISTORY-3}".encode())
        trial.frame(b"g")
        search(trial, b"/", b"\x12(?<!a)x", b"history expired")
        if scoped_regex:
            # A restart inside a retained comment isn't its opener.
            search(trial, b"/", b"\x14\x12^x", b"no match in retained")
            search(trial, b"/", b"\x14\x12(?<!a)x", b"history expired")
        trial.finish()


def operands():
    settings = Path("settings")
    settings.write_text("max_sources=17\n")
    path = Path("part")
    path.write_text("line\n")
    final = Path("final")
    final.write_text("finis\n")
    with pager.run("--config", settings, *([path] * 16), final) as trial:
        trial.frame()
        assert INVERSE + b"finis" in search(trial,b"/", b"finis")[1]
        trial.finish()


def cold():
    path = Path("cold.rs")
    path.write_bytes(b"/*" + b"a" * 220000 + b"\nneedle\n*/\nfn tail() {}\nend\n")
    with pager.run(path) as trial:
        trial.frame()
        trial.frame(b"G")
        trial.observe(lambda: b"38;2;" in trial.screen.body[1] and b"needle" in trial.screen.body[1])
        trial.frame(b"g")
        search(trial, b"/", b"needle")
        trial.observe(lambda: INVERSE + b"needle" in trial.screen.body[1]
                      and b"38;2;" in trial.screen.body[1] and b"38;2;" in trial.screen.body[3])
        trial.finish()

    # A sparse file makes a complete miss expensive enough to distinguish
    # cancellation from completing the search before reading the next key.
    with path.open("wb") as f:
        f.write(b"/*")
        f.truncate(1 << 30)
    with pager.run(path) as trial:
        original = trial.frame()
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"absent", marker=b"/ absent  scanning")
        assert trial.frame(b"\x1b", marker=b"/ find") == original
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"\x12a+b", marker=b"/ regex a+b  scanning")
        assert trial.frame(b"\x1b", marker=b"/ find") == original
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"\x14\x12a+b", marker=b"/ comments regex a+b  scanning")
        assert trial.frame(b"\x1b", marker=b"/ find") == original
        search(trial, b"/", b"absent", b"searching")
        assert trial.frame(b"\x1b", marker=b"/ find") == original
        trial.finish()


def regex():
    path = Path("ids")
    expr = br"(?<=id=)[0-9]{4}(?=;)"
    path.write_bytes(b"home\nid=9021;\nother\nid=2030;\ntail\n")
    with pager.run(path) as trial:
        original = trial.frame()
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"\x12" + expr, marker=expr)
        assert b"/ regex " in trial.screen.pending, trial.screen.pending
        trial.observe(lambda: INVERSE + b"9021" in trial.screen.body[1])
        later = trial.frame(b"\x0e", marker=b"^N next")
        assert INVERSE + b"2030" in later[1]
        assert trial.frame(b"\x10", marker=b"^N next")[1] != later[1]
        first = trial.frame(b"\r", marker=b"byte 8")
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"\x12(?<=a+)b\r", marker=b"variable width")
        assert b"0..7" in trial.screen.pending, trial.screen.pending
        assert trial.frame(b"\x1b", marker=b"byte 8") == first
        assert trial.frame(b"]", marker=b"match") == later
        trial.frame(b"]", marker=b"end")
        assert trial.frame(b"]", marker=b"wrapped") == first
        trial.frame(b"[", marker=b"start")
        assert trial.frame(b"[", marker=b"wrapped") == later
        trial.frame(b"g")
        trial.frame(b"/", marker=b"/ ")
        assert trial.frame(b"[0-9]", marker=b"not found") == original
        assert INVERSE + b"9" in trial.frame(b"\x12", marker=b"^N next")[1]
        assert trial.frame(b"\x12", marker=b"not found") == original
        trial.frame(b"\x1b")
        trial.frame(b"G")
        assert search(trial, b"?", b"\x12" + expr) == later
        trial.frame(b"g")
        assert search(trial, b"/", b"") == first
        trial.frame(b"/", marker=b"/ ")
        trial.frame(b"\x12[\r", marker=b"syntax")
        trial.frame(b"\x15(?=id=)", marker=b"empty")
        assert trial.frame(b"\x1b") == first
        trial.finish()

    with pager.run("--paging=always", pipe=True) as trial:
        trial.frame()
        trial.child.stdin.write(b"a")
        trial.frame(marker=b"0..1")
        search(trial, b"/", b"\x12a(?!b)", b"waiting")
        trial.child.stdin.write(b"ba")
        waiting = trial.frame(marker=b"0..3")
        assert b"waiting" in trial.screen.pending and INVERSE not in waiting[1]
        trial.child.stdin.close()
        assert INVERSE + b"a" in trial.frame(marker=b"byte 2")[1]
        trial.finish()

    path.write_bytes(b"ababa\n" + b"z" * 200)
    with pager.run("--paging=always", path) as trial:
        trial.frame()
        search(trial, b"/", b"\x12(?=aba)", b"empty match")
        trial.frame(b"]", marker=b"byte 2")
        trial.frame(b"[", marker=b"byte 0")
        last = search(trial, b"/", b"\x12$", b"byte 206")
        assert pager.CSI.sub(b"", last[1]) == b"z" * 40 and INVERSE not in last[1], last
        trial.frame(b"]", marker=b"] wrap")
        trial.frame(b"]", marker=b"wrapped empty")
        trial.finish()

    path.write_bytes(b"id=9021;\n" + b"x" * 16371 + b"\nid=2030;\n" + b"x" * 40000)
    with pager.run(path) as trial:
        trial.frame()
        trial.frame(b"G")
        assert INVERSE + b"2030" in search(trial, b"?", b"\x12" + expr)[1]
        assert INVERSE + b"9021" in trial.frame(b"[", marker=b"match")[1]
        assert INVERSE + b"2030" in trial.frame(b"]", marker=b"match")[1]
        trial.finish()


    # A miss can read past the permitted starts. Repeats must retain
    # the preference for the highest start and still inspect the suffix.
    path.write_bytes(b"@\n" + b"a" * 66000 + b"\n@\n" + b"a" * 66000)
    with pager.run(path) as trial:
        trial.frame()
        trial.frame(b"G")
        search(trial, b"?", b"\x12a+b|@", b"byte 66003")
        trial.frame(b"[", marker=b"byte 0")
        trial.frame(b"]", marker=b"byte 66003")
        trial.frame(b"[", marker=b"byte 0")
        trial.finish()


def run_all():
    comments()
    comment_regex()
    comment_resume()
    json_keys()
    json_member()
    json_expand()
    json_expand_files()
    json_expand_pieces()
    json_member_revision()
    json_member_retention()
    json_key_rewrite()
    json_key_reversal()
    json_key_restore()
    json_keys_live()
    json_key_pressure()
    regex()
    incremental()
    exercise()
    markdown()
    markdown_comments()
    markdown_live_closer(b"\n", None)
    markdown_live_closer(b"!\n", b"~")
    markdown_closers()
    markdown_languages()
    markdown_replay()
    markdown_pressure()
    markdown_unambiguous()
    boundaries()
    config()
    configured_mode()
    live()
    cold()
    retention(b"needle")
    retention(b"\x14needle")
    retention(b"\x14\x12needle")
    retention(b"\x14\x12needle", markdown=True)
    operands()


if __name__ == "__main__":
    pager.suite(run_all)
