#!/bin/sh
# From the same checkout as the desktop app, using only generated content.
set -eu
cd "$(dirname "$0")/../kks-reader"
cargo build --release --locked --offline -j1 --bin kks-reader
mkdir -p target/measure/kks-local target/swift-modules
cd desktop
app="../target/measure/WorkspaceTrial.app/Contents"
mkdir -p "$app/MacOS" "$app/Helpers" ../target/measure/workspace
mkdir -p "$app/Resources/Transformations"
cp Transformations/*.md "$app/Resources/Transformations/"
cp ../target/release/kks-reader "$app/Helpers/"
printf '%s\n' '<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleExecutable</key><string>Trial</string><key>CFBundleIdentifier</key><string>au.ablative.kks.workspace.trial</string><key>LSUIElement</key><true/></dict></plist>' > "$app/Info.plist"
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O -module-cache-path ../target/swift-modules \
    Take.swift TransformationSettings.swift TakePresets.swift Transformations.swift Contexts.swift ClipboardPolicy.swift Worker.swift EventPipe.swift VoiceHistory.swift OverlayInk.swift Workspace.swift WorkspacePanel.swift Glass.swift LiveGlass.swift Selection.swift ReaderMarkdown.swift Mermaid.swift ShelfReader.swift Target.swift HotKeys.swift \
    FieldStream.swift LiminalWidgets.swift TakeAttachments.swift ../../research/context-workspace.swift -o "$app/MacOS/Trial"
cd ..
calls="$PWD/target/measure/rewrite-calls-$$.log"
: > "$calls"
env KKS_TRIAL_CALLS="$calls" XDG_CONFIG_HOME="$PWD/target/measure/workspace" \
    XDG_STATE_HOME="$PWD/target/measure/workspace" \
    KKS_DAILY_DIR="$PWD/target/measure/workspace" \
    KKS_REWRITE_CMD="$PWD/../research/context-rewrite.sh" \
    TMPDIR="$PWD/target/measure/kks-local" KKS_MPV_ARGS=--ao=null \
    ./target/measure/WorkspaceTrial.app/Contents/MacOS/Trial
