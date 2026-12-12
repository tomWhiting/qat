#!/bin/sh
# Run from the workspace root with a scratch directory outside the tree.
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
src=lodestone/crates/lodestone-json/src
for file in lib.rs token.rs; do
    git show "b98a786:$src/$file" > "$work/$file"
done
rustc --edition=2024 -O --crate-name prior --crate-type rlib "$work/lib.rs" -o "$work/libprior.rlib"
rustc --edition=2024 -O --crate-name lodestone_json --crate-type rlib "$src/lib.rs" -o "$work/liblodestone_json.rlib"
rustc --edition=2024 -O --extern prior="$work/libprior.rlib" --extern lodestone_json="$work/liblodestone_json.rlib" research/json_select.rs -o "$work/select"
shasum -a 256 "$work/select"
"$work/select"
