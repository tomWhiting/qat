"""Measure the offline geometry kernel on macOS. Build the study first."""

import math
import re
import statistics
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "ops-bench/examples/atoms/bend"


def run(engine, count):
    args = (["core/target/release/timing"] if engine == "native"
            else ["node", "timing.mjs", engine])
    result = subprocess.run(
        ["/usr/bin/time", "-l", *args, str(count)], cwd=ROOT,
        capture_output=True, text=True, timeout=60, check=True,
    )
    rss = re.search(r"(\d+)\s+maximum resident set size", result.stderr)
    data = result.stdout.strip().split()
    if not rss or data[:3] != [engine, str(count), "median"]:
        raise ValueError((result.stdout, result.stderr))
    print(result.stdout.strip(), "peak bytes", rss[1], flush=True)
    return float(data[3]), float(data[6]), int(rss[1]) / (1024 ** 2), float(data[9])


def main():
    if sys.platform != "darwin":
        raise SystemExit("Requires macOS /usr/bin/time -l")
    for n in [1000, 10000]:
        engines = ["ts", "wasm", "native"]
        rows = {name: [] for name in engines}
        for order in [engines, engines[::-1], engines[1:] + engines[:1]]:
            for name in order:
                rows[name].append(run(name, n))
        expected = rows["ts"][0][3]
        for name, runs in rows.items():
            if not all(math.isfinite(row[3]) and math.isclose(row[3], expected, rel_tol=1e-12)
                       for row in runs):
                raise ValueError(f"{name} checksum mismatch")
            print(n, name, "median ms / p90 ms / peak RSS MiB",
                  *(f"{statistics.median(xs):.3f}" for xs in list(zip(*runs))[:3]),
                  "range ms", min(row[0] for row in runs), max(row[0] for row in runs))


if __name__ == "__main__":
    main()
