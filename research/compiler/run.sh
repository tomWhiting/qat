#!/bin/sh
# Run from the checkout root. Keep every artifact outside Git.
set -eu
MODE=${MODE:-portable}
TEST_ONLY=${TEST_ONLY:-0}
out=${1:?supply a fresh directory}
mkdir "$out"
here=research/compiler
src=lodestone/crates
build() {
    rustc --edition=2024 -O -C codegen-units=1 -D warnings -L "$out" "$@"
}
mkdir "$out/json"
cp "$src/lodestone-json/src/"*.rs "$out/json/"
cat "$here/window.rs" >> "$out/json/value.rs"
build --crate-type rlib --crate-name lodestone_json "$out/json/lib.rs" --out-dir "$out"
# Expose only the lowering pass to the private instruction format.
cp "$src/lodestone-jq/src/"*.rs "$here/lower.rs" "$out/"
printf '\nmod lower;\npub use lower::Plan;\n' >> "$out/lib.rs"
set -- --extern "lodestone_json=$out/liblodestone_json.rlib"
build --crate-type rlib --crate-name lodestone_jq "$out/lib.rs" "$@" --out-dir "$out"
# Same interpreter, enough capacity for just this instruction count.
sed 's/MAX_OPS: usize = 64;/MAX_OPS: usize = 4;/' "$out/lib.rs" > "$out/small.rs"
build --crate-type rlib --crate-name small "$out/small.rs" "$@" --out-dir "$out"
set -- "$@" --extern "small=$out/libsmall.rlib" --extern "lodestone_jq=$out/liblodestone_jq.rlib"
case "$(uname -sm)/$MODE" in
    "Darwin arm64/native"|"Linux aarch64/native")
        cc -c -O2 -Wall -Wextra -Werror "$here/native.c" -o "$out/native.o"
        cc -c "$here/stencil.S" -o "$out/stencil.o"
        cc -c "$here/element.S" -o "$out/element.o"
        set -- "$@" --cfg native -C "link-arg=$out/element.o" -C "link-arg=$out/native.o" -C "link-arg=$out/stencil.o" ;;
    */portable) ;;
    *) echo 'Use MODE=portable or MODE=native (AArch64 macOS or Linux)' >&2; exit 2 ;;
esac
tests() {
    if [ "$MODE" = native ]; then
        cc -c -O2 -Wall -Wextra -Werror "$here/bounds.c" -o "$out/bounds.o"
        set -- "$@" -C "link-arg=$out/bounds.o"
    fi
    build --test "$here/main.rs" "$@" -o "$out/check"
}
tests "$@"
"$out/check" --test-threads=1
if [ "$TEST_ONLY" = 1 ]; then exit 0; fi
build "$here/main.rs" "$@" -o "$out/time"
build "$here/main.rs" "$@" --cfg heap_peak -o "$out/heap"
"$out/heap"
"$out/time"
