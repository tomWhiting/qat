"""Build and exercise the station and its isolated storage without joining a live network."""

import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
MODULE = "github.com/ablative-io/liminal/sdks/liminal-go"


def station(work, mono):
    # Resolve the local SDK even when the monorepo has a different directory name.
    build = work / "go"
    build.mkdir()
    for source in [*HERE.glob("*.go"), HERE / "go.mod"]:
        shutil.copyfile(source, build / source.name)
    sdk = mono / "stack/liminal/sdks/liminal-go"
    env = dict(os.environ, GOWORK="off", GOPROXY="off", GOTOOLCHAIN="local",
               GOCACHE=str(work / "cache"), GOMAXPROCS="2")

    def go(*args):
        subprocess.run(["go", *args], cwd=build, env=env, check=True, timeout=180)

    go("mod", "edit", "-replace", f"{MODULE}={sdk}")
    go("test", "-p", "1", "./...")
    go("vet", "./...")
    go("build", "-p", "1", "-o", work / "station", ".")
    return work / "station"


def trial(work, mono, recording):
    binary = station(work, mono)
    examples = work / "cargo/debug/examples"
    for crate, names in [("ops-bench", ["catalog", "claims"]), ("qat", ["pipeline"])]:
        args = [arg for name in names for arg in ("--example", name)]
        subprocess.run(["cargo", "build", "--locked", "--offline", "-j1", "-p", crate,
                        "--target-dir", work / "cargo", *args], cwd=ROOT, check=True, timeout=180)
    subprocess.run([sys.executable, "-IB", HERE.parent / "haematite/trial.py", mono,
                    work / "storage", examples / "claims", "--lint", "--catalog", examples / "catalog"],
                   cwd=ROOT, check=True, timeout=600)
    helpers = work / "storage/target/debug"
    source = subprocess.check_output([examples / "catalog"], cwd=ROOT, timeout=30)
    store = [helpers / "bench-catalog", work / "public"]
    receipt = subprocess.check_output([*store, "import"], input=source, timeout=30)
    if not re.fullmatch(rb"[a-f0-9]{64}\n", receipt):
        raise RuntimeError("expected one committed root")
    pin = receipt.decode("ascii").strip()
    recovered = subprocess.check_output([*store, "export", pin], timeout=30)
    if recovered != source:
        raise RuntimeError("pinned public accounts changed in storage")
    export = work / "accounts"
    export.write_bytes(recovered)
    extended = ["--history-reader", helpers / "bench-b3", "--focus-reader", helpers / "bench-focus",
                "--parallel"]
    if recording:
        extended.extend(["--trace", recording])
    for flags in [[], extended]:
        subprocess.run([sys.executable, "-IB", HERE / "check.py", binary, export,
                        "--pipeline", "--lodestone", examples / "pipeline", *flags],
                       cwd=ROOT, check=True, timeout=120)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mono", type=Path)
    parser.add_argument("recording", nargs="?", help="optional new file for verified public reads")
    args = parser.parse_args()
    mono = args.mono.resolve(strict=True)
    if not shutil.which("liminal"):
        parser.error("the liminal exchange CLI is required")
    with tempfile.TemporaryDirectory(prefix="qat-station-") as temp:
        trial(Path(temp).resolve(), mono, Path(args.recording).absolute() if args.recording else None)


if __name__ == "__main__":
    main()
