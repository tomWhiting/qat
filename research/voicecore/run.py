"""Run a disposable, offline Voicecore caller and check the resulting walk."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def run(source: Path, scratch: Path) -> None:
    here = Path(__file__).resolve().parent
    source = source.resolve(strict=True)
    shutil.copyfile(source / "Cargo.lock", scratch / "Cargo.lock")
    shutil.copyfile(here / "main.rs", scratch / "main.rs")
    (scratch / "Cargo.toml").write_text(f"""
cargo-features = ["profile-rustflags"]
[package]
name = "walkthrough-probe"
version = "0.0.0"
edition = "2024"
publish = false
[workspace]
[[bin]]
name = "walkthrough-probe"
path = "main.rs"
[dependencies]
voicecore = {{path = {json.dumps(str(source), ensure_ascii=False)}, default-features = false}}
tokio = {{version = "1", features = ["sync"]}}
serde_json = "1"
sha2 = "0.10"
[profile.dev.package.voicecore]
rustflags = ["-Zpolonius"]
""")
    # Use Voicecore's toolchain and Cargo environment. Give this external
    # consumer its own target and lock. Only the copy can be re-resolved.
    env = dict(os.environ, CARGO_TARGET_DIR=str(scratch / "target"))

    def cargo(*args: str) -> bytes:
        return subprocess.check_output(
            ["cargo", *args, "--manifest-path", scratch / "Cargo.toml", "--offline"],
            cwd=source, env=env, timeout=600,
        )

    host = subprocess.check_output(
        ["rustc", "--print", "host-tuple"], cwd=source, text=True
    ).strip()
    graph = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", host))
    ids = [p["id"] for p in graph["packages"] if p["name"] == "voicecore"]
    active = [n["features"] for n in graph["resolve"]["nodes"] if n["id"] in ids]
    if active != [[]]:
        raise RuntimeError(f"Unexpected Voicecore feature resolution {active}")
    lock = hashlib.sha256((scratch / "Cargo.lock").read_bytes()).hexdigest()
    print(f"Voicecore feature set empty, scratch lock sha256 {lock}", flush=True)
    cargo("build", "--locked", "-j1")
    cargo("clippy", "--locked", "-j1", "--no-deps")
    binary = scratch / "target/debug/walkthrough-probe"
    if subprocess.check_output([binary], timeout=30):
        raise RuntimeError("Unapproved draft escaped")
    result = subprocess.check_output([binary, "--approve-example"], timeout=30)
    check = ["node", here / "check.ts"]
    subprocess.run(check, input=result, check=True, timeout=15)
    for fault in ("different wording", "wrong cue"):
        changed = json.loads(result)
        if fault == "different wording":
            changed["digest"] = hashlib.sha256(b"marker. Marker!").hexdigest()
        else:
            changed["chunks"][1]["timings"][0]["estimated"] = True
        bad = subprocess.run(
            check, input=json.dumps(changed).encode(), capture_output=True, timeout=15,
        )
        if bad.returncode != 1 or bad.stdout or f"Error: {fault}".encode() not in bad.stderr:
            raise RuntimeError(f"Expected rejection of {fault}")
    print("Discard returned no content. Changed digest and timing provenance rejected.")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: python3 -IB research/voicecore/run.py VOICECORE")
    with tempfile.TemporaryDirectory(prefix="walkthrough-") as path:
        run(Path(sys.argv[1]), Path(path))
