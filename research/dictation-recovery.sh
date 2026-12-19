#!/bin/sh
# Feed synthetic helper events to the foreground delegate, without a worker,
# microphone, active field, clipboard or a connection to Voicecore.
set -eu
cd "$(dirname "$0")/../kks-reader"
dir=target/measure/recovery
mkdir -p "$dir"
set --
for file in desktop/*.swift; do
    if [ "$file" != desktop/Dictate.swift ]; then set -- "$@" "$file"; fi
done
# Same-file extension to drive the private callbacks. No test entry in the app.
sed '/^@main$/d' desktop/Dictate.swift > "$dir/Trial.swift"
cat >> "$dir/Trial.swift" <<'SWIFT'

@main @MainActor
struct Trial {
    static func main() {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.accessory)
        let delegate = Dictate()
        withExtendedLifetime(delegate) { delegate.exercise() }
    }
}

extension Dictate {
    func exercise() {
        let long = "Meet at the station and bring the blue folder."
        let raw = "meet at the station and bring the blue folder"
        let short = "Meet at the station"
        func start() {
            closeEditor()
            phase = .listening
            capture = VoiceHistory(minutes: 15, rolling: false)
            openEditor(Take(source: "Fixture"), floating: true)
            editor!.beginSpeech()
        }
        func event(_ kind: String, _ words: String, _ raw: String = "") {
            receive(Reading(kind: kind, text: words, original: raw, level: 0))
        }
        start()
        event("draft", long, raw)
        event("retry", "")
        event("draft", short, short)
        guard text == long else {
            print("Replay replaced visible words before catching up")
            exit(1)
        }
        event("error", "Missing or ambiguous selected transcript")
        guard editor?.panel?.visible == true, let first = store.takes.first,
              first.text == long, first.original == raw, first.interrupted,
              first.versions.map(\.text) == [long,short] else { exit(1) }
        start()
        event("draft", long, raw)
        event("draft", "")
        event("error", "connection closed")
        precondition(store.takes.first?.text == long && store.takes.first?.versions.count == 1)
        start()
        event("draft", long, raw)
        phase = .finishing
        event("final", short, short)
        precondition(store.takes.first?.text == short && store.takes.first?.versions.last?.text == raw)
        start()
        event("draft", short, short)
        phase = .finishing
        event("final", long, raw)
        precondition(store.takes.first?.text == long && store.takes.first?.versions.count == 1)
        start()
        event("error", "no connection")
        precondition(store.takes.first?.text.isEmpty == true)
        start()
        event("draft", long, raw)
        event("retry", "")
        event("draft", short, short)
        event("draft", long + " Next.", raw + " next")
        precondition(text == long + " Next.")
        phase = .finishing
        event("final", short, short)
        precondition(store.takes.first?.text == short)
        precondition(store.takes.first?.versions.map(\.text) == [short, raw, raw + " next"])
        closeEditor()
        print("Recovery passed: interrupted preview, last update, raw words, blank update, shorter final, normal final, empty failure and replay.")
    }
}
SWIFT
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors \
    -module-cache-path "$dir/modules" "$@" "$dir/Trial.swift" -o "$dir/trial"
state=$(mktemp -d "$PWD/$dir/store-XXXXXX")
result=$(env XDG_STATE_HOME="$state" "$dir/trial")
printf '%s\n' "$result"
case "$result" in *"Recovery passed:"*) ;; *) exit 1 ;; esac
