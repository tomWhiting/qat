"""R23. Measure uninstrumented startup separately from allocation traces.

python3 -IB research/residency.py BEFORE_SOURCE CURRENT_SOURCE
Each source root needs a locked release binary at target/release/qat.
Run on macOS with ordinary terminal access. Build probes only in fresh copies.
"""
from collections import defaultdict
import ctypes
import hashlib
import json
import os
from pathlib import Path
import shutil
from statistics import median
import struct
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from interactive import pager, processes

HEIGHT = 35
RELEASE = Path("target/release/qat")


def instrument(root, dest):
    for name in (".cargo", "src", "crates"):
        shutil.copytree(root / name, dest / name)
    for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml"):
        shutil.copyfile(root / name, dest / name)
    modules = dest / "crates/qat-terminal/src"
    with (modules / "lib.rs").open("a") as out:
        print("\nmod allocations;", file=out)
    shutil.copyfile(HERE / "allocations.rs", modules / "allocations.rs")
    (modules / "matcher").mkdir()
    shutil.copyfile(HERE / "matcher/heap.rs", modules / "matcher/heap.rs")
    owner = modules / "owner.rs"
    text = owner.read_text()
    for role, point in [("owner", "socket.write_all(&key)?;"),
                        ("renderer", "self.received_key = true;")]:
        assert text.count(point) == 1
        text = text.replace(point, f'super::allocations::sample("{role}", key[0]); {point}')
    owner.write_text(text)
    subprocess.run(["cargo", "build", "--release", "--locked", "--target-dir", "target"],
                   cwd=dest, check=True)
    return dest / RELEASE


def row(n):
    return b"fn row_%05d() { let x = 42; }" % n


def footprint(lib, pair):
    # rusage_info_v4, sys/resource.h. Per-process high water marks can
    # occur at different times. Keep both separate in the raw trace.
    peaks = []
    for pid in pair:
        buf = ctypes.create_string_buffer(512)
        if lib.proc_pid_rusage(pid, 4, buf):
            raise OSError(ctypes.get_errno(), "proc_pid_rusage")
        fields = struct.unpack_from("16x35Q", buf)
        assert fields[28] >= fields[7] > 0
        peaks.append(fields[28])
    return peaks


def source_frame(trial, first, key=b""):
    frame = trial.frame(key, HEIGHT, b"  line %d" % first)
    assert len(frame) == HEIGHT - 1
    for i, content in frame.items():
        assert b"38;2;" in content and pager.CSI.sub(b"", content) == row(first + i - 1)
    return frame


def launch(lib, path):
    start = time.monotonic_ns()
    with pager.run("--no-config", path, height=HEIGHT) as trial:
        frame = source_frame(trial, 1)
        elapsed = (time.monotonic_ns() - start) / 1e6
        pair = processes(lib, trial)
        first = footprint(lib, pair)
        for _ in range(3):
            source_frame(trial, 35, b" ")
            assert source_frame(trial, 1, b"b") == frame
        last = footprint(lib, pair)
        trial.finish()
    return dict(first_ms=elapsed, open_peaks=first, page_peaks=last)


