"""R58. python3 -IB research/publication.py [revision] exercises publication on a private PTY.

key_replay.py --publication changes a byte before publication and checks
replay. The standalone trial invalidates two successive answers and
cancels before another pass. JSONL checks a changed warning on the same hit.
No timing claims.
"""
import argparse
import json
import os
from pathlib import Path
import socket
import sys
import tempfile

GRANT = 65536
LENGTH = GRANT + 1
DOC = (b'{"id":"id","' + b"\\" + b'u0069d":2}').ljust(LENGTH)
ABSENT = DOC.replace(b'id"', b'ix"').replace(b'9d"', b'9x"')
OPEN = DOC.replace(b"}", b" ")


def names(doc):
    try:
        return [name for name, _ in json.loads(doc, object_pairs_hook=list)]
    except json.JSONDecodeError:
        return None


assert DOC[2:4] == b"id" and DOC[12:19] == b"\\" + b"u0069d" and names(DOC) == ["id", "id"]
assert names(ABSENT) == ["ix", "ix"] and names(OPEN) is None
# Original, changed offset, replacement, decoded keys afterwards, expected hit.
CASES = [
    (DOC, 3, b"x", ["ix", "id"], ["hit 12 19"]),
    (DOC, LENGTH - 1, b"!", None, []),
    (ABSENT, 3, b"d", ["id", "ix"], ["hit 2 4"]),
    (OPEN, LENGTH - 1, b"}", ["id", "id"], ["hit 2 4"]),
]
PASS = [f"offer {at} {min(16384, LENGTH - at)}" for at in range(0, LENGTH, 16384)]
MARK = f"publication {LENGTH}"

# A whole-file key search arrives here once: i first, then id. Pause on the
# second arrival only. A replay of id arrives a third time and runs through.
PUBLISH = "Ok(self.finish(file))"
HOOK = '''if std::env::var("REPLAY").as_deref() == Ok("publication")
            && PUBLICATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 1
        {
            println!("publication {}", self.at);
            crate::pager::interaction::revise()?;
        }
        '''
COUNTER = '''
static PUBLICATIONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
'''


def instrument(root, replace):
    """The replay trial supplies the publication keys and a pub(super) revise()."""
    keys = root / "src/pager/search/keys.rs"
    replace(keys, PUBLISH, HOOK + PUBLISH)
    with keys.open("a") as out:
        out.write(COUNTER)


def check(trace, first, hits, last):
    """The rejected answer must yield before another grant reads from zero."""
    events = [e for e in trace if e.split()[0] not in ("scan", "select", "fill", "stamp")]
    def attempt(key):
        return [f"grant {GRANT}", *PASS[:-1], f"tick {key} searching source",
                f"grant {GRANT}", PASS[-1]]
    expected = [*attempt(105), f"tick 105 {first}", *attempt(100), MARK,
                "tick 100 searching source", *attempt(100), *hits, f"tick 100 {last}"]
    assert events == expected, (events, expected)


def observe(binary, rewrite):
    path = binary.parent / "publication.json"
    for doc, at, byte, keys, hits in CASES:
        path.write_bytes(doc)
        trace = rewrite(binary, "publication", path, at, byte)
        assert names(path.read_bytes()) == keys
        first = "invalid JSON" if doc == OPEN else "no match"
        last = "invalid JSON" if keys is None else "key match"
        check(trace, first, hits, last)
        print("publication", at, byte, last, hits, "replayed", LENGTH, "bytes")


INVERSE = b"\x1b[7m"


