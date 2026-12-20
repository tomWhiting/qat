#!/bin/sh
set -eu
umask 077
cd "$(dirname "$0")"
here=$PWD
cd ..
out="$(cd .. && cargo metadata --locked --offline --no-deps --format-version 1 | plutil -extract target_directory raw -o - -)/measure/shortcut-index"
mkdir -p "$out"
sed '/^@main$/d' Dictate.swift > "$out/Delegate.swift"
set --
for src in *.swift; do
    if [ "$src" != Dictate.swift ]; then set -- "$@" "$src"; fi
done
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors \
  -module-cache-path "$out/modules" "$@" "$out/Delegate.swift" "$here/Snapshot.swift" -o "$out/snapshot"
"$out/snapshot" > "$here/shortcuts.json"
