#!/bin/sh
# Build mic-free field drivers and a separately launchable test editor.
set -eu
cd "$(dirname "$0")/../kks-reader/desktop"
out=../target/measure
app="$out/KKS AX Fixture.app"
mkdir -p "$app/Contents/MacOS"
export MACOSX_DEPLOYMENT_TARGET=14.0
swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O \
  -module-cache-path ../target/swift-modules FieldStream.swift Worker.swift GateOptions.swift EventPipe.swift \
  ../../research/dictation-field.swift -o "$out/FieldTrial"
swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O \
  -module-cache-path ../target/swift-modules FieldStream.swift Target.swift CursorInput.swift ClipboardPolicy.swift Selection.swift Worker.swift GateOptions.swift EventPipe.swift \
  ../../research/dictation-ax.swift -o "$out/AXTrial"
swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O \
  -module-cache-path ../target/swift-modules FieldStream.swift Target.swift CursorInput.swift ClipboardPolicy.swift Selection.swift \
  ../../research/dictation-rex.swift -o "$out/RexTrial"
cp "$out/AXTrial" "$app/Contents/MacOS/Fixture"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Fixture</string>
<key>CFBundleIdentifier</key><string>au.ablative.kks.axfixture</string>
<key>CFBundleName</key><string>KKS AX Fixture</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST
codesign -s - --force "$app"
