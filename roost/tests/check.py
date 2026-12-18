"""Run the local release fixtures without inheriting provider settings or credentials."""
import json
import os
from pathlib import Path
import subprocess
import sys


def main():
    root = Path(__file__).resolve().parents[1]
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--offline", "--locked", "--format-version", "1", "--no-deps"],
        cwd=root,
    )
    release = Path(json.loads(metadata)["target_directory"]) / "release"
    binary = (release / "roost").resolve(strict=True)
    # Private projects live here even when Cargo's configured output is elsewhere.
    (root / "target").mkdir(exist_ok=True)
    env = dict(PATH=os.path.dirname(sys.executable) + os.pathsep + os.defpath,
               ROOST_TEST_BINARY=str(binary))

    def run(script, *args):
        subprocess.run([sys.executable, "-IB", root / "tests" / script, *args],
                       cwd=root, env=env, check=True)

    run("claude_stream.py", "--check", release / "roost-claude")
    run("protocol.py", binary)
    run("lyx.py")
    run("smoke.py")


if __name__ == "__main__":
    main()
