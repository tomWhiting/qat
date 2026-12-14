"""Public evidence only. Usage: python3 -IB check_catalog.py BENCH_CATALOG PRODUCER"""

from pathlib import Path
import hashlib
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
LIMIT = 256 * 1024


def run(command, data=b"", refused=False):
    child = subprocess.run(command, input=data, cwd=ROOT, capture_output=True, timeout=30)
    if refused:
        if (child.returncode, child.stdout, child.stderr) != (1, b"", b"catalogue unavailable\n"):
            raise AssertionError("failed to refuse a bad catalogue or root")
    elif child.returncode != 0 or child.stderr:
        raise AssertionError(f"catalogue command failed, status {child.returncode}")
    return child.stdout


def readback(binary, store, data):
    output = run([binary, store, "import"], data)
    if not re.fullmatch(b"[0-9a-f]{64}\n", output):
        raise AssertionError("expected one canonical root")
    pin = output[:-1].decode("ascii")

    def state():
        return {p.relative_to(store): (p.stat().st_mtime_ns, p.stat().st_size)
                for p in store.rglob("*")}

    before = state()
    if run([binary, store, "export", pin]) != data:
        raise AssertionError("export bytes differ")
    run([binary, store, "export", pin[:-1]], refused=True)
    if before != state():
        raise AssertionError("read changed the catalogue directory")
    return pin


def fixture(last_size, extra=9):
    # Fifteen fixed spans and one variable span. Embedded delimiters are text.
    def span(role, size=16384):
        text = "é\nend\ncomplete\n".encode().ljust(size, b"x")
        return role + b" src/x 1 4 0 %d\n" % len(text) + text + b"\n"

    out = bytearray(b"ops-bench 1\n")
    for name in (b"membership", b"comment-plan", b"comments"):
        out.extend(b"case " + name + b" " + b"a" * 40 + b"\n")
        out.extend(span(b"goal") + span(b"gap"))
        if name == b"membership":
            out.extend(span(b"assertion") * extra)
            out.extend(span(b"assertion", last_size))
        out.extend(b"end\n")
    return bytes(out) + b"complete\n"


def digests(store):
    # One bounded read at a time. Directories contribute their mtime only.
    def entry(path):
        if not path.is_file():
            return path.stat().st_mtime_ns, None
        with path.open("rb") as file:
            return path.stat().st_mtime_ns, hashlib.file_digest(file, "sha256").digest()

    return {p.relative_to(store): entry(p) for p in store.rglob("*")}


def interrupted(binary, scratch, accepted, pin, source):
    # Publication stops after the store commits and before anyone holds the
    # pin. The operator accepted nothing, so only the earlier pair stands.
    data = fixture(100, extra=0)
    before = digests(accepted)
    pending = scratch / "unacknowledged"
    reader, writer = os.pipe()
    os.close(reader)
    try:
        child = subprocess.run([binary, pending, "import"], input=data, cwd=ROOT, stdout=writer,
                               stderr=subprocess.PIPE, timeout=30)
    finally:
        os.close(writer)
    if (child.returncode, child.stderr) != (1, b"catalogue unavailable\n"):
        raise AssertionError("an unreadable receipt was not refused exactly")
    # An acknowledged import of the same bytes names the root for this case.
    reference = readback(binary, scratch / "acknowledged", data)
    # The refused import did commit. Nothing rolled it back.
    if run([binary, pending, "export", reference]) != data:
        raise AssertionError("the unacknowledged store lacks its commit")
    run([binary, pending, "import"], data, refused=True)
    # Neither pair can stand in for the other.
    run([binary, pending, "export", pin], refused=True)
    run([binary, accepted, "export", reference], refused=True)
    if digests(accepted) != before or run([binary, accepted, "export", pin]) != source:
        raise AssertionError("the accepted pair changed")
    # The accepted pair does not depend on the unacknowledged directory.
    shutil.rmtree(pending)
    if digests(accepted) != before or run([binary, accepted, "export", pin]) != source:
        raise AssertionError("the accepted pair needed the unacknowledged store")
    return len(data)


def exercise(binary, producer, scratch):
    source = run([producer])
    store = scratch / "curated"
    pin = readback(binary, store, source)
    run([binary, store, "import"], source, refused=True)
    # A distinct, valid Haematite root must never substitute for the pin.
    size = LIMIT - len(fixture(10000)) + 10000
    maximum = fixture(size)
    if len(maximum) != LIMIT:
        raise AssertionError("invalid size control")
    other = scratch / "maximum"
    other_pin = readback(binary, other, maximum)
    run([binary, other, "export", pin], refused=True)
    run([binary, store, "export", other_pin], refused=True)
    run([binary, store, "export"], refused=True)
    run([binary, store, "export", pin, "extra"], refused=True)

    small = fixture(100, extra=0)
    invalid = [b"", source[:-1], source + b"extra", fixture(size+1), fixture(16385, extra=0),
               small.replace(b"end\n", b"\xffxx\n", 1),
               small.replace(b"goal src/x", b"goal " + b"x"*513, 1),
               small.replace(b"src/x 1 4 0", b"src/x 1 4 65536", 1),
               small.replace(b"src/x 1 4 0", b"src/x 1 3 0", 1),
               small.replace(b"16384\n", b"16383\n", 1),
               small.replace(b"case comments ", b"case comment-plan ", 1),
               # The service refuses these revisions and paths. So must the importer.
               small.replace(b"a" * 40, b"A" * 40, 1),
               small.replace(b"goal src/x", b"goal src/\rx", 1),
               small.replace(b"goal src/x", b"goal \xc2\xa0", 1),
               small.replace(b"goal src/x", b"goal \xef\xbb\xbf", 1)]
    for data in invalid:
        target = scratch / "invalid"
        run([binary, target, "import"], data, refused=True)
        if target.exists():
            raise AssertionError("malformed input created a store")
    unheard = interrupted(binary, scratch, store, pin, source)
    print(f"Public catalogue passed: {len(source)} bytes, exact {LIMIT}-byte bound and changed root")
    print(f"Interrupted handoff passed: {unheard} bytes committed, no receipt, accepted pair intact")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="catalog-restart-") as temp:
        exercise(Path(sys.argv[1]).resolve(strict=True), Path(sys.argv[2]).resolve(strict=True),
                 Path(temp))
