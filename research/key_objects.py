"""F1. Key fixtures of 1,048,577 bytes with nested objects in place of padding.

python3 -IB research/key_objects.py checks both placements and prints their labels.
fixture(late, invalid=False) returns the document and the two key spans in order.
recover and recovery give the expected lexer recovery between two source offsets.
Standard library only. No executable, terminal or timing.
"""
import hashlib
import json
from pathlib import Path
import sys

LENGTH = 1048577
ESCAPED = b"\\" + b"u0069d"
DOC = b'{"id":"id","' + ESCAPED + b'":2}'
assert len(DOC) == 23 and DOC[2:4] == b"id" and DOC[12:19] == ESCAPED
assert json.loads(DOC, object_pairs_hook=list) == [("id", "id"), ("id", 2)]

# Complete valid documents, early then late. Any generator change shows here.
PINNED = {False: "65040534b8ff507f757c1064a2f9f0eeadee0e39ca496486ed4aa5c5d9673574",
          True: "fbed8fe77bfa66a0e98221b5b9e644d8f05cd38b459b54567e29f85e558b4bfb"}


def record(n):
    """One populated object on its own line. No key decodes to i or id.

    Near keys: ie, idx, Id and an escaped ix. Both id spellings recur as values.
    """
    tail = b"%x" % (n * 2654435761 % 2**32)
    return (b'{"n":%d,"ie":"id","idx":[%d,{"Id":null,"' % (n, n % 7) + b"\\" + b'u0069x":{"deep":{"k":"'
            + tail + b'","v":"' + ESCAPED + b'"}}}],"t":' + (b"true" if n % 3 else b"false") + b"}")


def filler(room):
    """Records joined by comma and LF in exactly room bytes. The last absorbs the remainder."""
    assert room >= 10, room
    rows, used, n = [], 0, 0
    while used + len(record(n)) + 2 <= room - 10:
        rows.append(record(n))
        used += len(rows[-1]) + 2
        n += 1
    rows.append(b'{"end":"' + b"z" * (room - used - 10) + b'"}')
    out = b",\n".join(rows)
    assert len(out) == room, (len(out), room)
    return out


def fixture(late, invalid=False):
    """Return (document, spans). Spans are the interiors of both id keys, in order.

    One array, one element per line, the intact target on line two or on the
    line before the closing bracket. The final byte is a space. With invalid
    it is ! at equal size and no span may be reported.
    """
    head, close = b"[\n", b"\n] "
    rows = filler(LENGTH - len(head) - len(close) - len(DOC) - 2)
    doc = head + (rows + b",\n" + DOC if late else DOC + b",\n" + rows) + close
    at = len(head) + (len(rows) + 2 if late else 0)
    assert len(doc) == LENGTH and doc[at:at + len(DOC)] == DOC
    if invalid:
        return doc[:-1] + b"!", []
    return doc, [(at + 2, at + 4), (at + 12, at + 19)]


# Lexer recovery in src/pager/syntax.rs: one window, and the line and byte
# allowance of one call.
WINDOW, LINES, ROOM = 16384, 256, 65536


def recover(doc, start, target, lines=LINES, room=ROOM):
    """Model one History::recover call. Return (stop, lines advanced, yielded).

    start is the saved restart the lexer resumes from, at a line start, and
    target the offset asked for. Each step lexes one physical line through
    its LF. The call yields before a step once the line allowance is spent
    or less than one window of the byte allowance remains. A target inside
    a line is passed: that whole line is lexed and nothing is left over.
    Only LF offsets and the length matter, so shapes with equal line starts
    agree. Pass a smaller allowance for a caller that shares one budget.
    """
    if not 0 <= start <= target <= len(doc) or (start and doc[start - 1:start] != b"\n"):
        raise ValueError(f"no line-start restart at {start} before {target}")
    at, used = start, 0
    while at < target:
        if used == lines or room < WINDOW:
            return at, used, True
        lf = doc.find(b"\n", at, at + WINDOW)
        if lf < 0 and len(doc) - at > WINDOW:
            raise ValueError(f"the line at {at} exceeds one window")
        stop = lf + 1 if lf >= 0 else len(doc)
        used += 1
        room -= stop - at
        at = stop
    return at, used, False


def recovery(doc, start, target):
    """Every call from start until target is reached: [(from, to, lines)], fresh allowance each."""
    out = []
    while True:
        stop, used, more = recover(doc, start, target)
        if used:
            out.append((start, stop, used))
        if not more:
            return out
        start = stop


