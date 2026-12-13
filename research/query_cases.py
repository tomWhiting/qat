"""R28 and R40. Executable reference cases for search and filter design.

Run with python3 -IB research/query_cases.py. Uses only synthetic inputs.
Requires rg with PCRE2, jq and jaq. No qat engine is exercised here.
"""
import json
import re
import subprocess
import sys


def run(argv, data=b"", status=0):
    process = subprocess.run(argv, input=data, capture_output=True, timeout=5)
    if process.returncode != status:
        raise AssertionError((argv, process.returncode, process.stderr))
    return process.stdout.splitlines()


def matches():
    # One hand-labelled, ordered answer per start in a closed byte domain.
    # Compare rg only on cases where its non-overlap policy is equivalent.
    cases = [
        (rb"(?<=id=)[0-9]{4}(?=;)", b"id=9021;id=9022!", [(3, 7)], True),
        (rb"(?<!x)id(?!:)", b"xid id: id", [(8, 10)], True),
        (rb"a(?!b)", b"ab", [], True),
        (rb"a(?!b)", b"a", [(0, 1)], True),
        (rb"a|ab", b"ab", [(0, 1)], True),
        (rb"ab|a", b"ab", [(0, 2)], True),
        (rb"a+", b"aaa", [(0, 3), (1, 3), (2, 3)], False),
        (rb"a+?", b"aaa", [(0, 1), (1, 2), (2, 3)], True),
        (rb"aba", b"ababa", [(0, 3), (2, 5)], False),
        (rb"(?=a)", b"aa", [(0, 0), (1, 1)], False),
        (rb"a*", b"b", [(0, 0), (1, 1)], False),
        (rb"(?<=\xff).", b"\xff\x80", [(1, 2)], True),
    ]
    for pattern, data, expected, compare in cases:
        regex = re.compile(pattern)
        spans = [m.span() for i in range(len(data) + 1) if (m := regex.match(data, i))]
        assert spans == expected, (pattern, spans)
        if compare:
            lines = run(["rg", "--no-config", "--no-filename", "--no-unicode",
                         "--text", "-Pob", "--", pattern.decode("ascii")],
                        data, 0 if expected else 1)
            assert lines == [str(i).encode() + b":" + data[i:j] for i, j in expected], lines
    print("regex", len(cases), "anchored cases,", sum(c[-1] for c in cases), "rg comparisons")


def filters():
    # Keep serialised spellings and output order. A failure after an output
    # must preserve the prefix and the non-zero exit independently.
    cases = [
        ('.v', b'{"v":1,"v":2.0}', [b'2.0'], 0),
        ('[has("v"),.v]', b'{}\n{"v":null}\n{"v":""}',
         [b'[false,null]', b'[true,null]', b'[true,""]'], 0),
        ('.[] | .v?', b'[0,{},{"v":7}]', [b'null', b'7'], 0),
        ('.[] | select(.)', b'[false,null,0,""]', [b'0', b'""'], 0),
        ('.[] | .id', b'[{"id":1},0,{"id":3}]', [b'1'], 5),
        ('.messages[] | select(.role == "assistant") | .content',
         br'{"messages":[{"role":"user"},{"role":"assistant","content":"id=\u0039021;"}]}',
         [b'"id=9021;"'], 0),
        ('.[] | select(.ok) | .id', b'[{"id":1}]', [], 0),
        ('.b, .a, .b', b'{"a":1,"b":2}', [b'2', b'1', b'2'], 0),
    ]
    for tool in ("jq", "jaq"):
        for query, data, expected, status in cases:
            actual = run([tool, "-c", query], data, status)
            assert actual == expected, (tool, query, actual)
        # Report this compatibility witness separately from agreement cases.
        numbers = run([tool, "-c", "[.v,.v+0]"], b'{"v":9007199254740993}')
        print(tool, len(cases), "filter cases, numeric witness", numbers)


def compiler_cases():
    # R40. A late error must preserve the preceding outputs. The last arm
    # of a comma can still observe the original value after an update.
    pick = '.messages[] | select(.role == "assistant") | .content'
    cases = [
        ('select((true,true)) | .id', b'{"id":2}', [b'2', b'2'], 0),
        (pick, b'{"messages":[{"role":"assistant"},{"role":"assistant","content":7},'
               b'{"role":"assistant","content":"ok"},42,'
               b'{"role":"assistant","content":"too late"}]}',
         [b'null', b'7', b'"ok"'], 5),
        (pick, br'{"messages":[{"role":"assistant","content":"wrong","\u0072ole":"user"},'
               br'{"role":"user","\u0072ole":"assistant","content":"yes"}]}',
         [b'"yes"'], 0),
        ('.[] | .v?', b'[{},{"v":null},3,{"v":false}]', [b'null', b'null', b'false'], 0),
        ('.[] | select(has("v")) | .v', b'[{},{"v":null},{"v":false}]', [b'null', b'false'], 0),
        ('(.v, .v) | .[]', b'{"v":[1,2]}', [b'1', b'2', b'1', b'2'], 0),
        ('(.v | .[0] = 7), .v', b'{"v":[1,2]}', [b'[7,2]', b'[1,2]'], 0),
        ('select((true, .bad.x)) | .v', b'{"v":1,"bad":2}', [b'1'], 5),
    ]
    for tool in ("jq", "jaq"):
        for query, data, expected, status in cases:
            actual = run([tool, "-c", query], data, status)
            assert actual == expected, (tool, query, actual)
        print(tool, len(cases), "compiler cases")


def composition():
    # Source positions relative to one string token. jq may serialise
    # an escape differently, so match decoded text, then check its origin.
    token = br'"id=\u0039021;"'
    for tool in ("jq", "jaq"):
        encoded, = run([tool, "-c", ".content"], b'{"content":' + token + b'}')
        decoded = json.loads(encoded).encode("utf-8")
        hit = re.search(rb"(?<=id=)[0-9]{4}(?=;)", decoded)
        assert hit and hit.span() == (3, 7)
        assert json.loads(b'"' + token[4:13] + b'"').encode() == hit.group()
    print("composition", "decoded [3,7) maps to source [4,13)")


if __name__ == "__main__":
    if not __debug__ or len(sys.argv) != 1:
        raise SystemExit(__doc__)
    print(sys.version.split()[0])
    for executable in ("rg", "jq", "jaq"):
        print(run([executable, "--version"])[0].decode())
    print(run(["rg", "--pcre2-version"])[0].decode())
    matches()
    filters()
    compiler_cases()
    composition()