def churn(pager, pause):
    """Verify the public frames independently of the renderer trace."""
    path = Path("churn.json")
    data = b'\n{"a":1,\n"x":2}'.ljust(LENGTH)
    assert data[3:4] == b"a" and data[10:11] == b"x" and names(data) == ["a", "x"]
    assert data[14:15] == b"}" and names(data[:14] + b" " + data[15:]) is None
    # Each gate reports the parser's provisional hit, miss or invalid input.
    for key, outcomes in [(b"x", b"HH"), (b"m", b"MM"), (b"x", b"HI")]:
        path.write_bytes(data)
        with pager.run("--no-config", "--paging=always", path, mono=True,
                       settings={"QAT_CHURN": "gate"}) as trial:
            trial.frame()
            anchor = trial.frame(b"/\x0ba\r", marker=b"key match  [] prev/next  byte 3 ")
            assert INVERSE + b"a" in b"".join(anchor.values()), anchor
            # The accepted hit moves past the leading LF. Escape must keep
            # that new anchor but discard its stale highlight and notice.
            plain = {row: pager.CSI.sub(b"", text) for row, text in anchor.items()}
            assert plain[1] == b'{"a":1,', plain
            trial.frame(b"/\x0b", marker=b"/ key ")
            before = len(trial.trace)
            os.write(pager.master, key)
            pause(path, outcomes)

            def restored():
                status = pager.CSI.sub(b"", trial.screen.pending)
                return (trial.screen.cursor == len(trial.screen.rows) - 1 and b"q quit" in status
                        and b"file  0..65537" in status and trial.screen.body == plain)

            trial.observe(restored)
            # The trace is contiguous, so a split read cannot hide a frame.
            raw = bytes(trial.trace[before:])
            text = pager.CSI.sub(b"", raw)
            assert INVERSE + b"x" not in raw, raw[-512:]
            # Starting on line two makes a miss offer forward wrap.
            stale = (b"key match", b"byte 10 ", b"^N next", b"^N wrap", b"not found", b"invalid JSON")
            assert not any(word in text for word in stale), text[-512:]
            hit = trial.frame(b"/\x0bx\r", marker=b"key match  [] prev/next  byte 10 ")
            body = b"".join(hit.values())
            assert INVERSE + b"x" in body and INVERSE + b"a" not in body, hit
            trial.finish()
        assert path.read_bytes() == data
        path.unlink()
        check_cancel(Path("events").read_text().splitlines(), key)
        Path("events").unlink()


# The next pass keeps the real terminal, renderer and keyboard owner.
# Pause only the final offer of the draft and its first retry. The saved
# query and the stable query on either side of Escape run freely.
GATE = r'''
        let answer = self.finish(file);
        let pass = PUBLICATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if pass == 1 || pass == 2 {
            use std::io::{Read, Write};
            assert_eq!(self.at, 65537);
            let mut gate = std::os::unix::net::UnixStream::connect(std::env::var_os("QAT_CHURN").unwrap())?;
            gate.write_all(&[match answer {
                Progress::Found(_) => b'H',
                Progress::Exhausted => b'M',
                Progress::Malformed => b'I',
                _ => unreachable!(),
            }])?;
            gate.read_exact(&mut [0])?;
        }
        Ok(answer)'''


# Pause on a provisional JSONL match before Replay::advance checks the file.
# The second answer after a rewrite must pass through this same point.
LINES = r'''
                        let answer = scan.step(self.file, None, pages, query, &mut self.waiting, stop)?;
                        if let Progress::Found(ref hit) = answer {
                            use std::io::{Read, Write};
                            assert_eq!((hit.start, hit.end), (4, 5));
                            let mut gate = std::os::unix::net::UnixStream::connect("gate")?;
                            gate.write_all(if scan.skipped { b"S" } else { b"K" })?;
                            gate.read_exact(&mut [0])?;
                        }
                        Ok(answer)'''


def instrument_churn(root, replace):
    replace(root / "src/pager/search/job.rs",
            "scan.step(self.file, None, pages, query, &mut self.waiting, stop)", LINES)
    keys = root / "src/pager/search/keys.rs"
    replace(keys, PUBLISH, GATE)
    with keys.open("a") as out:
        out.write(COUNTER)
    owner = root / "crates/qat-terminal/src/owner.rs"
    # A write to the PTY master alone cannot order the next renderer poll.
    send = "socket.write_all(&key)?;"
    replace(owner, send, send + '''
                    if key[0] == 27 {
                        std::os::unix::net::UnixStream::connect(std::env::var_os("QAT_CHURN").unwrap())?
                            .write_all(&key)?;
                    }''')

    # Record the renderer's grants, results and transition to a blocking wait.
    pages = root / "crates/qat-source/src/pages.rs"
    with pages.open("a") as out:
        out.write('''
pub fn trace(event: impl std::fmt::Display) {
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static EVENTS: AtomicUsize = AtomicUsize::new(0);
    assert!(EVENTS.fetch_add(1, Ordering::Relaxed) < 256);
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open("events").unwrap();
    writeln!(log, "{event}").unwrap();
}
''')
    stamp = "            let stat = file.metadata()?;"
    replace(pages, stamp, '            trace("stamp");\n' + stamp)
    read = "file.read_exact_at(&mut self.buf[..size], lo)?;"
    replace(pages, read, 'trace("fill"); ' + read)
    grant = "let mut budget = 4 * qat_source::pages::LIMIT;"
    note = "qat_source::pages::trace"
    replace(keys, grant, grant + f' {note}(format_args!("grant {{}}", self.at));')
    ui = root / "src/pager/interaction.rs"
    replace(ui, "                    -1\n", f'                    {note}("idle"); -1\n')
    key = "Event::Key(key) => {"
    replace(ui, key, key + f' {note}(format_args!("key {{key}}"));')
    settled = "work.dirty |= last != self.search.message;"
    replace(ui, settled, f'{note}(self.search.message); ' + settled)