def allocations(path, table):
    args = ["--table=csv"] if table else []
    groups = []
    with pager.run("--no-config", *args, path, height=HEIGHT) as trial:
        if table:
            def cell(key, column):
                marker = b"row 1 col %d  bytes " % column
                frame = trial.frame(key, HEIGHT, marker)
                assert frame[1].count(b"\x1b[7m") == frame[1].count(b"\x1b[27m") == 1
                selected = frame[1].split(b"\x1b[7m")[1].split(b"\x1b[27m")[0]
                styled = "│".encode() in frame[1]
                separator, width = (" │ ".encode(), 24) if styled else (b"|", 19)
                assert selected == (b"col%d" % column).ljust(width), frame[1]
                for i, text in frame.items():
                    if styled and i == 2:
                        assert pager.CSI.sub(b"", text).decode() == "─┼─".join(["─" * width] * 3)
                    else:
                        assert pager.CSI.sub(b"", text).split(separator) == [
                            name.ljust(width) for name in (b"col1", b"col2", b"col3")]
            cell(b"", 1)
            for _ in range(16):
                cell(b"l", 2)
                cell(b"h", 1)
            groups.append(("columns", b"lh" * 16))
        else:
            initial = source_frame(trial, 1)
            for _ in range(16):
                source_frame(trial, 2, b"j")
                assert source_frame(trial, 1, b"k") == initial
            groups.append(("rows", b"jk" * 16))
            for _ in range(16):
                source_frame(trial, 35, b" ")
                assert source_frame(trial, 1, b"b") == initial
            groups.append(("pages", b" b" * 16))
            for _ in range(8):
                frame = trial.frame(b"n", HEIGHT, b"  line 1")
                assert pager.CSI.sub(b"", frame[1]).strip() == b"1 " + row(1)
                assert source_frame(trial, 1, b"n") == initial
            groups.append(("gutter", b"nn" * 8))
            trial.frame(b"/", HEIGHT, b"/ ")
            for i, key in enumerate(b"row", 1):
                frame = trial.frame(bytes([key]), HEIGHT, b"/ " + b"row"[:i] + b"  ^N next")
                assert b"\x1b[7m" in frame[1] and pager.CSI.sub(b"", frame[1]) == row(1)
            groups += [("prompt", b"/"), ("first_byte", b"r"), ("extension", b"ow")]
        trial.finish(b"\x1bq" if not table else b"q")
    expected = b"".join(data for _, data in groups) + (b"q" if table else b"\x1bq")
    for role in ("owner", "renderer"):
        log = Path(role)
        samples = list(struct.iter_unpack("<BQQQ", log.read_bytes()))
        assert bytes(r[0] for r in samples) == expected
        log.unlink()
        out = {}
        at = 0
        for group, keys in groups:
            _, calls, size, live = samples[at]
            at += len(keys)
            _, end_calls, end_size, end_live = samples[at]
            out[group] = dict(keys=len(keys), calls=end_calls-calls,
                              requested=end_size-size, change=end_live-live)
        if role == "renderer" and not table:
            assert out["first_byte"]["requested"] > 0, "missing positive control"
        emit(role=role, fixture=path.name, groups=out)


def exercise():
    lib = ctypes.CDLL(None, use_errno=True)
    paths = []
    for size in (32768, 4 << 30):
        path = Path(f"{size}.rs")
        with path.open("wb") as out:
            for n in range(1, 513):
                out.write(row(n) + b"\n")
            out.truncate(size)
        paths.append(path)
    csv = Path("rows.csv")
    csv.write_bytes(b"col1,col2,col3\n" * 128)
    results = defaultdict(list)
    for r in range(12):
        for path in paths:
            for i in ([0, 1] if r % 2 == 0 else [1, 0]):
                pager.binary = str(binaries[i])
                sample = launch(lib, path)
                emit(binary=i, run=r, fixture=path.name, **sample)
                results[i, path.name].append(sample)
    for (i, name), samples in results.items():
        emit(binary=i, fixture=name, p50=median(x["first_ms"] for x in samples),
             maximum=max(x["first_ms"] for x in samples),
             peak_sums={k: median(sum(x[k]) for x in samples)
                        for k in ("open_peaks", "page_peaks")})
    for i, probe in enumerate(probes):
        emit(probe=i)
        pager.binary = str(probe)
        allocations(paths[0], False)
        if i == 1:
            allocations(csv, True)


def emit(**data):
    print(json.dumps(data), file=report, flush=True)


if __name__ == "__main__":
    if sys.platform != "darwin" or not __debug__ or len(sys.argv) != 3:
        raise SystemExit(__doc__)
    pager.ensure_nonleader()
    roots = [Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
    binaries = [root / RELEASE for root in roots]
    with tempfile.TemporaryDirectory() as temp, os.fdopen(os.dup(1), "w") as report:
        emit(binaries=[hashlib.sha256(p.read_bytes()).hexdigest() for p in binaries])
        probes = [instrument(root, Path(temp) / str(i)) for i, root in enumerate(roots)]
        sys.argv[1:] = [str(binaries[0]), "--require-device"]
        pager.suite(exercise)
