"""Probe a real one-shard store from separate processes, with hand-written answers."""

import hashlib
import shutil
from pathlib import Path
import subprocess
import sys
import tempfile

SIZES = (1, 2, 3, 5, 64)
BYTES = 1 << 20
OUTPUTS = 65536


def fingerprint(root):
    files = {}
    for path in root.rglob("*"):
        if path.is_file():
            with path.open("rb") as stream:
                files[path.relative_to(root)] = (
                    path.stat().st_mtime_ns, hashlib.file_digest(stream, "sha256").digest())
    return files


def check(binary, root):
    def call(*args, data=b"", error=None):
        p = subprocess.run([binary, root, *map(str, args)], input=data,
                           capture_output=True, timeout=30, check=False)
        expected = (0, b"") if error is None else (1, (error + "\n").encode())
        if (p.returncode, p.stderr) != expected or (error is not None and p.stdout):
            raise AssertionError((args, p.returncode, p.stdout[:96], p.stderr[:96]))
        return p.stdout

    rows = [
        b'{"state":"done","tags":["skip"]}',
        b'{"state":"open","tags":["a","a"]}',
        b'{"state":"open","tags":[]}',
        b'{"state":"open","tags":["b"]}',
        b'{"state":"done","tags":false}',
    ]
    data = b"\n".join(rows) + b"\n"
    call("load", data=data + b"{\n", error="invalid record")
    call("load", data=b'0\n' * 4097, error="too many records")
    call("load", data=b' ' * (1 << 20) + b'0', error="invalid input size")
    assert not root.exists()
    pin = call("load", data=data).decode().strip()
    assert pin
    before = fingerprint(root)
    select = 'select(.state == "open") | .tags[]'
    # Keys are one-based. Spans are half-open byte offsets within each stored value.
    expected = b'2\t24..27\t"a"\n2\t28..31\t"a"\n4\t24..27\t"b"\n'
    exact = sum(len(r) + 1 for r in rows)
    for size in SIZES:
        assert call("query", pin, size, select) == expected
        assert call("query", pin, size, 'select(.state == "closed")') == b""
        assert call("query", pin, size, '.missing') == b"".join(
            b"%d\t-\tnull\n" % i for i in range(1, 6))
        # Error on the last record after four potential outputs.
        call("query", pin, size, ".tags[]", error="query type error")
        # Work carries across pages: exact passes and one unit less fails.
        assert call("query", pin, size, ".state", exact) == call("query", pin, 5, ".state")
        call("query", pin, size, ".state", exact - 1, error="query budget exhausted")
    call("query", "wrong", 1, select, error="root mismatch")
    call("query", pin, 0, select, error="invalid page size")
    call("query", pin, 65, select, error="invalid page size")
    call("query", pin, 1, ".[", error="invalid query")
    assert call("query", pin, 1, select) == expected
    assert fingerprint(root) == before

    before_pin = pin
    root = root.with_name("numbers")
    pin = call("load", data=b'{"n":9007199254740992}\n{"n":9007199254740993}').decode().strip()
    call("query", before_pin, 1, ".n", error="root mismatch")
    assert call("query", pin, 1, 'select(.n == 9007199254740993) | .n') == (
        b'2\t5..21\t9007199254740993\n')

    # Cross page boundaries at sizes 1, 2, 3 and 5, with 64 as the
    # single-page control. A decoded duplicate projects its last value.
    root = root.with_name("presence")
    present = [
        b'{"k":1,"v":"a"}',
        b'{"v":"b"}',
        b'{"k":null,"v":"c"}',
        b'{"k":false,"v":"d"}',
        b'{"\\u006b":"e1","k":"e2"}',
        b'{"kk":1,"K":2}',
        b'{"q\\"":7}',
    ]
    pin = call("load", data=b"\n".join(present) + b"\n").decode().strip()
    has = 'select(has("k"))'
    whole = b"".join(b"%d\t0..%d\t%s\n" % (n, len(present[n - 1]), present[n - 1])
                     for n in (1, 3, 4, 5))
    picked = b'1\t5..6\t1\n3\t5..9\tnull\n4\t5..10\tfalse\n5\t19..23\t"e2"\n'
    # Control: treating missing as null selects absent records 2, 6 and 7
    # alongside the explicit null in record 3.
    assert call("query", pin, 64, 'select(.k == null) | .v') == (
        b'2\t5..8\t"b"\n3\t14..17\t"c"\n6\t-\tnull\n7\t-\tnull\n')
    # One unit per select plus the whole bytes of each opened object.
    work = sum(len(r) + 1 for r in present)
    for size in SIZES:
        assert call("query", pin, size, has) == whole
        assert call("query", pin, size, has + " | .k") == picked
        assert call("query", pin, size, 'select(has("q\\""))') == b'7\t0..9\t{"q\\"":7}\n'
        assert call("query", pin, size, 'select(has("\\u006b")) | .v') == (
            b'1\t11..14\t"a"\n3\t14..17\t"c"\n4\t15..18\t"d"\n5\t-\tnull\n')
        assert call("query", pin, size, 'select(has("K")) | .K') == b'6\t12..13\t2\n'
        assert call("query", pin, size, 'select(has("x"))') == b""
        assert call("query", pin, size, has, work) == whole
        call("query", pin, size, has, work - 1, error="query budget exhausted")
    for query in ('has("k")', 'select(has(1))', 'select(has(k))', 'select(has("\\x"))',
                  'select(has("k")'):
        call("query", pin, 1, query, error="invalid query")
    if shutil.which("jq"):
        source = b"\n".join(present) + b"\n"
        def jq(program):
            return subprocess.run(["jq", "-c", program], input=source, capture_output=True,
                                  timeout=30, check=True).stdout.splitlines()
        assert [n for n, v in enumerate(jq('has("k")'), 1) if v == b"true"] == [1, 3, 4, 5]
        assert jq(has + " | .k") == [line.split(b"\t", 2)[2] for line in picked.splitlines()]
        print("jq control matched presence rows and projected values")
    else:
        print("jq control skipped: jq not installed")

    # A late record of the wrong kind refuses the whole query with no partial
    # rows on every page size. Null is not an object but jq reports false.
    root = root.with_name("late")
    pin = call("load", data=b"\n".join(present[:5] + [b'null', b'[1]']) + b"\n").decode().strip()
    for size in SIZES:
        call("query", pin, size, has, error="query type error")
    root = root.with_name("scalar")
    pin = call("load", data=b'{"k":0}\n"k"\n').decode().strip()
    for size in SIZES:
        call("query", pin, size, has, error="query type error")
    root = root.with_name("null")
    pin = call("load", data=b'{"k":0}\nnull\n').decode().strip()
    for size in SIZES:
        assert call("query", pin, size, has) == b'1\t0..7\t{"k":0}\n'

    # Spans index the LF-split stored line, which keeps leading spaces and
    # CR. A container token keeps inner tabs, so split at most twice.
    root = root.with_name("spans")
    lines = [
        b'  {"a":[1,\t2],"s":"\\u00e9","t":"x\\ty","r":[7,7,7]} \r',
        b'{"a":[\r3],"s":"e","t":"","r":[7]}',
        b'\t{"a":[],"s":"\\"","t":"\\n","r":[7,7]}\r',
    ]
    pin = call("load", data=b"\n".join(lines) + b"\n").decode().strip()
    seen = None
    for size in SIZES:
        outputs = []
        for query in (".", ".a", ".a[]", ".s", ".t", ".r[]"):
            out = call("query", pin, size, query)
            assert out.endswith(b"\n"), query
            for line in out[:-1].split(b"\n"):
                n, span, raw = line.split(b"\t", 2)
                s, e = map(int, span.split(b".."))
                assert lines[int(n) - 1][s:e] == raw, (query, line)
            outputs.append(out)
        assert outputs[0].partition(b"\n")[0] == b'1\t2..50\t' + lines[0][2:50]
        assert outputs[1] == b'1\t7..13\t[1,\t2]\n2\t5..9\t[\r3]\n3\t6..8\t[]\n'
        assert outputs[5].count(b"\t7\n") == 6 and len(set(outputs[5][:-1].split(b"\n"))) == 6
        assert seen in (None, outputs)
        seen = outputs

    # The shared output count is reached before the 1 MiB result cap. Eight
    # records are the fewest powers of two whose 65,536 lines fit under it.
    root = root.with_name("outputs")
    zeros = [b"[" + b",".join([b"0"] * (OUTPUTS // 8)) + b"]"] * 8
    pin = call("load", data=b"\n".join(zeros)).decode().strip()
    more = zeros[:-1] + [zeros[-1][:-1] + b",0]"]
    over = root.with_name("over")
    for size in SIZES:
        out = call("query", pin, size, ".[]")
        assert out.count(b"\n") == OUTPUTS and len(out) < BYTES, len(out)
        assert out.endswith(b"8\t16383..16384\t0\n")
    root = over
    pin = call("load", data=b"\n".join(more)).decode().strip()
    for size in SIZES:
        call("query", pin, size, ".[]", error="query budget exhausted")

    root = root.with_name("large")
    pin = call("load", data=b'"' + b'x' * ((1 << 20) - 2) + b'"').decode().strip()
    call("query", pin, 1, ".", error="output too large")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("checks require assertions")
    with tempfile.TemporaryDirectory() as tmp:
        check(Path(sys.argv[1]).resolve(strict=True), Path(tmp) / "store")
    print("Pinned range query passed across five page sizes")
