#!/bin/sh
set -eu
cd "$(dirname "$0")"
name=playback
flags=
define=
if [ "${1:-}" = lines ]; then
    name=lines
    flags=--features=lines
    define=-DLINES
fi
cargo build --offline --locked --release $flags
cargo build --offline --locked --release --target wasm32-unknown-unknown $flags
clang -Wall -Wextra -Werror ../../web/atlas.c -framework CoreText -framework CoreGraphics -framework CoreFoundation -o target/atlas
target/atlas >target/font.bin
node pack.mjs "$name"
clang -Wall -Wextra -Werror -O2 -fobjc-arc $define native.m target/release/libplayback.a -framework AppKit -framework QuartzCore -framework Metal -framework MetalKit -o "target/$name"
