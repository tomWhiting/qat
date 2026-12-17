#!/bin/sh
set -eu
cd "$(dirname "$0")"
chrome=${1:?give the absolute path to Chrome}
for dir in . ../v ../page
do
  (
    cd "$dir"
    cargo test --offline --locked
    if [ -x ./build.sh ]; then
      ./build.sh
      node check.mjs "$chrome"
    fi
  )
done
cargo run --release --locked --offline --example pressure
cd ../page
node cadence.mjs "$chrome" 1440 900 2 1 within hash >target/within.screen
if [ "${2:-}" = gpu ]; then
  node cadence.mjs "$chrome" 1440 900 2 1 gpu hash >target/gpu.screen
  cmp target/within.screen target/gpu.screen
fi
for n in 1 10
do
  node cadence.mjs "$chrome" 1440 900 2 "$n" within
  if [ "${2:-}" = gpu ]; then
    node cadence.mjs "$chrome" 1440 900 2 "$n" gpu
  fi
done
