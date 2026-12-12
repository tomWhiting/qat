"""R7. Count R5 skip opportunities on hand-labelled, pinned Rust sources."""
import hashlib
import os
from pathlib import Path
import tarfile
import tomllib

if not __debug__:
    raise SystemExit("Assertions must be enabled")

from comments import summary

ROOT = Path(__file__).resolve().parents[1]
LOCAL = "b1a35304abf8f5c75f3b0ed29e3cb2878d0daa17fa4e409f1c138ef3dd1e1937"


def dependency(name, version):
    packages = tomllib.loads((ROOT / "Cargo.lock").read_text())["package"]
    pin = next(p for p in packages if (p["name"], p["version"]) == (name, version))
    cache = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
    stem = f"{name}-{version}"
    for path in cache.glob(f"*/{stem}.crate"):
        if hashlib.sha256(path.read_bytes()).hexdigest() == pin["checksum"]:
            with tarfile.open(path) as archive:
                prefix = f"{stem}/src/"
                return {f.name[len(prefix):]: archive.extractfile(f).read() for f in archive
                        if f.isfile() and f.name.startswith(prefix) and f.name.endswith(".rs")}
    raise FileNotFoundError(f"Missing verified archive for {stem}")


def measure(name, files, labels, expected):
    # Each labelled opener has no nesting in this particular corpus.
    spans = []
    for path, lines in labels.items():
        data = files[path]
        for n in lines:
            rows = data.splitlines(keepends=True)
            start = sum(map(len, rows[:n-1])) + rows[n-1].index(b"/*") + 2
            end = data.index(b"*/", start) + 2
            assert b"/*" not in data[start:end-2]
            spans.append((data, start, end))
    raw = sum(d.count(b"/*") for d in files.values())
    assert (len(files), raw, len(spans)) == expected
    print(name, "files bytes raw true", len(files), sum(map(len, files.values())), raw, len(spans))
    for width in (256, 1024, 4096, 16384):
        # Model eager construction on all full blocks. R5 walks each three times.
        blocks = sum(len(d) // width for d in files.values())
        hits = 0
        for data, start, end in spans:
            first = (start + width - 1) // width * width
            for lo in range(first, min(end, len(data) - width + 1), width):
                prior = data[max(start, lo-1):lo]
                carry = prior.decode() if prior in (b"/", b"*") else ""
                _, _, low = summary(data[lo:lo+width].decode("latin1"))[carry]
                assert (1 + low > 0) == (lo + width < end)
                hits += lo + width < end
        print(width, "blocks hits skip_bytes build_steps", blocks, hits, hits * width, 3 * blocks * width)


if __name__ == "__main__":
    with tarfile.open(ROOT / "research/fixtures/kat-0.1.0.tar.gz") as baseline:
        local = {Path(f.name).name: baseline.extractfile(f).read() for f in baseline
                 if f.isfile() and f.name.startswith("src/") and f.name.endswith(".rs")}
    digest = hashlib.sha256()
    for name, data in local.items():
        digest.update(name.encode() + b"\0" + len(data).to_bytes(8, "big") + data)
    assert digest.hexdigest() == LOCAL
    # Negative control. All nine raw openers in this source are in strings.
    measure("local", local, {}, (9, 9, 0))
    measure("proptest", dependency("proptest", "1.12.0"), {
        "arbitrary/_alloc/alloc.rs": [42], "arbitrary/_std/string.rs": [133],
        "arbitrary/_std/thread.rs": [32, 68], "bits.rs": [519],
        "test_runner/runner.rs": [257],
    }, (91, 23, 6))
    regex = dependency("regex-syntax", "0.8.12")
    measure("regex-syntax", regex, {p: [1] for p, d in regex.items() if d.startswith(b"/*!")},
            (33, 9, 9))
