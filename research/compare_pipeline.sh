#!/bin/sh
# Rebuild the original caller and the checkout with identical probes.
set -eu
work=${1:?supply a fresh absolute directory outside Git}
case "$work" in /*) ;; *) echo 'absolute path required' >&2; exit 2;; esac
mkdir "$work"
base="$work/base"
mkdir -p "$base/research/matcher"
git archive 84b2b1d examples/pipeline lodestone/crates > "$work/base.tar"
tar -xf "$work/base.tar" -C "$base"
cp research/pipeline_cost.rs research/pipeline_cost.sh "$base/research/"
cp research/matcher/heap.rs "$base/research/matcher/"
# The benchmark needs direct access to the two example stages.
host="$base/examples/pipeline/host.rs"
sed -e '/^struct Select</s/^struct \(.*\)(&/pub(super) struct \1(pub(super) \&/' \
    -e '/^struct Matches</s/^struct \(.*\)(&/pub(super) struct \1(pub(super) \&/' \
    -e '/^struct Search</s/^struct /pub(super) struct /' "$host" > "$work/host.rs"
mv "$work/host.rs" "$host"
(cd "$base" && sh research/pipeline_cost.sh "$work/fresh" > "$work/fresh.log")
sh research/pipeline_cost.sh "$work/reuse" > "$work/reuse.log"
for round in 0 1 2 3; do
    case "$round" in 0|2) order='fresh reuse';; *) order='reuse fresh';; esac
    for variant in $order; do
        "$work/$variant/time" > "$work/$variant/$round.txt"
    done
done
python3 - "$work" <<'PY'
from collections import defaultdict
from pathlib import Path
from statistics import median
import sys

root = Path(sys.argv[1])
times = defaultdict(list)
sizes = {}
for build in ("fresh", "reuse"):
    for row in (root / (build + ".log")).read_text().splitlines():
        fields = row.split()
        if len(fields) == 6 and fields[0] != "#":
            sizes[tuple(fields[:3]) + (build,)] = tuple(map(int, fields[3:]))
    for trial in range(4):
        for row in (root / build / f"{trial}.txt").read_text().splitlines():
            if not row.startswith("#"):
                case, goal, grant, _, ns = row.split()
                times[case, goal, grant, build].append(int(ns))
assert len(times) == 36 and sizes.keys() == times.keys()
print("case demand grant build calls requested peak  min/median/max ns")
for key, samples in times.items():
    assert len(samples) == 36
    case, goal, grant, build = key
    assert sizes[key] == sizes[case, goal, "0", build]
    print(*key, *sizes[key], f"{min(samples)}/{median(samples):.1f}/{max(samples)}")
PY
