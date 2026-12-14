"""Compare fresh Haematite processes with claims and a direct rebuild.

Usage: python3 -IB ops-bench/haematite/check.py BENCH_B3 CLAIMS
The caller owns both binaries. No real history, credentials or service.
"""

from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
PRIVATE = b"SIMULATED correction 26.91 ms"
EDIT = b"SIMULATED correction 26.95 ms"
TAIL = b"public tail"
LATER = b"later public review"
ACCESS = ("granted", "revoked")
REFUSAL = (1, b"", b"history unavailable\n")


def call(binary, *args, data=b"", refused=False):
    child = subprocess.run([binary, *args], input=data, cwd=ROOT, capture_output=True,
                           timeout=30, check=False)
    if refused:
        if (child.returncode, child.stdout, child.stderr) != REFUSAL:
            raise AssertionError("unsafe or missing refusal: " + args[1])
    elif child.returncode != 0 or child.stderr:
        raise AssertionError(f"{args[1]} failed, status {child.returncode}")
    return child.stdout


def rebuild(first, note, access, retry=False, later=False):
    """Canonical order of the two independent synthetic histories."""
    runs = [first + b" failed", b"8 succeeded"]
    if retry:
        runs.append(b"9 succeeded retry-of " + first)
    reviews = [(False, note), (True, TAIL)]
    if later:
        reviews.append((True, LATER))
    visible = [text for public, text in reviews if public or access == "granted"]
    lines = [b"attempts %d" % len(runs), b"reviews %d" % len(visible)]
    lines.extend(b"link attempt " + row for row in runs)
    lines.extend(b"link review " + row for row in visible)
    return b"\n".join(lines) + b"\n"


def reference(claims, first, note):
    # The pre-existing caller uses Git, one private plaintext receipt and
    # separately supplied history. Its open-v2 has no appended attempt.
    supplied = first + b"\n" + note + b"\n"
    receipt = call(claims, "history", "save", data=supplied)
    cell = Path(__file__).with_name("cell.tsv").read_bytes()
    if not receipt.startswith(b"B3/1\n" + cell):
        raise AssertionError("reference and stored citation differ")
    pinned = {}
    for grant in ACCESS:
        pinned[grant] = call(claims, "history", "open", grant, data=supplied + receipt)
        appended = supplied + TAIL + b"\n" + LATER + b"\n" + receipt
        after = call(claims, "history", "open-v2", grant, data=appended)
        if pinned[grant] != after or after != rebuild(first, note, grant):
            raise AssertionError("claims and independent pinned rebuild differ")
    return pinned


def write(binary, store, *args):
    if call(binary, store, *args):
        raise AssertionError("unexpected output on write")


def exercise(binary, claims, scratch):
    pinned = reference(claims, b"1", PRIVATE)
    for order in (("attempt", "review"), ("review", "attempt")):
        store = scratch / order[0]
        write(binary, store, "seed")
        call(binary, store, "seed", refused=True)
        cut = (store / "basis").read_bytes()
        seen = set()
        for origin in (None, *order):
            if origin:
                action = "append-" + origin
                write(binary, store, action)
                call(binary, store, action, refused=True)
                seen.add(origin)
            for access in ACCESS:
                if call(binary, store, "open", access) != pinned[access]:
                    raise AssertionError("saved view advanced or leaked a review")
                expected = rebuild(b"1", PRIVATE, access, "attempt" in seen, "review" in seen)
                if call(binary, store, "head", access) != expected:
                    raise AssertionError("head differs from fresh rebuild")
            if (store / "basis").read_bytes() != cut:
                raise AssertionError("append or read rewrote the private basis")

    # A byte-identical reconstruction under a different physical log works.
    # Changing just the first record in either origin must not.
    saved = scratch / "attempt"
    basis = saved / "basis"
    original = basis.read_bytes()
    if original != (scratch / "review" / "basis").read_bytes():
        raise AssertionError("basis depends on storage timing")
    for name, first, text in (("changed-attempt", b"2", PRIVATE), ("changed-review", b"1", EDIT)):
        other = scratch / name
        write(binary, other, "seed", name)
        expected = reference(claims, first, text)
        other_basis = other / "basis"
        changed = other_basis.read_bytes()
        for access in ACCESS:
            if call(binary, other, "open", access) != expected[access]:
                raise AssertionError("independent history does not reopen")
        other_basis.write_bytes(original)
        basis.write_bytes(changed)
        for case in (saved, other):
            for access in ACCESS:
                for query in ("open", "head"):
                    call(binary, case, query, access, refused=True)
        basis.write_bytes(original)

    for bad in (b"", original[:-1], original + b"x", bytes([original[0] ^ 1]) + original[1:]):
        basis.write_bytes(bad)
        call(binary, saved, "open", "revoked", refused=True)
    basis.unlink()
    call(binary, saved, "open", "granted", refused=True)
    call(binary, saved, "append-review", refused=True)
    basis.write_bytes(original)
    for args in (("open",), ("head", "other"), ("open", "granted", "extra")):
        call(binary, saved, *args, refused=True)
    if call(binary, saved, "open", "revoked") != pinned["revoked"]:
        raise AssertionError("failed access damaged the saved history")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="b3-restart-") as temp:
        exercise(Path(sys.argv[1]).resolve(strict=True), Path(sys.argv[2]).resolve(strict=True),
                 Path(temp))
    print("Haematite B3 passed: restart, independent appends, current access and prefix refusal")
