"""F1. Add-on to research/key_replay.py for REPLAY=publication.

Change one byte after the final JSON offer is parsed and before the answer
is published. The caller must replay from byte 0 against the open file and
show no result from the earlier bytes. No terminal or wall-clock measurement.
"""
import json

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
