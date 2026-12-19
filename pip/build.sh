#!/bin/sh
set -eu
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=14.0
cargo build --offline --locked --release
stage=target/stage-$$
app=$stage/Pip.app
mkdir -p "$app/Contents/MacOS"
cp App/Info.plist "$app/Contents/"
swiftc -swift-version 6 -O -parse-as-library -warnings-as-errors \
    -module-cache-path target/modules -import-objc-header Motion/Pip.h \
    App/*.swift Input/*.swift Appearance/*.swift target/release/libpip_motion.a \
    -o "$app/Contents/MacOS/Pip"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
# Leave a running test version intact until its replacement has been verified.
if [ -d target/Pip.app ]; then mv target/Pip.app "$stage/previous"; fi
if ! mv "$app" target/Pip.app; then
    if [ -d "$stage/previous" ]; then mv "$stage/previous" target/Pip.app; fi
    exit 1
fi
