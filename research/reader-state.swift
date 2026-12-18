// Deterministic interleavings without a microphone, desktop or real library.
import Foundation

@main @MainActor
struct ReaderState {
    static func main() async throws {
        let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
            .appendingPathComponent("../target/measure/library-" + UUID().uuidString)
        var failed = 0
        func check(_ ok: Bool, _ name: String) {
            print(ok ? "PASS" : "FAIL", name)
            if !ok { failed += 1 }
        }

        func load(_ root: URL = root) async throws -> Contexts {
            let view = Contexts(root: root)
            view.load()
            for _ in 0..<200 where !view.ready { try await Task.sleep(for: .milliseconds(10)) }
            guard view.ready else { throw WorkspaceError("Library did not open") }
            return view
        }
        let library = try await load()
        var issues = [String]()
        library.problem = { issues.append($0) }
        let a = Material("Remove while saving", from: "Trial")
        let b = Material("Annotate while saving", from: "Trial")
        let c = Material("Control", from: "Trial")
        for item in [a, b, c] { library.add(item) }
        // No suspension between requests. The first write cannot have
        // completed on the main actor before the removal.
        library.keepOnRead(a)
        library.remove(a)
        library.keepOnRead(c)
        for _ in 0..<200 where library.saved.first?.id != c.id { try await Task.sleep(for: .milliseconds(10)) }
        let afterRemoval = try await load()
        check(afterRemoval.find(c.id) != nil, "a second read survives reopening")
        check(afterRemoval.find(a.id) == nil, "removal during auto-keep survives reopening")
        library.keepOnRead(b)
        var annotated = b
        annotated.annotations.append(Annotation(id: UUID(), passage: nil, body: "Check the route", target: c.id))
        var acknowledged = false
        library.save([c, annotated]) { acknowledged = true }
        for _ in 0..<200 where !acknowledged && issues.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
        let afterNote = try await load()
        check(acknowledged && afterNote.find(b.id)?.annotations.first?.target == c.id,
              "note and link survive concurrent auto-keep")
        check(issues.isEmpty, "no busy error during normal overlapping actions")

        var drained = false
        library.remove(c)
        library.whenDrained { drained = $0 }
        check(!drained, "quit waits for the in-flight removal")
        for _ in 0..<200 where !drained { try await Task.sleep(for: .milliseconds(10)) }
        let afterQuit = try await load()
        check(drained && afterQuit.find(c.id) == nil &&
              afterQuit.find(b.id)?.annotations.first?.body == "Check the route" &&
              afterQuit.find(b.id)?.annotations.first?.target == nil,
              "quit callback sees durable deletion and retained note")
        // Queue an update with an old snapshot of a link immediately behind deletion.
        let later = Material("Remove linked item", from: "Trial")
        library.add(later)
        var linked = afterQuit.find(b.id)!
        linked.annotations.append(Annotation(id: UUID(), passage: nil, body: "Keep this", target: later.id))
        var linkedSaved = false
        library.save([later, linked]) { linkedSaved = true }
        for _ in 0..<200 where !linkedSaved { try await Task.sleep(for: .milliseconds(10)) }
        var staleSaved = false
        library.remove(later)
        library.save([linked]) { staleSaved = true }
        for _ in 0..<200 where library.hasPendingWrites { try await Task.sleep(for: .milliseconds(10)) }
        let afterConflict = try await load()
        let kept = afterConflict.find(b.id)?.annotations.last
        check(linkedSaved && !staleSaved && issues.count == 1 && afterConflict.find(later.id) == nil &&
              kept?.body == "Keep this" && kept?.target == nil, "delayed update cannot restore a deleted link")
        // Hold a write on the main actor, enqueue exactly the supported
        // number of edits, then attempt one more before yielding.
        let queue = try await load(root.appendingPathComponent("queue"))
        let batch = (0..<18).map { Material("Item " + String($0), from: "Trial") }
        var rejected = 0
        queue.problem = { _ in rejected += 1 }
        for item in batch { queue.add(item) }
        queue.keepOnRead(batch[0])
        queue.keepOnRead(batch[17])
        for item in batch.dropFirst() { queue.remove(item) }
        var timedOutReply = false
        queue.whenDrained { _ in timedOutReply = true }
        queue.cancelDrainNotification()
        for _ in 0..<200 where queue.hasPendingWrites { try await Task.sleep(for: .milliseconds(10)) }
        check(!queue.hasPendingWrites && queue.recent.isEmpty &&
              queue.saved.map(\.id) == [batch[17].id, batch[0].id] && rejected == 1,
              "rejected removal cannot cancel a previously accepted save")
        check(!timedOutReply, "no second termination reply after timeout cancellation")
        let bad = try await load(root.appendingPathComponent("broken"))
        try FileManager.default.createDirectory(at: bad.root.appendingPathComponent("library.json"),
                                                withIntermediateDirectories: true)
        var permitted: Bool?
        var notified = false
        bad.problem = { _ in notified = true }
        bad.add(a)
        bad.keepOnRead(a)
        bad.whenDrained { permitted = $0 }
        for _ in 0..<200 where permitted == nil { try await Task.sleep(for: .milliseconds(10)) }
        check(permitted == false && notified && bad.find(a.id) != nil, "failed save cancels quit and retains the item")
        let h = VoiceHistory(minutes: 1, rolling: true)
        let pcm = Data(repeating: 2, count: 6400)
        try h.accept(Reading(kind: "pcm", text: pcm.base64EncodedString(), original: "", level: 0))
        func signal(_ channel: String, _ json: String, base: Int = 0) throws {
            try h.accept(Reading(kind: "signal", text: json, original: channel, level: base))
        }
        try signal("words", #"{"start":0,"end":1600,"data":[{"start":5,"end":500,"text":"Ride","estimated":true}]}"#)
        try signal("words", #"{"start":0,"end":1600,"data":[{"start":6,"end":620,"text":"Ride","estimated":false}]}"#)
        try h.accept(Reading(kind: "segment", text: "Ride", original: "Ride", level: 1600))
        let first = h.clip(0..<1600)!
        check(first.marks.filter { $0.channel == "words" }.map(\.start) == [6], "corrected word offset")
        check(first.marks.allSatisfy { $0.channel != "timing" }, "correction retires the old estimate")
        try h.accept(Reading(kind: "model", text: "Synthetic", original: "", level: 1600))
        try signal("words", #"{"start":0,"end":800,"data":[{"start":0,"end":650,"text":"Old","estimated":true}]}"#, base: 1600)
        try signal("emotions", #"{"start":0,"end":800,"summary":"tentative"}"#, base: 1600)
        try h.accept(Reading(kind: "retry", text: "", original: "", level: 1600))
        try h.accept(Reading(kind: "model", text: "Replacement", original: "", level: 1600))
        try h.accept(Reading(kind: "segment", text: "New", original: "New", level: 3200))
        let both = h.clip(0..<3200)!
        check(both.raw == "Ride New" && both.samples == pcm, "retry preserves settled text and samples")
        check(both.marks.map(\.label) == ["Ride"], "failed attempt contributes no measurements after retry")
        try signal("speakers", #"{"start":0,"end":1600,"data":[{"start":0,"end":1600,"labels":[{"start":0,"end":50,"speaker":{"cluster":-1}},{"start":50,"end":60,"speaker":{"cluster":0}}]}]}"#, base: 1600)
        try signal("turns", #"{"start":0,"end":1600,"data":{"turns":[{"start":0,"end":50,"speaker":{"cluster":-1}},{"start":2,"end":50,"speaker":{"cluster":9223372036854775807}}]}}"#, base: 1600)
        check(h.clip(1600..<3200)!.marks.map(\.label) == ["Speaker 1 · from 0s"], "invalid speaker clusters are skipped")
        let badMark = VoiceMark(start: Int.min, end: 2, channel: "words", label: "broken")
        let stored = VoiceClip(start: 0, end: 1600, raw: first.raw, marks: first.marks + [badMark], samples: Data())
        let restored = VoiceHistory(restoring: stored)
        check(restored?.clip(0..<1600)?.marks.map(\.label) == ["Ride"], "discard unsafe stored times before drawing")
        check(restored?.envelope(columns: 16).max() == 8000, "valid words still draw")
        if failed > 0 { exit(1) }
    }
}
