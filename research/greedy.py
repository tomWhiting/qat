"""R60. Repeated regex search on a foreground PTY.

python3 -IB research/greedy.py build NEW_DIR f32e086
python3 -IB research/greedy.py controls NEW_DIR
python3 -IB research/greedy.py time NEW_DIR > "$work/repeats.jsonl"  # macOS, serial
"""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import recovery
from interactive import pager, processes, usage
from key_replay import build, replace


PATTERN = br"X[a\nZ]*Z"
PROMPT = b"/ regex " + PATTERN + b"  ^N next  ^P prev"
LINE = b"a" * 63
SPANS = ((6, 131083), (262164, 393241))
LENGTH = 524322
A, B, END = range(3)
# Each ] after B must scan to EOF, retain B and offer wrap. [ returns to A.
ACTIONS = [(b"]", B), (b"[", A)] * 2 + [(b"]", B), (b"]", END), (b"[", A)] * 2


def fixture(late):
    block = (LINE + b"\n") * 2048
    miss = (b"Xaa\n" if late else b"Xba\n") + block + b"Y!\n"
    doc = b"start\nXZa\n" + block + b"Z!\n" + miss + b"XaZ\n" + block + b"Z!\n" + miss
    assert len(doc) == LENGTH
    assert tuple(m.span() for m in re.finditer(PATTERN, doc)) == SPANS
    path = Path("words.rs")
    path.write_bytes(doc)
    return path


def highlight(text):
    return b"\x1b[7m" + text + b"\x1b[27m"


def rows(which):
    first = b"XZa" if which == A else b"XaZ"
    return {1: highlight(first)} | dict.fromkeys((2, 3, 4), highlight(LINE))


def preview(trial):
    original = trial.frame()
    trial.frame(b"/", marker=b"/ ")
    # Compile the complete expression once. Its literal spelling is absent.
    trial.frame(PATTERN, marker=PATTERN + b"  not found")
    return original, trial.frame(b"\x12", marker=PROMPT)


def begin(trial):
    original, found = preview(trial)
    assert found == rows(A), found
    return original


def short_match():
    # Destroy only the last Z of the first hit. The prompt and selected start
    # are unchanged, but the inverse video must now end two bytes into row 1.
    path = fixture(True)
    original = path.read_bytes()
    end = SPANS[A][1]
    doc = original[:end - 1] + b"Y" + original[end:]
    assert [m.span() for m in re.finditer(PATTERN, doc)] == [(6, 8), SPANS[B]]
    path.write_bytes(doc)
    with pager.run("--no-config", "--paging=always", path, mono=True) as trial:
        _, found = preview(trial)
        assert found == {1: highlight(b"XZ") + b"a", 2: LINE, 3: LINE, 4: LINE}
        assert found != rows(A)
        assert trial.frame(b"\r", marker=status(A)) == found
        trial.finish()


def status(which, styling=False):
    answer = (b"end  ] wrap" if which == END else
              b"match  [] prev/next  byte %d" % SPANS[which][0])
    suffix = (b"  styling" if styling else b"") + b"  file  0..%d" % LENGTH
    return b"q quit  n numbers  " + answer + suffix


def repeat(trial, key, which):
    screen = trial.screen
    previous = screen.body
    pending, complete = status(which, True), status(which)
    start = time.monotonic_ns()
    assert os.write(pager.master, key) == 1
    trial.observe(lambda: screen.body is not previous and screen.cursor == 4
                  and screen.pending in (pending, complete))
    first = time.monotonic_ns()
    assert screen.body == rows(which), screen.body
    provisional = screen.pending == pending
    done = first
    if provisional:
        trial.observe(lambda: screen.cursor == 4 and screen.pending == complete)
        done = time.monotonic_ns()
        assert screen.body == rows(which)
    return (first - start) / 1e6, (done - start) / 1e6, provisional


def run(late, lib=None, unit=None):
    path = fixture(late)
    with pager.run("--no-config", "--paging=always", path, mono=True) as trial:
        begin(trial)
        assert trial.frame(b"\r", marker=status(A)) == rows(A)
        if lib:
            owner, renderer = processes(lib, trial)
        measures = []
        for key, which in ACTIONS:
            if lib:
                before = len(trial.trace)
                t0 = usage(lib, [owner])[0]
                t1 = usage(lib, [renderer])[0]
            first, done, provisional = repeat(trial, key, which)
            if lib:
                t2, rss, fp = usage(lib, [renderer])
                t3, owner_rss, owner_fp = usage(lib, [owner])
                measures.append(dict(first_ms=first, settled_ms=done, styling=provisional,
                                     owner_ms=(t3 - t0) * unit, renderer_ms=(t2 - t1) * unit,
                                     terminal=len(trial.trace) - before, rss=rss + owner_rss,
                                     footprint=fp + owner_fp))
        trial.finish()
    return measures


