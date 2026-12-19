#!/bin/sh
set -eu
cd "$(dirname "$0")"
dest="../target/KKS Dictate.app"
app="../target/stage-$$/KKS Dictate.app"
(cd ../recent && cargo build --locked --offline --release -j1 --features mouth-client --bin kks-recent --bin kks-voice-reader)
(cd .. && cargo build --locked --offline --release -j1 --bin kks-reader)
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers"
(cd liminal && GOPROXY=off go build -mod=readonly -o "../$app/Contents/Helpers/kks-widget" .)
mkdir -p "$app/Contents/Resources/Transformations"
cp Transformations/*.md "$app/Contents/Resources/Transformations/"
cp Info.plist "$app/Contents/"
cp ../recent/target/release/kks-recent ../recent/target/release/kks-voice-reader "$app/Contents/Helpers/"
cp ../target/release/kks-reader "$app/Contents/Helpers/"
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O \
  -module-cache-path ../target/swift-modules ./*.swift -o "$app/Contents/MacOS/Dictate"
codesign --force --sign - "$app/Contents/Helpers/kks-recent"
codesign --force --sign - "$app/Contents/Helpers/kks-voice-reader"
codesign --force --sign - "$app/Contents/Helpers/kks-reader"
codesign --force --sign - "$app/Contents/Helpers/kks-widget"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
# Never overwrite a mapped executable or leave the live bundle half signed.
previous="../target/stage-$$/previous"
if [ -d "$dest" ]; then mv "$dest" "$previous"; fi
if ! mv "$app" "$dest"; then
  if [ -d "$previous" ]; then mv "$previous" "$dest"; fi
  exit 1
fi
