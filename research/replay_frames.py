"""R58–59. Time verified JSON key and CSV column selections on macOS.

python3 -IB research/replay_frames.py BEFORE [AFTER] > /tmp/replay.jsonl
Run serially with release executables. The harness needs a controlling PTY.
"""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from interactive import pager, processes, usage
from key_replay import DOC, document


def json_case(size, late, shape="padding"):
    doc, _ = document(size, late, shape)
    path = Path("keys.json")
    path.write_bytes(doc)
    # The object crosses a pager piece or wrap row on two late placements.
    # Both complete key spellings have their own unambiguous local context.
    first = b'{"\x1b[7mid\x1b[27m":'
    second = b'"\x1b[7m' + DOC[12:19] + b'\x1b[27m":2}'
    prompt = b"/ key id  ^N next  ^P prev"
    return (path, [(b"", b"q quit"), (b"/\x0b", b"/ key   ^K source")],
            [(b"i", b"/ key i  not found", None), (b"d", prompt, first),
             (b"\x0e", prompt, second), (b"\x10", prompt, first)])


def reject_suffix(late):
    path = Path("keys.json")
    broken, spans = document(1048577, late, "nested", invalid=True)
    assert not spans
    path.write_bytes(broken)
    with pager.run("--no-config", "--paging=always", path, mono=True) as trial:
        original = trial.frame()
        trial.frame(b"/\x0b", marker=b"/ key   ^K source")
        start = len(trial.trace)
        for key, draft in ((b"i", b"i"), (b"d", b"id")):
            settle(trial, key, b"/ key " + draft + b"  invalid JSON", None)
            assert trial.screen.body == original
        trial.finish(b"\rq")
        # A premature highlight or miss can disappear before the settled frame.
        trace = trial.trace[start:]
        assert b"\x1b[7m" not in trace
        plain = pager.CSI.sub(b"", trace)
        for stale in (b"not found", b"key match", b"^N next", b"^N wrap", b"^P wrap"):
            assert stale not in plain, stale


def csv_case(count, placement):
    # 64-byte rows. Column one contains a decoy in every row.
    path = Path("column.csv")
    step = count // 4 if placement == "spread" else 1
    last = 4 if placement == "prefix" else count - 1
    hits = [last - n * step for n in range(4)]
    with path.open("wb") as stream:
        for n in range(count):
            value = b"@" if n in hits else b"-"
            stream.write((b"%07d@,%s," % (n, value)).ljust(63, b".") + b"\n")
    assert path.stat().st_size == count * 64
    setup = [(b"", b"row 1 col 1"), (b"G", b"row %d col 1" % count),
             (b"l", b"row %d col 2" % count), (b"?\x06", b"? column 2   ^F source")]
    labels = [(bytes([k]), b"? column 2 @  ^N next  ^P prev", b"%07d@,\x1b[7m@\x1b[27m," % n)
              for k, n in zip(b"@\x10\x10\x10\x0e", [*hits, hits[-2]], strict=True)]
    return path, setup, labels


def jsonl_case(width, count):
    # Every value in the gap contains the needle. Only the first key does.
    path = Path("reverse.jsonl")
    row = b'{"v":"@' + b'a' * (width - 10) + b'"}\n'
    assert len(row) == width
    path.write_bytes(b'{"@":0}\n' + row * count + b'{"end":1}')
    setup = [(b"", b"q quit"), (b"G", b"q quit"), (b"?\x0b", b"? key   ^K source")]
    return path, setup, [(b"@", b"? key @  ^N next  ^P prev", b'{"\x1b[7m@\x1b[27m":0}')]


def settle(trial, key, prompt, label):
    # Prompt text can repeat before an old highlight has been replaced.
    screen = trial.screen
    previous = screen.body

    def ready():
        if screen.body is previous or screen.cursor != 4 or screen.pending != prompt:
            return False
        if label is None:
            return all(b"\x1b[7m" not in row for row in screen.body.values())
        return label in screen.body[1]

    start = time.monotonic_ns()
    assert os.write(pager.master, key) == len(key)
    trial.observe(ready)
    return (time.monotonic_ns() - start) / 1e6


def run(source, lib, unit):
    path, setup, labels = source
    with pager.run("--no-config", "--paging=always", path, mono=True) as trial:
        for key, marker in setup:
            trial.frame(key, marker=marker)
            if key == b"G" and path.suffix == ".jsonl":
                trial.observe(lambda: b'{"end":1}' in trial.screen.body.values()
                              and b"styling" not in trial.screen.pending)
        pair = processes(lib, trial)
        start = len(trial.trace)
        before = usage(lib, pair)[0]
        times = [settle(trial, *label) for label in labels]
        after, rss, footprint = usage(lib, pair)
        written = len(trial.trace) - start
        trial.finish(b"\rq")
    return dict(ms=times, cpu_ms=(after-before)*unit, terminal=written,
                rss=rss, footprint=footprint)


def exercise():
    lib = ctypes.CDLL(None, use_errno=True)
    base = (ctypes.c_uint32 * 2)()
    assert lib.mach_timebase_info(base) == 0
    unit = base[0] / base[1] / 1e6
    if args.only == "objects":
        for binary in binaries:
            pager.binary = str(binary)
            for late in (False, True):
                reject_suffix(late)
        # Pair each populated session with both controls, reversing order.
        for i in range(args.rounds):
            for late in (False, True):
                shapes = ("padding", "empty", "nested")
                for shape in shapes if i % 2 == 0 else shapes[::-1]:
                    case = f"json-{shape}-{'late' if late else 'early'}"
                    sample_case(case, json_case(1048577, late, shape), i, lib, unit)
        return
    cases = {}
    if args.only in (None, "json"):
        for length in (65537, 131073, 1048577):
            for late in (False, True):
                cases[f"json-{length}-{'late' if late else 'early'}"] = (json_case, length, late)
    if args.only in (None, "csv", "prefix"):
        for placement in ("cluster", "spread", "prefix"):
            if args.only != "prefix" or placement == "prefix":
                cases["csv-" + placement] = (csv_case, 16384, placement)
    if args.only in (None, "jsonl"):
        for width in (32, 32768):
            cases[f"jsonl-{width}"] = (jsonl_case, width, (512 << 10) // width)
    for case, (make, size, flag) in cases.items():
        source = make(size, flag)
        for i in range(args.rounds):
            sample_case(case, source, i, lib, unit)


def sample_case(case, source, i, lib, unit):
    for binary in binaries if i % 2 == 0 else binaries[::-1]:
        pager.binary = str(binary)
        sample = run(source, lib, unit)
        digest = hashlib.sha256(binary.read_bytes()).hexdigest()
        print(json.dumps(dict(sha256=digest, case=case, run=i+1, **sample)),
              file=report, flush=True)


if __name__ == "__main__":
    if not __debug__ or sys.platform != "darwin":
        raise SystemExit("Use macOS and enable assertions")
    pager.ensure_nonleader()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binaries", nargs="+", type=Path)
    parser.add_argument("--only", choices=("json", "csv", "prefix", "jsonl", "objects"))
    parser.add_argument("--rounds", type=int, default=4)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    binaries = [path.resolve(strict=True) for path in args.binaries]
    sys.argv[1:] = [str(binaries[0]), "--require-device"]
    with os.fdopen(os.dup(1), "w") as report:
        pager.suite(exercise)