def check_recovery():
    """Compare the stepwise model with a closed form over a table of line starts."""
    doc, spans = fixture(True)
    pieces = doc.split(b"\n")
    starts = [0]
    for piece in pieces[:-1]:
        starts.append(starts[-1] + len(piece) + 1)
    assert len(starts) == len(pieces) == doc.count(b"\n") + 1 and starts[-1] + len(pieces[-1]) == LENGTH
    ends = starts[1:] + [LENGTH]
    index = {offset: n for n, offset in enumerate(starts)}
    target = spans[0][0] - 2
    assert starts[-2] == target == 1048551 and len(starts) == 10166
    # The line allowance always binds here: 256 lines never reach 49,153 bytes.
    assert max(starts[n + LINES] - starts[n] for n in range(len(starts) - LINES)) <= ROOM - WINDOW

    def closed(first, goal):
        """Lines from line first up to goal, or through the line holding goal."""
        if goal in index:
            last = index[goal]
        elif goal == LENGTH:
            last = len(starts)
        else:
            last = max(n for n, offset in enumerate(starts) if offset <= goal) + 1
        return [(starts[a], ends[min(a + LINES, last) - 1], min(a + LINES, last) - a) for a in range(first, last, LINES)]

    cases = 0
    for first in (0, 1, 2, 255, 256, 257, 5000, len(starts) - 300, len(starts) - 258, len(starts) - 257, len(starts) - 3, len(starts) - 2):
        for goal in (target, spans[0][0], spans[1][1], target + 24, LENGTH - 1, LENGTH, starts[first], starts[first] + 1, starts[min(first + 256, len(starts) - 1)], starts[min(first + 257, len(starts) - 1)]):
            if goal < starts[first]:
                continue
            assert recovery(doc, starts[first], goal) == closed(first, goal), (first, goal)
            cases += 1
    cold = recovery(doc, 0, target)
    assert (len(cold), sum(n for _, _, n in cold), cold[-1][1], cold[-1][2]) == (40, 10164, target, 180)
    assert all(a[1] == b[0] for a, b in zip(cold, cold[1:])) and cold[0] == (0, starts[256], 256)
    assert recovery(doc, target, target) == [] and recovery(doc, 0, 0) == []
    # A hit inside the target line passes the target: the 24-byte line is lexed whole.
    assert recovery(doc, target, spans[0][0]) == [(target, target + 24, 1)]
    # One shared allowance: 100 lines left, then the byte limit with 16,383 bytes left.
    assert recover(doc, 0, target, lines=100) == (starts[100], 100, True)
    assert recover(doc, 0, target, room=WINDOW - 1) == (0, 0, True)
    assert recover(doc, 0, target, room=WINDOW) == (starts[1], 1, True)
    for bad in ((1, target), (target, 0), (0, LENGTH + 1)):
        try:
            recover(doc, *bad)
            raise AssertionError(bad)
        except ValueError:
            pass
    # Any document with the same LF offsets has the same expectation.
    blank = bytes(doc.translate(bytes(10 if b == 10 else 32 for b in range(256))))
    assert recovery(blank, 0, target) == cold and recovery(blank, starts[5000], spans[1][1]) == recovery(doc, starts[5000], spans[1][1])
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import key_replay
    empty, same = key_replay.document(LENGTH, True, "empty")
    assert same == spans and [n for n in range(LENGTH) if empty[n] == 10] == [e - 1 for e in ends[:-1]]
    assert recovery(empty, 0, target) == cold
    print(f"recovery late: {cases} ranges agree with the line table, cold start {len(cold)} calls, "
          f"{sum(n for _, _, n in cold)} lines, {target} bytes, last call {cold[-1]}, empty twin equal line starts")


class Pairs(list):
    pass


def survey(value, depth=1):
    """Decoded keys in document order, the target objects and the deepest level."""
    keys, targets, deepest = [], 0, 0
    if isinstance(value, list):
        deepest = depth
        targets = int(isinstance(value, Pairs) and value == [("id", "id"), ("id", 2)])
        for item in value:
            if isinstance(value, Pairs):
                keys.append(item[0])
                item = item[1]
            more, count, level = survey(item, depth + 1)
            keys += more
            targets += count
            deepest = max(deepest, level)
    return keys, targets, deepest


def check(late):
    doc, spans = fixture(late)
    assert fixture(late) == (doc, spans) and len(doc) == LENGTH
    assert doc.isascii() and b"\r" not in doc and doc.endswith(b"\n] ")
    # Spans from raw bytes, independent of the arithmetic above. A string
    # value is never followed by a colon, so these patterns find keys only.
    plain, escaped = b'"id":', b'"' + ESCAPED + b'":'
    assert doc.count(plain) == doc.count(escaped) == doc.count(DOC) == 1
    assert spans == [(doc.index(plain) + 1, doc.index(plain) + 3), (doc.index(escaped) + 1, doc.index(escaped) + 8)]
    assert [doc[a:b] for a, b in spans] == [b"id", ESCAPED]
    lines = doc.split(b"\n")
    assert lines[-2 if late else 1].rstrip(b",") == DOC and max(map(len, lines)) < 128
    # Duplicate keys survive this decode. Exactly one object holds both.
    root = json.loads(doc, object_pairs_hook=Pairs)
    assert not isinstance(root, Pairs) and root[-1 if late else 0] == [("id", "id"), ("id", 2)]
    keys, targets, deepest = survey(root)
    assert targets == 1 and keys.count("id") == 2 and "i" not in keys
    near = sum(key in ("ie", "idx", "Id", "ix") for key in keys)
    # Every record has nine keys, four of them near. The target has two and the last row one.
    records = len(root) - 2
    assert (near, len(keys), deepest) == (4 * records, 9 * records + 3, 6), (near, len(keys), deepest)
    values = doc.count(b':"id"') + doc.count(b':"' + ESCAPED + b'"')
    assert values == 2 * records + 1, values
    # The broken twin differs in its final byte only. The rest is valid JSON.
    broken, none = fixture(late, invalid=True)
    assert none == [] and len(broken) == LENGTH and broken[:-1] == doc[:-1] and broken[-1:] == b"!"
    json.loads(doc[:-1])
    try:
        json.loads(broken)
        raise AssertionError("a final ! must be invalid")
    except ValueError:
        pass
    digest = hashlib.sha256(doc).hexdigest()
    assert digest == PINNED[late], digest
    print(f"{'late' if late else 'early'}: {len(lines)} lines, {len(root)} objects, {len(keys)} keys, {near} near keys, "
          f"{values} id values, depth {deepest}, spans {spans}, sha256 {digest}")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable assertions")
    check(False)
    check(True)
    check_recovery()
