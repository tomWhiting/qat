"""Measure Cargo invalidation for the qat executable in temporary git archives.

python3 -IB research/cargo_baseline.py 701495f --rounds 3 [--profile release]
Requires Python 3.12+, a trusted local commit and Cargo's cached sparse index.
Each round starts a new target directory. Restore and rebuild the base between
edits. Record wait4's high-water RSS for the Cargo invocation (not summed RSS).
"""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import tomllib


ROOT = Path(__file__).resolve().parents[1]
JOBS = 2
EDITS = {
    "comment": ("// The longest proper border", "// The longest proper prefix and suffix"),
    "private": ("        matched + 1\n", "        matched.saturating_add(1)\n"),
    "public": ("pub fn new(needle: &[u8]) -> io::Result<Self> {",
               "pub fn new(needle: impl AsRef<[u8]>) -> io::Result<Self> {\n"
               "        let needle = needle.as_ref();"),
}


def seed_index(root, home):
    # Cargo resolves dev-dependencies even for --bin. Copy metadata only.
    cache = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    index, = (cache / "registry/index").glob("index.crates.io-*")
    files = [Path("config.json")]
    for pkg in tomllib.loads((root / "Cargo.lock").read_text())["package"]:
        if "source" in pkg:
            name = pkg["name"].lower()
            prefix = (str(len(name)) if len(name) < 3 else "3/" + name[0]
                      if len(name) == 3 else name[:2] + "/" + name[2:4])
            files.append(Path(".cache") / prefix / name)
    for rel in files:
        dest = home / "registry/index" / index.name / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(index / rel, dest)
    return len(files) - 1


def digest(file):
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def measure(root, env, profile, case, search, base):
    command = ["cargo", "build", "--frozen", "--bin", "qat", "--message-format=json",
               "--jobs", str(JOBS), "--profile", profile]
    if case == "codegen":
        command += ["--config", f"profile.{profile}.codegen-units=2"]
    with tempfile.TemporaryFile() as report:
        start = time.monotonic_ns()
        with subprocess.Popen(command, cwd=root, env=env, stdout=report,
                              stderr=subprocess.DEVNULL) as child:
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
        elapsed = time.monotonic_ns() - start
        report.seek(0)
        events = [json.loads(line) for line in report]
    if child.returncode or not events or events[-1] != {"reason": "build-finished", "success": True}:
        raise RuntimeError(f"{case} build failed (exit {child.returncode})")
    units = {}
    for event in events:
        if event["reason"] != "compiler-artifact":
            continue
        target = event["target"]["name"]
        assert target not in units and Path(event["manifest_path"]).is_relative_to(root)
        units[target] = event["fresh"]
        if target == "qat":
            binary = Path(event["executable"])
    rebuilt = sorted(name for name, fresh in units.items() if not fresh)
    checksum = digest(binary)
    if case == "clean":
        assert len(rebuilt) == len(units) and {"qat", search} <= units.keys()
    else:
        assert units.keys() == base[0]
        if case == "noop":
            assert not rebuilt and checksum == base[1]
        elif case == "codegen":
            assert len(rebuilt) == len(units)
        else:
            assert {"qat", search} <= set(rebuilt), (case, rebuilt)
    # Keep smoke tests, output hashing and JSON parsing outside the timer.
    sample = b'{"test":42}\n\x00\xff'
    result = subprocess.run([binary], input=sample, capture_output=True, cwd=root, env=env)
    assert result.returncode == 0 and result.stdout == sample and not result.stderr
    record = dict(case=case, wall_ms=round(elapsed / 1e6, 3),
                  cpu_ms=round((usage.ru_utime + usage.ru_stime) * 1000, 3),
                  maxrss_kib=usage.ru_maxrss // (1024 if sys.platform == "darwin" else 1),
                  rebuilt=rebuilt, fresh=sum(units.values()), sha256=checksum,
                  size=binary.stat().st_size, same_as_base=base is not None and checksum == base[1])
    print(json.dumps(record), flush=True)
    return set(units), checksum


def trial(root, commit, profile, number):
    archive = subprocess.check_output(["git", "archive", commit], cwd=ROOT)
    with tarfile.open(fileobj=io.BytesIO(archive)) as tree:
        tree.extractall(root, filter="data")
    home = root.parent / "cargo"
    cached = seed_index(root, home)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("CARGO_", "RUST"))}
    env.update(CARGO_HOME=str(home), CARGO_TARGET_DIR=str(root.parent / "target"),
               CARGO_NET_OFFLINE="true", CARGO_BUILD_JOBS=str(JOBS))

    def version(program):
        return subprocess.check_output([program, "-V"], cwd=root, env=env, text=True).strip()

    print(json.dumps(dict(round=number, revision=commit, profile=profile, jobs=JOBS,
                          host=platform.platform(), rustc=version("rustc"), cargo=version("cargo"),
                          cached_packages=cached)), flush=True)
    source, = root.glob("**/crates/*-search/src/lib.rs")
    search = source.parents[1].name.replace("-", "_")
    original = source.read_text()
    base = measure(root, env, profile, "clean", search, None)
    measure(root, env, profile, "noop", search, base)
    cases = list(EDITS)
    if number % 2 == 0:
        cases.reverse()
    for case in cases:
        old, new = EDITS[case]
        assert original.count(old) == 1, case
        modified = original.replace(old, new)
        source.write_text(modified)
        assert original != source.read_text() == modified
        measure(root, env, profile, case, search, base)
        source.write_text(original)
        base = measure(root, env, profile, "restore", search, base)
    measure(root, env, profile, "codegen", search, base)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("revision", nargs="?", default="HEAD")
    parser.add_argument("--profile", choices=["dev", "release"], default="dev")
    parser.add_argument("--rounds", type=int, default=3)
    args = parser.parse_args()
    if not __debug__ or args.rounds < 1 or sys.platform not in ("linux", "darwin"):
        parser.error("requires assertions, positive repetitions and Linux or macOS")
    sha = subprocess.check_output(["git", "rev-parse", "--verify", "--end-of-options",
                                   args.revision + "^{commit}"], cwd=ROOT, text=True).strip()
    for i in range(1, args.rounds + 1):
        with tempfile.TemporaryDirectory() as work:
            trial(Path(work).resolve() / "src", sha, args.profile, i)