# Counter probe only. Keep the PTY and event loop intact. In the cancellation
# cases hold the first full yield until the owner has forwarded Escape.
GATE = r"""
        let progress = match status {
            Status::NeedInput => 0, Status::Yield => 1, Status::Miss => 2,
            Status::Hit(_) => 3, Status::Exhausted => 4,
        };
        crate::trace(format_args!("feed {} {offset} {} {} {} {progress}",
            self.low, self.stream.next_offset(), bytes.len(), 65536 - grant));
        if progress == 1 && std::path::Path::new("cancel").exists() {
            use std::io::{Read, Write};
            let mut gate = std::os::unix::net::UnixStream::connect("gate")?;
            gate.write_all(b"Y")?;
            gate.read_exact(&mut [0])?;
        }"""


def instrument(root):
    # Reuse R58's recovery, draw-item and key-dispatch counters. Replace its
    # per-hit barrier with a receipt for the selected span, even off screen.
    recovery.instrument(root)
    ui = root / "src/pager/interaction.rs"
    replace(ui, recovery.FRAME, r"""
                    if !self.search.active() && let Some(h) = self.scratch.hit {
                        crate::trace(format_args!("hit {} {} {} {}", self.top.byte,
                            h.start, h.end, u8::from(work.recovering)));
                    }""")
    owner = root / "crates/qat-terminal/src/owner.rs"
    replace(owner, "if matches!(key[0], 14 | 16)", "if key[0] == 27")
    job = root / "src/pager/search/job.rs"
    replace(job, "let status = self", "let mut grant = 65536; let status = self")
    replace(job, ".feed(offset, bytes, at_end && !live, 65536)",
            ".feed_with_grant(offset, bytes, at_end && !live, &mut grant)")
    stop = '.map_err(|_| io::Error::other("inconsistent regex input"))?;'
    replace(job, stop, stop + GATE)


def cancel(listener, reverse):
    path = fixture(True)
    with pager.run("--no-config", "--paging=always", path, mono=True) as trial:
        initial = begin(trial)
        if reverse:
            assert trial.frame(b"\x0e", marker=PROMPT) == rows(B)
        flag = Path("cancel")
        flag.touch()
        assert os.write(pager.master, b"\x10" if reverse else b"\x0e") == 1
        with listener.accept()[0] as gate:
            gate.settimeout(4)
            assert gate.recv(1) == b"Y"
            assert os.write(pager.master, b"\x1b") == 1
            with listener.accept()[0] as owner:
                owner.settimeout(4)
                assert owner.recv(1) == b"\x1b"
            flag.unlink()
            gate.sendall(b"+")
        assert trial.frame(marker=b"/ find") == initial
        trial.frame(b"/", marker=b"/ ")
        assert highlight(b"start") == trial.frame(b"start", marker=b"/ start  ^N next")[1]
        trial.finish(b"\rq")


def groups():
    actions = []
    for line in Path("events").read_text().splitlines():
        kind, *numbers = line.split()
        if kind == "key":
            actions.append((int(numbers[0]), []))
        elif actions:
            actions[-1][1].append((kind, *map(int, numbers)))
    return actions


def scan(events, which):
    feeds = [e[1:] for e in events if e[0] == "feed"]
    intervals = []
    end = lo = None
    for low, start, stop, offered, steps, state in feeds:
        assert 0 <= start <= stop <= start + offered <= LENGTH
        assert offered <= 16384
        assert 0 < steps <= 65536 and 0 <= state <= 3
        if state == 0:
            assert stop == start + offered
        if state == 1:
            assert steps == 65536
        if end is not None:
            assert (start, low) == (end, lo)
        else:
            assert low == start
            intervals.append([low, None])
        intervals[-1][1] = stop
        end = None if state >= 2 else stop
        lo = low
    assert end is None and all(r[-1] != 3 for r in feeds[:-1])
    assert feeds[-1][-1] == (2 if which == END else 3)
    if which == END:
        assert intervals == [[SPANS[B][0] + 1, LENGTH]]
    elif which == B:
        assert intervals == [[SPANS[A][0] + 1, SPANS[B][1] + 1]]
    else:
        # Widening start ranges can replay a suffix, even though no start
        # belongs to two ranges. There must be no skipped bytes in the union.
        high = SPANS[B][0]
        for low, stop in intervals[:-1]:
            assert low < high <= stop
            high = low
        assert intervals[-1] == [0, SPANS[A][1] + 1] and high <= SPANS[A][1] + 1
    return dict(feeds=len(feeds), yields=sum(e[-1] == 1 for e in feeds),
                steps=sum(e[-2] for e in feeds), consumed=sum(e[2] - e[1] for e in feeds),
                offered=sum(e[3] for e in feeds), intervals=intervals)


