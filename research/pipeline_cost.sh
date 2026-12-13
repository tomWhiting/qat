#!/bin/sh
# R47. Run from the checkout root with a fresh output directory outside Git.
set -eu
out=${1:?supply a fresh directory}
mkdir "$out"
build() {
    rustc --edition 2024 -C opt-level=3 -C codegen-units=1 -C panic=abort -L "$out" "$@"
}
for part in json jq regex pipeline; do
    set --
    if [ "$part" = jq ]; then
        set -- --extern "lodestone_json=$out/liblodestone_json.rlib"
    fi
    build --crate-type rlib --crate-name "lodestone_$part" \
        "lodestone/crates/lodestone-$part/src/lib.rs" --out-dir "$out" "$@"
done
set --
for part in json jq regex pipeline; do
    set -- "$@" --extern "lodestone_$part=$out/liblodestone_$part.rlib"
done
build research/pipeline_cost.rs "$@" -o "$out/time"
build research/pipeline_cost.rs "$@" --cfg heap_peak -o "$out/heap"
"$out/heap"
"$out/time"
