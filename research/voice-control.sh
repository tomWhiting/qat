#!/bin/sh
set -eu
cd "$(dirname "$0")/../kks-reader/desktop"
mkdir -p ../target/measure ../target/swift-modules
set --
for file in *.swift; do
    if [ "$file" != Dictate.swift ]; then set -- "$@" "$file"; fi
done
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors \
  -module-cache-path ../target/swift-modules "$@" ../../research/voice-control.swift -o ../target/measure/voice-control
cd ../..
node research/voice-native.mjs --controls