def check(doc, actions):
    accepted = next(i for i, (key, _) in enumerate(actions) if key in (10, 13))
    assert [r[1:] for r in actions[accepted][1] if r[0] == "hit"] == [(6, *SPANS[A], 0)]
    assert actions[-1][0] == ord("q")
    repeats = actions[accepted + 1:-1]
    results = []
    for i, ((key, events), (expected, which)) in enumerate(zip(repeats, ACTIONS, strict=True)):
        assert key == expected[0]
        start, finish = SPANS[min(which, B)]
        hits = [e[1:] for e in events if e[0] == "hit"]
        assert hits == [(start, start, finish, busy) for busy in ([1, 0] if i == 0 else [0])], hits
        summary = scan(events, which)
        first = next(j for j, event in enumerate(events) if event[0] == "hit")
        assert not any(r[0] == "feed" for r in events[first:])
        summary["drain"] = recovery.summary(events[first:])
        assert summary["drain"] == ((15, 245578, 3840) if i == 0 else (0, 0, 0))
        if which != END:
            summary["restart"] = recovery.check_batches(doc, events, start)
        else:
            assert recovery.summary(events) == (0, 0, 0)
        summary.update(recovery=recovery.summary(events), draw=sum(e[0] == "item" for e in events))
        assert summary["draw"] == 4 * (1 + len(hits))
        results.append(summary)
    assert results[2] == results[4] == results[7]
    assert results[1] == results[3] == results[6] == results[9]
    assert results[5] == results[8]
    assert results[0]["recovery"] == (16, 261962, 4096)
    assert results[1]["recovery"] == (1, 6, 1)
    assert results[2]["recovery"] == (1, 3, 1)
    return results


def controls(report):
    log = Path("events")
    log.write_bytes(b"")
    short_match()
    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind("gate")
        listener.listen()
        listener.settimeout(4)
        for reverse in (False, True):
            log.write_bytes(b"")
            cancel(listener, reverse)
            actions = groups()
            i = next(j for j, (key, _) in enumerate(actions) if key == 27)
            key, events = actions[i - 1]
            feeds = [r for r in events if r[0] == "feed"]
            assert key == (16 if reverse else 14)
            assert feeds[-1][-2:] == (65536, 1)
            assert all(r[-1] in (0, 2) for r in feeds[:-1])
            assert not any(r[0] == "hit" for r in events)
            assert not any(r[0] == "feed" for _, rows in actions[i:] for r in rows)
            print("cancel", key, len(feeds), "feeds", feeds[-1], file=report, flush=True)
    for late in (False, True):
        log.write_bytes(b"")
        run(late)
        actions = groups()
        data = Path("words.rs").read_bytes()
        results = check(data, actions)
        # A one-byte error at the far end is invisible on this screen.
        # The receipt must reject it even when every observed row was right.
        for key, events in actions:
            if key == ord("]") and any(r[0] == "hit" for r in events):
                j = next(i for i, r in enumerate(events) if r[0] == "hit")
                hit, top, start, end, busy = events[j]
                events[j] = (hit, top, start, end - 1, busy)
                break
        try:
            check(data, actions)
        except AssertionError:
            pass
        else:
            raise AssertionError("a shortened match went unnoticed")
        print("late" if late else "early", json.dumps(results[:3] + [results[5]]),
              file=report, flush=True)


def timed(report):
    short_match()
    lib = ctypes.CDLL(None, use_errno=True)
    base = (ctypes.c_uint32 * 2)()
    assert lib.mach_timebase_info(base) == 0
    unit = base[0] / base[1] / 1e6
    for i in range(6):
        for late in ((False, True) if i % 2 == 0 else (True, False)):
            result = run(late, lib, unit)
            print(json.dumps(dict(late=late, round=i + 1, actions=result)), file=report, flush=True)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("build", "controls", "time"))
    parser.add_argument("root", type=Path)
    parser.add_argument("revision", nargs="?")
    args = parser.parse_args()
    base = args.root.resolve()
    if args.mode == "build":
        if not args.revision:
            parser.error("build needs a revision")
        base.mkdir()
        for name, patch in (("probe", instrument), ("stock", lambda _: None)):
            (base / name).mkdir()
            build(base / name, args.revision, patch, release=True)
    else:
        if args.revision or args.mode == "time" and sys.platform != "darwin":
            parser.error("no revision for controls/time. Timings require macOS")
        probe = args.mode == "controls"
        binary = base / ("probe" if probe else "stock") / "target/release/qat"
        pager.ensure_nonleader()
        sys.argv[1:] = [str(binary), "--require-device"]
        with os.fdopen(os.dup(1), "w") as out:
            print(hashlib.sha256(binary.read_bytes()).hexdigest(), file=sys.stderr)
            pager.suite(lambda: controls(out) if probe else timed(out))
