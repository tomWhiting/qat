"""E11 fresh processes. Usage: python3 -IB check_focus.py BENCH_FOCUS"""

import fcntl
from pathlib import Path
import subprocess
import sys
import tempfile


TOOLS = b"focus tools\nstep walk 2 save-1\n"
PHILOSOPHY = b"focus philosophy\nstep walk 2 save-1\n"
FIXTURE = b"link fixture evidence save-1\n"
LINKED = {
    "tools": TOOLS + b"links 2\nlink obstruction philosophy save-1\n" + FIXTURE,
    "philosophy": PHILOSOPHY + b"links 1\nlink obstruction tools save-1\n",
}


def run(exe, store, *args, expected=b""):
    child = subprocess.run([exe, store, *args], stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=15)
    want = (1, b"", b"focus unavailable\n") if expected is None else (0, expected, b"")
    if (child.returncode, child.stdout, child.stderr) != want:
        raise AssertionError(f"unexpected focus result for {args}, status {child.returncode}")
    return child.stdout


def exercise(exe, scratch):
    linked = scratch / "both"
    other = scratch / "no-link"
    run(exe, other, "seed", "unlinked")
    clean = {
        "tools": run(exe, other, "open", "tools", expected=TOOLS + b"links 1\n" + FIXTURE),
        "philosophy": run(exe, other, "open", "philosophy", expected=PHILOSOPHY + b"links 0\n"),
    }

    def call(*args, expected=b""):
        return run(exe, linked, *args, expected=expected)

    call("seed")
    policy = linked / "permission"
    inode = policy.stat().st_ino
    for grant in ("both", "tools", "philosophy", "no-link", "neither"):
        call("permit", grant)
        for focus in LINKED:
            allowed = grant in (focus, "no-link")
            view = LINKED[focus] if grant == "both" else clean[focus] if allowed else None
            for cut in ("open", "head"):
                call(cut, focus, expected=view)
    call("permit", "both")
    if policy.stat().st_ino != inode:
        raise AssertionError("writer replaced the station's lock inode")
    with policy.open("rb") as lock:
        fcntl.flock(lock, fcntl.LOCK_SH | fcntl.LOCK_NB)
        call("open", "tools", expected=LINKED["tools"])
    with policy.open("r+b") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        call("open", "tools", expected=None)

    head = LINKED.copy()
    for focus in ("philosophy", "tools"):
        call("advance-" + focus)
        call("advance-" + focus, expected=None)
        head[focus] = f"focus {focus}\nstep walk 2 save-3\nlinks 0\n".encode()
        for side in LINKED:
            call("head", side, expected=head[side])
            call("open", side, expected=LINKED[side])

    call("permit", "tools")
    call("open", "tools", expected=clean["tools"])
    call("open", "philosophy", expected=None)
    call("open", "unknown", expected=None)
    call("open", "philosophy", "both", expected=None)
    for data in (b"", b"B?", b"?"):
        policy.write_bytes(data)
        call("open", "tools", expected=None)
    policy.unlink()
    call("head", "tools", expected=None)
    print("E11 passed: cold reopen, independent moves, revocation and shared locks")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="focus-restart-") as temp:
        exercise(Path(sys.argv[1]).resolve(strict=True), Path(temp))
