"""Measure filtering or filtered search to first selected page in a fresh macOS PTY per sample.

python3 -IB research/membership.py BEFORE AFTER > /tmp/membership.jsonl
python3 -IB research/membership.py --search BEFORE AFTER > /tmp/search.jsonl
"""
import ctypes
import json
import os
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from interactive import pager, processes, usage

HEIGHT = 7
QUERY = b'.messages[] | select(.role == "assistant") | .content'
MISS = b'{"role":"user","content":1}'
HIT = b'{"role":"assistant","content":0}'


def messages(item, n, first=None):
    items = [item] * n
    if first is not None:
        items[0] = first
    return b'{"messages":[' + b','.join(items) + b']}\n'


def cases():
    target = messages(HIT, 1)
    yield "short", QUERY, messages(MISS, 1), target
    yield "array", QUERY, messages(MISS, 128), target
    yield "nested", QUERY, messages(
        b'{"role":"assistant","content":false,"other":{"n":[1,2]}}', 64), target
    yield "escaped", QUERY, messages(
        rb'{"role":"assistant","ro\u006ce":"user","content":0}', 64), target
    odd = rb'{"ro\u006ce":"user","content":1}'
    yield "first_escape", QUERY, messages(MISS, 128, first=odd), target
    yield "large", QUERY, messages(
        b'{"role":"user","content":"' + b'a' * 8192 + b'"}', 1), target
    # A wide probe meets an escape just before the cut.
    yield "late_escape", QUERY, messages(
        b'{"role":"user","content":"' + b'a' * 4000 + rb'\n"}', 1), target
    yield "field", b".keep", b'{"keep":false}\n', b'{"keep":true}\n'


def search_cases():
    target = b'{"v":"Z"}\n'
    yield "early", b".v", b"", target
    yield "dense", b".v", b'{"v":"x"}\n', target
    yield "sparse", b".v", b'{"v":"x"}\n' + b'{"v":false,"x":"Z"}\n' * 31, target
    yield "long", b".v", b'{"v":"' + b"x" * 8192 + b'"}\n', target


def measure(binary, path, query, offset, lib, unit):
    pager.binary = str(binary)
    with pager.run("--no-config", "--paging=always", "--table=jsonl",
                   path, height=HEIGHT) as trial:
        trial.frame(height=HEIGHT, marker=b"JSONL byte 0 ")
        trial.frame(b"f" + query, height=HEIGHT, marker=query)
        key = b"\r"
        marker = b"filtered byte %d " % offset
        if search:
            origin = trial.frame(key, height=HEIGHT, marker=b"filtered byte 0 ")
            trial.frame(b"/\x12", height=HEIGHT, marker=b"/ regex ")
            key = b"Z"
            marker = b"filtered byte %d  / regex Z  ^N next" % (offset + 6)
        pair = processes(lib, trial)
        before = usage(lib, pair)[0]
        sent = len(trial.trace)
        start = time.monotonic_ns()
        rows = trial.frame(key, height=HEIGHT, marker=marker)
        first = time.monotonic_ns() - start
        trial.observe(lambda: trial.screen.cursor == HEIGHT - 1 and
                      marker in pager.CSI.sub(b"", trial.screen.pending) and
                      b"scanning" not in trial.screen.pending)
        elapsed = time.monotonic_ns() - start
        ticks, rss, footprint = usage(lib, pair)
        sent = len(trial.trace) - sent
        if search:
            assert b'"Z"' in pager.CSI.sub(b"", rows[3])
            assert trial.frame(b"\x1b", height=HEIGHT, marker=b"filtered byte 0 ") == origin
        trial.finish()
        return dict(terminal_bytes=sent, first_ms=first / 1e6,
                    wall_ms=elapsed / 1e6, cpu_ms=(ticks-before)*unit,
                    rss=rss, footprint=footprint)


def exercise():
    lib = ctypes.CDLL(None, use_errno=True)
    base = (ctypes.c_uint32 * 2)()
    assert lib.mach_timebase_info(base) == 0
    unit = base[0] / base[1] / 1e6
    path = Path("filter.jsonl")
    for case, query, row, target in (search_cases() if search else cases()):
        prefix = row * ((2 << 20) // len(row)) if row else b""
        path.write_bytes(prefix + target * 8)
        for i in range(int(os.environ.get("QAT_ROUNDS", "6"))):
            split = i % len(binaries)
            for binary in binaries[split:] + binaries[:split]:
                result = measure(binary, path, query, len(prefix), lib, unit)
                print(json.dumps(dict(case=case, run=i, binary=binary.name,
                                      offset=len(prefix), **result)), file=report, flush=True)


if __name__ == "__main__":
    if not __debug__ or sys.platform != "darwin" or len(sys.argv) < 3:
        raise SystemExit(__doc__)
    search = sys.argv[1] == "--search"
    if search:
        sys.argv.pop(1)
    binaries = [Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
    sys.argv[2:] = ["--require-device"]
    with os.fdopen(os.dup(1), "w") as report:
        pager.suite(exercise)
