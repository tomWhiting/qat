// Pass a single generated rolling take's worker events as JSON lines on stdin.
// This trial needs neither AppKit nor a microphone.
import Foundation

@main
struct Trial {
    static func main() throws {
        let history = VoiceHistory(minutes: 15, rolling: true)
        let decoder = JSONDecoder()
        var pcm = Data()
        var segments = [String]()
        var events = 0
        let started = ContinuousClock.now
        while let line = readLine() {
            let event = try decoder.decode(Reading.self, from: Data(line.utf8))
            if event.kind == "pcm" { pcm.append(Data(base64Encoded: event.text)!) }
            if event.kind == "segment" { segments.append(event.original) }
            try history.accept(event)
            events += 1
        }
        let all = history.clip(0..<history.end)!
        precondition(!segments.isEmpty && all.raw == segments.joined(separator: " "))
        precondition(all.samples == pcm && all.wave.dropFirst(44) == pcm)
        precondition(all.raw.contains("garden") && all.raw.contains("station"))
        let lanes = Set(all.marks.map(\.channel))
        for key in ["emotions","speakers","words","pitch","activity","voice_tracks","sounds","prosody"] {
            precondition(lanes.contains(key), "missing \(key)")
        }
        let words = all.marks.filter { $0.channel == "words" }
        let target = words.first { $0.label == "garden" }!
        let clip = history.clip(target.start..<target.end)!
        precondition(clip.raw == "garden" && clip.samples == pcm[target.start*2..<target.end*2])
        let stored = try JSONEncoder().encode(clip)
        let reopened = try decoder.decode(VoiceClip.self, from: stored)
        precondition(reopened.raw == clip.raw && reopened.samples == clip.samples)
        let restored = VoiceHistory(restoring: reopened)!
        let replay = restored.clip(clip.start..<clip.end)!
        precondition(replay.raw == clip.raw && replay.samples == clip.samples && replay.marks.count == clip.marks.count)
        if segments.count > 1 {
            let after = words.filter { $0.start >= 480000 }
            precondition(!after.isEmpty && after.allSatisfy { $0.end <= history.end })
            precondition(history.clip(479999..<480001)!.samples == pcm[959998..<960002])
        }
        history.dismissEmotion()
        let clean = history.clip(0..<history.end)!
        precondition(!clean.marks.contains(where: \.inferred) && clean.raw == all.raw)
        precondition(history.clip(0..<(history.end + 1)) == nil)
        do {
            try history.accept(Reading(kind: "pcm", text: "AAAA", original: "", level: 0))
            fatalError("accepted a gap")
        } catch VoiceHistory.Failure.clock {}
        history.expire(now: .now.advanced(by: .seconds(1100)))
        precondition(history.first == history.end && history.clip(0..<history.end) == nil)
        print("\(events) events, \(pcm.count/2) samples, \(segments.count) items, \(words.count) words, \(lanes.sorted())", started.duration(to: .now))
        let test = VoiceHistory(minutes: 1, rolling: true)
        precondition(VoiceHistory(minutes: 100, rolling: true).seconds == 3600)
        let block = Data(repeating: 4, count: 3200).base64EncodedString()
        let begin = ContinuousClock.now
        for index in 0..<36000 {
            try test.accept(Reading(kind: "pcm", text: block, original: "", level: index * 1600))
            precondition(test.end - test.first <= 960000)
        }
        precondition(test.end == 57600000 && test.first == 56640000)
        precondition(test.clip(test.first..<test.end)!.samples.count == 1920000)
        test.expire(date: Date().addingTimeInterval(-120))
        precondition(test.end == test.first)
        print("One hour of sample positions with 60 second retention", begin.duration(to: .now))
    }
}
