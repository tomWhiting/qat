#!/bin/sh
# Exercise the installed panel classes with generated speech events and disposable storage.
set -eu
mode=${1:-}
cd "$(dirname "$0")/../kks-reader/desktop"
out="$PWD/../target/measure/kks-sidebars"
mkdir -p "$out"
set --
for src in *.swift; do
    if [ "$src" != Dictate.swift ]; then set -- "$@" "$src"; fi
done
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -warnings-as-errors -parse-as-library -whole-module-optimization \
    -module-cache-path "$out/modules" "$@" ../../research/kks-sidebars.swift -o "$out/SidebarTrial"
[ "$mode" != --compile-only ] || exit 0
state=$(mktemp -d "$out/state.XXXXXXXX")
XDG_STATE_HOME="$state" XDG_CONFIG_HOME="$state" KKS_DAILY_DIR="$state" "$out/SidebarTrial" -kks.glass.desktop NO
