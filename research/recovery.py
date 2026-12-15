"""R58. Count search and lexer work in the real pager, without timing it.

python3 -IB research/recovery.py --build "$work/probe" f497609
python3 -IB research/recovery.py "$work/probe/target/debug/qat"
Use a new build directory and a private controlling PTY.
"""
import argparse
from contextlib import ExitStack
import os
from pathlib import Path
import socket
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import key_replay
from key_objects import LENGTH, recovery
from key_replay import GRANT, replace
from replay_frames import json_case, pager, reject_suffix, settle


FRAME = r'''
                    if self.search.editing().is_some() && !self.search.active()
                        && let Some(hit) = self.scratch.hit
                    {
                        use std::io::{Read, Write};
                        crate::trace(format_args!("hit {} {} {} {}", self.top.byte,
                            hit.start, hit.end, u8::from(work.recovering)));
                        let mut gate = std::os::unix::net::UnixStream::connect("gate")?;
                        gate.write_all(&[u8::from(work.recovering)])?;
                        gate.read_exact(&mut [0])?;
                    }'''


def instrument(root):
    src = root / "src"
    with (src / "main.rs").open("a") as out:
        out.write(r'''
fn trace(row: impl std::fmt::Display) {
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static EVENTS: AtomicUsize = AtomicUsize::new(0);
    assert!(EVENTS.fetch_add(1, Ordering::Relaxed) < 1024);
    let mut log = std::fs::OpenOptions::new().append(true).open("events").unwrap();
    writeln!(log, "{row}").unwrap();
}
''')
    # Hold an answered frame until the owner has actually forwarded the next
    # key. A PTY write alone cannot order the renderer's next nonblocking poll.
    owner = root / "crates/qat-terminal/src/owner.rs"
    send = "socket.write_all(&key)?;"
    replace(owner, send, send + '''
                    if matches!(key[0], 14 | 16) {
                        std::os::unix::net::UnixStream::connect("gate")?.write_all(&key)?;
                    }''')
    ui = src / "pager/interaction.rs"
    key = "Event::Key(key) => {"
    replace(ui, key, key + ' crate::trace(format_args!("key {key}"));')
    replace(ui, "frame.finish()?;", "frame.finish()?;" + FRAME)
    grant = "let progress = self.step(pages, key, file, end, &mut budget)?;"
    if "let progress = self.validate(" in (src / "pager/search/keys.rs").read_text():
        grant = "let progress = self.validate(pages, key, names, file, end, &mut budget)?;"
    replace(src / "pager/search/keys.rs", grant,
            "let from = self.at; " + grant + '''
        crate::trace(format_args!("grant {from} {} {}", self.at, 4 * qat_source::pages::LIMIT - budget));''')

    # Budget deltas count successful advances. Keep endpoints separately
    # to check the charges against the fixture, including the yielding calls.
    syntax = src / "pager/syntax.rs"
    loop = "while cursor.at < target {"
    replace(syntax, loop, '''
        let (start, lines, bytes) = (cursor.at, budget.lines, budget.bytes);
        crate::trace(format_args!("restart {target} {start}"));
        let record = |end: u64, left: &Budget| {
            crate::trace(format_args!("batch {target} {start} {end} {} {}",
                bytes - left.bytes, lines - left.lines));
        };
        ''' + loop)
    save = "self.replay = Some(cursor);"
    replace(syntax, save, "record(cursor.at, budget); " + save)
    end = "self.remember(at, cursor.clone());\n        }\n        Ok(false)"
    replace(syntax, end, end.replace("Ok(false)", "record(cursor.at, budget); Ok(false)"))
    up = "fn up(&mut self, mut steps: usize, from_end: bool) -> io::Result<usize> {"
    replace(src / "pager.rs", up, up + ' crate::trace("up");')
    item = "revealed |= item.revealed;"
    replace(src / "pager.rs", item, item + '''
            crate::trace(format_args!("item {} {}", pos.byte, item.next.byte));''')


def drive(listener, shape):
    path, setup, labels = json_case(LENGTH, True, shape)
    with pager.run("--no-config", "--paging=always", path, mono=True) as trial, ExitStack() as stack:
        def receive():
            peer = stack.enter_context(listener.accept()[0])
            peer.settimeout(4)
            return peer, peer.recv(1)

        for key, marker in setup:
            trial.frame(key, marker=marker)
        settle(trial, *labels[0])
        next_hit, previous = labels[2:]
        gate = None
        for i, (key, prompt, mark) in enumerate([labels[1], next_hit, previous, next_hit, previous]):
            assert os.write(pager.master, key) == 1
            if gate is not None:
                assert receive()[1] == key  # the owner finished forwarding it
                gate.sendall(b"+")
            settle(trial, b"", prompt, mark)
            gate, busy = receive()
            assert busy in (b"\0", b"\1")
            if i == 2 and busy == b"\1":
                # Let the rest of recovery run without another key. Only
                # release the second pair after the completed redraw.
                gate.sendall(b"+")
                settle(trial, b"", prompt, mark)
                gate, busy = receive()
            if i >= 2:
                assert busy == b"\0"
        gate.sendall(b"+")
        trial.finish(b"\rq")
    return path.read_bytes()


