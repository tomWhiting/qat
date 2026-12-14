"""Reopen a saved B3 selection in fresh processes from a private receipt.

Usage: python3 -IB ops-bench/tests/restart.py target/debug/examples/claims

Every input is synthetic. The receipt can contain the private correction,
so it stays in subprocess pipes and never appears in a message.
"""

from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
PRIVATE = b"SIMULATED correction 26.91 ms"
EDITED = b"SIMULATED correction 26.95 ms"


def run(binary, args, data):
    return subprocess.run(
        [binary, "history", *args], input=data, cwd=ROOT,
        capture_output=True, timeout=60, check=False,
    )


def inputs(first, text):
    return b"%d\n%s\n" % (first, text)


def save(binary, first, text):
    result = run(binary, ["save"], inputs(first, text))
    assert result.returncode == 0 and result.stdout and not result.stderr, "save failed"
    return result.stdout


def expected(first, text, access):
    lines = [b"attempts 2", b"reviews %d" % (2 if access == "granted" else 1),
             b"link attempt %d failed" % first, b"link attempt 8 succeeded"]
    if access == "granted":
        lines.append(b"link review " + text)
    lines.append(b"link review public tail")
    return b"\n".join(lines) + b"\n"


def opened(binary, first, text, receipt, access):
    result = run(binary, ["open", access], inputs(first, text) + receipt)
    assert result.returncode == 0 and not result.stderr, "open %s failed" % access
    assert result.stdout == expected(first, text, access), "unexpected %s view" % access
    if access == "revoked":
        assert text not in result.stdout + result.stderr, "revoked view leaks the private review"


def rejected(binary, args, data, case):
    result = run(binary, args, data)
    assert result.returncode == 1, "unexpected refusal status: " + case
    assert result.stdout == b"", "output on rejection: " + case
    assert result.stderr == b"history unavailable\n", "unexpected diagnostic: " + case


TAIL = b"public tail"
LATER = b"SIMULATED later public review"


def appended(first, text, at1, at2):
    return b"%d\n%s\n%s\n%s\n" % (first, text, at1, at2)


def reopened(binary, first, text, later, receipt, access):
    """A later public review past the saved prefix never reaches the view."""
    result = run(binary, ["open-v2", access], appended(first, text, TAIL, later) + receipt)
    assert result.returncode == 0 and not result.stderr, "open-v2 %s failed" % access
    assert result.stdout == expected(first, text, access), "unexpected open-v2 %s view" % access
    if access == "revoked":
        assert text not in result.stdout, "revoked open-v2 leaks the private review"


def append_after_capture(binary, receipt, other):
    longest = b"SIMULATED " + b"y" * 110
    for access in ("granted", "revoked"):
        # The addition is ignored, even when it repeats the tail or hidden text.
        for later in (LATER, TAIL, PRIVATE, longest):
            reopened(binary, 1, PRIVATE, later, receipt, access)
        reopened(binary, 1, EDITED, LATER, other, access)
        v2 = ["open-v2", access]
        refusals = [
            ("edited private with an append", appended(1, EDITED, TAIL, LATER) + receipt),
            ("alternate attempt with an append", appended(2, PRIVATE, TAIL, LATER) + receipt),
            ("original prefix with the edited receipt", appended(1, PRIVATE, TAIL, LATER) + other),
            ("changed public at 1, old tail later", appended(1, PRIVATE, LATER, TAIL) + receipt),
            ("hidden text at 1, old tail later", appended(1, PRIVATE, PRIVATE, TAIL) + receipt),
            ("empty public at 1", appended(1, PRIVATE, b"", LATER) + receipt),
            ("empty append", appended(1, PRIVATE, TAIL, b"") + receipt),
            ("121-byte public at 1", appended(1, PRIVATE, TAIL + b"z" * 110, LATER) + receipt),
            ("121-byte append", appended(1, PRIVATE, TAIL, longest + b"y") + receipt),
            ("control in append", appended(1, PRIVATE, TAIL, b"later\tcolumn") + receipt),
            ("invalid UTF-8 append", appended(1, PRIVATE, TAIL, b"\xff") + receipt),
            ("v1 fields for open-v2", inputs(1, PRIVATE) + receipt),
            ("oversized open-v2", appended(1, PRIVATE, TAIL, LATER) + receipt + bytes(1024)),
        ]
        for case, data in refusals:
            rejected(binary, v2, data, case + " (" + access + ")")
        rejected(binary, ["open", access], appended(1, PRIVATE, TAIL, LATER) + receipt,
                 "v2 fields for open (" + access + ")")


def main():
    if not __debug__:
        raise SystemExit("restart checks require Python assertions")
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    receipt = save(binary, 1, PRIVATE)
    for access in ("granted", "revoked"):
        opened(binary, 1, PRIVATE, receipt, access)

        # An earlier record changes while the public tail stays identical.
        changed = [("edited first review", inputs(1, EDITED) + receipt),
                   ("alternate first attempt", inputs(2, PRIVATE) + receipt),
                   ("one changed receipt byte", inputs(1, PRIVATE) + bytes([receipt[0] ^ 1]) + receipt[1:]),
                   ("truncated receipt", inputs(1, PRIVATE) + receipt[:-1]),
                   ("empty receipt", inputs(1, PRIVATE)),
                   ("extra receipt byte", inputs(1, PRIVATE) + receipt + b"\n"),
                   ("repeated receipt", inputs(1, PRIVATE) + receipt + receipt)]
        for case, data in changed:
            rejected(binary, ["open", access], data, case + " (" + access + ")")

    # The changed history saves its own receipt. Neither validates the other.
    other = save(binary, 1, EDITED)
    for access in ("granted", "revoked"):
        opened(binary, 1, EDITED, other, access)
        rejected(binary, ["open", access], inputs(1, PRIVATE) + other,
                 "original records with the edited receipt (" + access + ")")
    moved = save(binary, 2, PRIVATE)
    opened(binary, 2, PRIVATE, moved, "granted")
    rejected(binary, ["open", "granted"], inputs(1, PRIVATE) + moved,
             "original attempt with the alternate receipt")

    append_after_capture(binary, receipt, other)

    # The private text is bounded at 120 bytes.
    longest = b"SIMULATED " + b"x" * 110
    assert len(longest) == 120
    opened(binary, 1, longest, save(binary, 1, longest), "granted")
    rejected(binary, ["save"], inputs(1, longest + b"x"), "121-byte save")
    rejected(binary, ["open", "granted"], inputs(1, longest + b"x") + receipt, "121-byte open")
    rejected(binary, ["save"], inputs(8, PRIVATE), "duplicate attempt ID")
    rejected(binary, ["save"], inputs(1, b"\xff"), "invalid UTF-8")
    rejected(binary, ["save"], inputs(1, b"first\tcolumn"), "embedded separator")
    rejected(binary, ["open", "revoked"], inputs(1, PRIVATE) + bytes(1025), "oversized input")


if __name__ == "__main__":
    main()
