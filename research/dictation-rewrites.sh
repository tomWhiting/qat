#!/bin/sh
set -eu
cd "$(dirname "$0")/../kks-reader"
cargo build --release --locked --offline -j1 --bin kks-reader
app=target/measure/RewriteTrial.app/Contents
mkdir -p "$app/MacOS" "$app/Helpers" target/measure/rewrite-modules target/measure/kks-local
mkdir -p "$app/Resources/Transformations"
cp desktop/Transformations/*.md "$app/Resources/Transformations/"
cp target/release/kks-reader "$app/Helpers/"
printf '%s\n' '<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleExecutable</key><string>Trial</string><key>CFBundleIdentifier</key><string>au.ablative.kks.rewrite.trial</string><key>LSUIElement</key><true/></dict></plist>' > "$app/Info.plist"
set --
for file in desktop/*.swift; do
    if [ "$file" != "desktop/Dictate.swift" ]; then set -- "$@" "$file"; fi
done
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors \
    -module-cache-path target/measure/rewrite-modules "$@" ../research/dictation-rewrites.swift -o "$app/MacOS/Trial"
trial=$(mktemp -d "$PWD/target/measure/replay-XXXXXX")
env KKS_TRIAL_DIR="$trial" KKS_KOKO_CMD="$PWD/../research/dictation-rewrite-fixture.sh" \
    KKS_REWRITE_CMD="$PWD/../research/dictation-rewrite-fixture.sh" \
    TMPDIR="$PWD/target/measure/kks-local" KKS_MPV_ARGS=--ao=null "$app/MacOS/Trial"