def check_cancel(events, key):
    # Two complete scans. Every grant must leave the caller searching,
    # even if the renderer has not sent the next frame yet.
    start = events.index(f"key {ord(key)}")
    stop = events.index("key 27")
    step = ["grant 0", "searching source", "grant 65536", "searching source"]
    work = [e for e in events[start + 1:stop] if e not in ("stamp", "fill")]
    assert work == step * 2, events
    resume = events.index("key 47", stop)
    restored = events[stop + 1:resume]
    # Escape checks the bookmark and may refill to repaint it. From
    # the idle wait until the next prompt there must be no such work.
    assert set(restored) <= {"stamp", "fill", "idle"}, restored
    assert "idle" in restored and set(restored[restored.index("idle"):]) == {"idle"}, restored


def invalidate(path, offset=None, byte=None):
    """Require a visible metadata change with stable file size and mtime."""
    before = path.stat()
    if offset is None:
        path.chmod(before.st_mode ^ 0o200)
    else:
        with path.open("r+b") as stream:
            stream.seek(offset)
            stream.write(byte)
        os.utime(path, ns=(before.st_atime_ns, before.st_mtime_ns))
    after = path.stat()
    assert before.st_ctime_ns != after.st_ctime_ns, "ctime did not advance"
    assert before.st_mtime_ns == after.st_mtime_ns and before.st_size == after.st_size


def warning(pager, listener):
    path = Path("warning.jsonl")
    earlier = Path("earlier.jsonl")
    earlier.write_bytes(b"!\n")
    # S marks a skipped row in this operand. K marks a clean key hit.
    # Repairing this operand must preserve a previous operand's warning.
    for prior, initial, change, answers, skipped in [
        ([], b"!", None, b"S", True),
        ([], b"!", b"0", b"SK", False),
        ([], b"0", b"!", b"KS", True),
        ([earlier], b"!", b"0", b"SK", True),
    ]:
        path.write_bytes(initial + b'\n{"x":1}\n')
        with pager.run("--no-config", "--paging=always", *prior, path, mono=True) as trial:
            trial.frame()
            trial.frame(b"/\x0b", marker=b"/ key ")
            start = len(trial.trace)
            os.write(pager.master, b"x")
            for index, answer in enumerate(answers):
                with listener.accept()[0] as renderer:
                    renderer.settimeout(4)
                    assert renderer.recv(1) == bytes([answer]), answers
                    if not index and change:
                        invalidate(path, 0, change)
                    renderer.sendall(b"+")
            preview = trial.frame(marker=b"^N next")
            assert (b"skipped malformed" in trial.screen.pending) == skipped, trial.screen.pending
            accepted = trial.frame(b"\r", marker=b"key match  [] prev/next  byte 4 ")
            assert (b"skipped malformed" in trial.screen.pending) == skipped, trial.screen.pending
            assert preview == accepted and INVERSE + b"x" in accepted[1], accepted
            assert pager.CSI.sub(b"", accepted[1]) == b'{"x":1}'
            trial.finish()
            text = pager.CSI.sub(b"", bytes(trial.trace[start:]))
            assert (b"skipped malformed" in text) == skipped, text[-512:]
        settled = [e for e in Path("events").read_text().splitlines() if e.endswith("key match")]
        assert settled == ["skipped malformed, key match" if skipped else "key match"], settled
        Path("events").unlink()


def run_churn(pager):
    def pause(path, outcomes):
        for number, expected in enumerate(outcomes):
            with listener.accept()[0] as renderer:
                renderer.settimeout(4)
                assert renderer.recv(1) == bytes([expected]), outcomes
                if outcomes == b"HI":
                    # Remove the closing brace, then repair it before publication.
                    invalidate(path, 14, b"}" if number else b" ")
                else:
                    invalidate(path)
                if number:
                    os.write(pager.master, b"\x1b")
                    with listener.accept()[0] as owner:
                        owner.settimeout(4)
                        assert owner.recv(1) == b"\x1b"
                renderer.sendall(b"+")

    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind("gate")
        listener.listen()
        listener.settimeout(4)
        churn(pager, pause)
        warning(pager, listener)


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import pager
    import key_replay

    pager.ensure_nonleader()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("revision", nargs="?", default="HEAD")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as root:
        binary = key_replay.build(Path(root), args.revision, instrument_churn, key_replay.replace)
        sys.argv[1:] = [str(binary), "--require-device"]
        pager.suite(lambda: run_churn(pager))
