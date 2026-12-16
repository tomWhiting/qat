"""Compare navigation on a sparse 8.5 GB plain file with a 60 MiB first line."""
import hashlib
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
import pager


def exercise():
    path = Path("large.txt")
    chunk = b"".join(f"{i:08} ".encode() + b"z" * 71 for i in range(1024))
    tail = b"\n" + b"".join(b"tail %d\n" % i for i in range(10000))
    with path.open("wb") as f:
        for _ in range(768):
            f.write(chunk)
        assert f.tell() == 60 * 2**20
        f.write(b"\n")
        f.seek(8_500_000_000 - len(tail))
        f.write(tail)
    assert path.stat().st_size == 8_500_000_000
    digest = hashlib.sha256()
    with pager.run("--paging=always", path, height=35, mono=True) as p:
        def capture(key=b""):
            frame = p.frame(key, 35)
            digest.update(repr(frame).encode())
            return frame

        first = capture()
        assert b"00000000" in first[1], first[1]
        for i in range(1, 31):
            assert f"{i:08}".encode() in capture(b"j")[1]
        for i in reversed(range(30)):
            back = capture(b"k")
            assert f"{i:08}".encode() in back[1]
        assert back == first
        end = capture(b"G")
        assert b"tail 9999" in end[34], end
        assert capture(b"g") == first
        p.finish()
    os.write(report, (digest.hexdigest() + "\n").encode())


if __name__ == "__main__":
    report = os.dup(1)
    pager.suite(exercise)