def groups():
    actions = []
    for line in Path("events").read_text().splitlines():
        kind, *args = line.split()
        assert kind != "up", "unexpected wrap recovery during key search"
        if kind == "key":
            key = int(args[0])
            if key in (10, 13):
                break
            actions.append((key, []))
        elif actions:
            actions[-1][1].append((kind, *map(int, args)))
    assert [key for key, _ in actions[:2]] == [47, 11]
    return actions[2:]


def grants(actions, keys):
    actual = bytes(key for key, _ in actions)
    assert actual == keys, (actual, keys)
    expected = [(start, min(start + GRANT, LENGTH), min(GRANT, LENGTH - start))
                for start in range(0, LENGTH, GRANT)]
    for key, events in actions:
        assert [row[1:] for row in events if row[0] == "grant"] == expected, key


def check_batches(doc, events, target):
    start = next(row[2] for row in events if row[0] == "restart")
    expected = recovery(doc, start, target)
    actual = [row for row in events if row[0] in ("restart", "batch")]
    pairs = []
    for a, b, lines in expected:
        pairs.extend([("restart", target, a), ("batch", target, a, b, b - a, lines)])
    assert actual == pairs, (len(actual), len(pairs), actual[:2], pairs[:2])
    return start


def summary(events):
    batches = [row for row in events if row[0] == "batch"]
    return len(batches), sum(r[4] for r in batches), sum(r[5] for r in batches)


def check(doc, shape, out):
    actions = groups()
    grants(actions, b"id\x0e\x10\x0e\x10")
    events = [row for _, rows in actions for row in rows]
    target = doc.rindex(key_replay.DOC)
    start = check_batches(doc, events, target)
    # Broken counter: retain every hit but discard each yielding batch.
    broken = [r for r in events if r[0] != "batch" or r[3] == target]
    try:
        check_batches(doc, broken, target)
    except AssertionError:
        pass
    else:
        raise AssertionError("lost recovery advances went unnoticed")
    print(shape, "start", start, "target", target, "recovery batches/bytes/lines", summary(events), file=out)
    first, second = (target + 2, target + 4), (target + 12, target + 19)
    labels = [None, first, second, first, second, first]
    phases = [[], [1], [1], [1, 0], [0], [0]]
    for (key, rows), span, phase in zip(actions, labels, phases, strict=True):
        hits = [i for i, row in enumerate(rows) if row[0] == "hit"]
        assert [rows[i][4] for i in hits] == phase
        for i in hits:
            assert rows[i][1:4] == (target, *span)
        stop = hits[0] if hits else len(rows)
        assert not any(r[0] == "grant" for r in rows[stop:])
        print(bytes([key]), "grants", sum(r[0] == "grant" for r in rows),
              "first", summary(rows[:stop]), "drain", summary(rows[stop:]), "pending", phase,
              "draw items", sum(r[0] == "item" for r in rows), file=out)
    assert all(summary(rows) == (0, 0, 0) for _, rows in actions[-2:])
    return actions


def exercise(out):
    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind("gate")
        listener.listen()
        listener.settimeout(4)
        log = Path("events")
        log.write_bytes(b"")
        reject_suffix(True)
        actions = groups()
        grants(actions, b"id")
        assert not any(r[0] == "hit" for _, rows in actions for r in rows)
        traces = []
        for shape in ("empty", "nested"):
            log.write_bytes(b"")
            traces.append(check(drive(listener, shape), shape, out))
        assert traces[0] == traces[1], "different work boundaries in equal layouts"


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", type=Path, metavar="NEW_DIR")
    parser.add_argument("source", help="probe executable, or revision with --build")
    args = parser.parse_args()
    if args.build:
        args.build.mkdir()
        key_replay.build(args.build.resolve(), args.source, instrument)
    else:
        pager.ensure_nonleader()
        sys.argv[1:] = [args.source, "--require-device"]
        with os.fdopen(os.dup(1), "w") as report:
            pager.suite(lambda: exercise(report))
