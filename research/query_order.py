"""R42. Run with python3 -IB research/query_order.py target/debug/examples/filter.

Only compact inputs and scalar filter outputs are split into lines. Requires
jq and jaq. The external-only object cases probe a proposed iteration policy.
"""
from itertools import product
import json
import subprocess
import sys


def run(tool, query, data, status, *, work=None):
    native = tool == binary
    args = [tool, query, data] if native else [tool, "-c", query]
    if work is not None:
        assert native
        args.append(str(work))
    proc = subprocess.run(args, input=None if native else data, capture_output=True, timeout=5)
    if proc.returncode != status or bool(proc.stderr) != bool(status):
        raise AssertionError((tool, query, data, proc.returncode, proc.stderr))
    return proc.stdout.splitlines()


def observations():
    duplicate = br'{"b":1,"a":2,"\u0062":3}'
    for tool in ("jq", "jaq"):
        for query, data, expected in [
            (".[]", duplicate, [b"3", b"2"]),
            (".[]", b'{"a":2,"b":3}', [b"2", b"3"]),
            ("keys", duplicate, [b'["a","b"]']),
            ("keys_unsorted", duplicate, [b'["b","a"]']),
            ("sort_by(.k) | .[].v", b'[{"k":1,"v":20},{"k":1,"v":10}]', [b"20", b"10"]),
        ]:
            assert run(tool, query, data, 0) == expected, (tool, query)
    for tool in ("jq", "jaq", binary):
        numbers = run(tool, ".[]", b"[1,1.0,1e0,-0]", 0)
        print(tool, "numeric spellings", numbers)
        if tool == binary:
            assert numbers == [b"1", b"1.0", b"1e0", b"-0"]


def selection():
    # Hand-labelled per-item outcomes. An error cuts off all later items.
    # Distinguish a missing key from an absent result and keep raw spelling.
    cases = [
        (b'{"role":"user"}', []),
        (b'{"role":"assistant"}', [b"null"]),
        (b'{"role":"assistant","content":7}', [b"7"]),
        (br'{"role":"user","\u0072ole":"assistant","content":"\u0061"}', [br'"\u0061"']),
        (br'{"role":"assistant","content":"bad","\u0072ole":"user"}', []),
        (br'{"role":"ass\u0069stant","content":1,"con\u0074ent":"a"}', [b'"a"']),
        (b"42", None),
    ]
    pick = '.messages[] | select(.role == "assistant") | .content'
    total = 0
    for pair in product(cases, repeat=2):
        data = b'{"messages":[' + b",".join(raw for raw, _ in pair) + b"]}"
        expected, status = [], 0
        for _, outputs in pair:
            if outputs is None:
                status = 5
                break
            expected.extend(outputs)
        for tool in ("jq", "jaq", binary):
            got = run(tool, pick, data, status)
            if tool == binary:
                assert got == expected, (data, got)
            # Re-encode scalar values to compare decoded strings while
            # keeping JSON Booleans distinct from numbers.
            assert decoded(got) == decoded(expected), (tool, data, got)
        total += 1
    print(total, "ordered pairs, three engines, including late errors")
    assert not run(binary, ".[]", b'{"b":1}', 5)
    assert not run(binary, ".a |", b"{", 3)
    assert not run(binary, ".a", b'{"a":1}!', 4)
    assert not run(binary, ".[]", b"[]", 0, work=3)
    assert not run(binary, ".[]", b"[ ]", 6, work=3)
    assert run(binary, ".[].x", b'[{"x":1},2]', 6, work=20) == [b"1"]
    assert run(binary, ".[].x", b'[{"x":1},2]', 5, work=21) == [b"1"]


def decoded(lines):
    return [json.dumps(json.loads(line)) for line in lines]


if __name__ == "__main__":
    if not __debug__ or len(sys.argv) != 2:
        raise SystemExit(__doc__)
    binary = sys.argv[1]
    for executable in ("jq", "jaq"):
        print(subprocess.check_output([executable, "--version"]).decode().strip())
    observations()
    selection()
