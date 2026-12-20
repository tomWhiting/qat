#!/bin/sh
# Synthetic speech and quiet through the release detectors. No mic or service.
set -eu
cd "$(dirname "$0")/../kks-reader"
app="${1:-$HOME/Applications/KKS Dictate.app}"
out=$(cargo metadata --locked --offline --no-deps --format-version 1 | plutil -extract target_directory raw -o - -)
mkdir -p "$out/measure"
swiftc -swift-version 6 -parse-as-library -warnings-as-errors -module-cache-path "$out/desktop-swift-modules" \
    desktop/GateOptions.swift ../research/dictation-speech.swift -o "$out/measure/speech-settings"
KKS_GATE=$("$out/measure/speech-settings" "$app")
KKS_GARDEN_WAV="$out/measure/garden.wav"
export KKS_GATE KKS_GARDEN_WAV ORT_DISABLE_TELEMETRY=1 MallocLargeCache=0
say -v Samantha -o "$KKS_GARDEN_WAV" --file-format=WAVE --data-format=LEI16@16000 \
    'The yellow bicycle is waiting by the garden gate. Please bring the blue umbrella when you walk to the station.'
cd recent
cargo test --release --offline --locked -j1 --features mouth-client --bin kks-recent \
    desktop::gate::tests -- --include-ignored --nocapture
