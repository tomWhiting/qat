import Foundation

struct VoiceMark: Codable, Sendable {
    let start, end: Int
    let channel, label: String
    var inferred: Bool { ["emotions", "scores", "mood"].contains(channel) }
}

struct VoiceClip: Codable, Sendable {
    let start, end: Int
    let raw: String
    let marks: [VoiceMark]
    let samples: Data

    var wave: Data {
        var bytes = Data("RIFF".utf8)
        func append<T: FixedWidthInteger>(_ n: T) {
            var le = n.littleEndian
            withUnsafeBytes(of: &le) { bytes.append(contentsOf: $0) }
        }
        append(UInt32(36 + samples.count))
        bytes.append(contentsOf: "WAVEfmt ".utf8)
        append(UInt32(16))
        append(UInt16(1))
        append(UInt16(1))
        append(UInt32(16000))
        append(UInt32(32000))
        append(UInt16(2))
        append(UInt16(16))
        bytes.append(contentsOf: "data".utf8)
        append(UInt32(samples.count))
        bytes.append(samples)
        return bytes
    }
}

/// Sample positions are absolute within a take. A session restart never resets
/// the position of buffered samples. The timeline never owns a paste target.
final class VoiceHistory {
    static let rate = 16000
    static let clipLimit = 120 * rate
    private struct Chunk {
        let start: Int
        let bytes: Data
        let peak: UInt16
        init(start: Int, bytes: Data) {
            self.start = start
            self.bytes = bytes
            self.peak = bytes.withUnsafeBytes { raw in
                raw.bindMemory(to: Int16.self).reduce(UInt16(0)) { max($0, $1.magnitude) }
            }
        }
        var end: Int { start + bytes.count / 2 }
    }
    private struct Sentence {
        let start, end: Int
        let raw: String
    }
    private var chunks = [Chunk]()
    private var firstChunk = 0
    private var sentences = [Sentence]()
    private var settled = 0
    private var marks = [VoiceMark]()
    private var dismissed = false
    private(set) var restored = false
    private(set) var closed = false
    func close() { closed = true }
    private var origin: ContinuousClock.Instant?
    private var wall: Date?
    private(set) var model = ""
    private(set) var end = 0
    private(set) var first = 0
    private(set) var pending = ""
    private var base = 0
    let seconds: Int
    let rolling: Bool
    let system: Bool
    init(minutes: Int, rolling: Bool, system: Bool = false) {
        self.system = system
        self.seconds = min(60, max(1, minutes)) * 60
        self.rolling = rolling
    }

    convenience init?(restoring clip: VoiceClip) {
        guard clip.start >= 0, clip.end > clip.start, clip.end <= 3602 * Self.rate,
              clip.end - clip.start <= Self.clipLimit,
              clip.samples.isEmpty || clip.samples.count == (clip.end - clip.start) * 2 else { return nil }
        self.init(minutes: 15, rolling: !clip.samples.isEmpty)
        restored = true
        first = clip.start
        end = clip.end
        settled = clip.end
        model = "Reader clip"
        closed = true
        sentences = [Sentence(start: first, end: end, raw: clip.raw)]
        // A word can legitimately straddle either edge of a saved selection.
        marks = clip.marks.filter {
            $0.start >= 0 && $0.end >= $0.start && $0.end <= 3602 * Self.rate &&
            $0.start < clip.end && $0.end > clip.start
        }
        if rolling {
            for i in stride(from: 0, to: clip.samples.count, by: 3200) {
                let hi = min(clip.samples.count, i + 3200)
                chunks.append(Chunk(start: first + i / 2, bytes: clip.samples.subdata(in: i..<hi)))
            }
        }
        startClock()
    }

    func expire(now: ContinuousClock.Instant = .now, date: Date = Date()) {
        guard let origin, let wall else { return }
        let elapsed = origin.duration(to: now).components
        let age = max(Double(elapsed.seconds) + Double(elapsed.attoseconds) / 1e18,
                      date < wall ? Double(seconds + 3600) : date.timeIntervalSince(wall))
        let cut = restored ? (age >= Double(seconds) ? end : first) :
            max(end - seconds * Self.rate, Int((age - Double(seconds)) * Double(Self.rate)))
        guard cut > first else { return }
        var through = cut
        while firstChunk < chunks.count, chunks[firstChunk].start < cut {
            through = max(through, chunks[firstChunk].end)
            chunks[firstChunk] = Chunk(start: 0, bytes: Data())
            firstChunk += 1
        }
        if firstChunk >= 256 {
            chunks.removeFirst(firstChunk)
            firstChunk = 0
        }
        first = min(through, end)
        sentences.removeAll { $0.start < first }
        marks.removeAll { $0.start < first }
        if base < first { pending = "" }
    }

    func dismissEmotion() {
        dismissed = true
        marks.removeAll { $0.inferred }
    }

    func accept(_ event: Reading) throws {
        guard event.level >= 0 && event.level <= 3602 * Self.rate else { throw Failure.clock }
        switch event.kind {
        case "model":
            base = event.level
            model = event.text
        case "pcm":
            guard rolling, event.level == end, let data = Data(base64Encoded: event.text),
                  !data.isEmpty, data.count.isMultiple(of: 2) else { throw Failure.clock }
            startClock()
            chunks.append(Chunk(start: end, bytes: data))
            end += data.count / 2
            expire()
        case "listening": startClock()
        case "retry":
            // A restarted item can have fewer channels. Never splice old
            // words, confidence or speaker labels into its replacement.
            guard event.level >= settled else { throw Failure.clock }
            marks.removeAll { $0.start >= event.level }
            base = event.level
            model = "Recovering transcript…"
        case "signal":
            guard event.level == base else { throw Failure.clock }
            try signal(event)
        case "draft":
            if rolling && base >= first { pending = event.original }
        case "segment":
            guard event.level >= base && (!rolling || event.level <= end) else { throw Failure.clock }
            if !rolling { end = event.level }
            settled = event.level
            if base >= first { sentences.append(Sentence(start: base, end: event.level, raw: event.original)) }
            pending = ""
            expire()
        default: break
        }
    }

    enum Failure: Error { case clock }

    private func startClock() {
        if origin == nil { origin = .now; wall = Date() }
    }

    private func signal(_ event: Reading) throws {
        guard let fields = try JSONSerialization.jsonObject(with: Data(event.text.utf8)) as? [String: Any],
              let a = fields["start"] as? Int, let b = fields["end"] as? Int,
              a >= 0, b >= a, b <= 181 * Self.rate else { throw Failure.clock }
        let channel = event.original
        let data = fields["data"]
        func add(_ lo: Int, _ hi: Int, _ value: String, _ kind: String? = nil) {
            guard lo >= 0, hi >= lo, hi <= 181 * Self.rate, base + lo >= first,
                  !value.isEmpty, value != "null", value != "[]" else { return }
            let mark = VoiceMark(start: base + lo, end: base + hi,
                                 channel: kind ?? channel, label: String(value.prefix(150)))
            if dismissed && mark.inferred { return }
            marks.append(mark)
            if marks.count > 65536 { marks.removeFirst(1024) }
        }
        typealias Object = [String: Any]
        func speakerNumber(_ event: Object) -> Int? {
            guard let cluster = (event["speaker"] as? Object)?["cluster"] as? Int,
                  cluster >= 0, cluster < Int.max else { return nil }
            return cluster + 1
        }
        if channel == "scores" {
            guard let obj = data as? Object, let output = obj["output"] as? Object,
                  let scores = output["Scores"] as? [Object] else { return }
            let values = scores.compactMap { score -> (String, Double)? in
                guard let label = score["label"] as? String, let number = score["value"] as? Double else { return nil }
                return (label, number)
            }.sorted { $0.1 > $1.1 }
            add(a, b, values.prefix(2).map { "\($0.0)? " + String(format: "%.0f%%", $0.1 * 100) }.joined(separator: " · "))
        } else if channel == "rhythm" {
            for word in data as? [Object] ?? [] {
                if let lo = word["start"] as? Int, let hi = word["end"] as? Int,
                   let pause = word["pause_before_samples"] as? Int, pause > 0 {
                    add(lo, hi, String(format: "%.0f ms pause before word", Double(pause) / 16))
                }
            }
        } else if channel == "energy" || channel == "rate" {
            if let value = (data as? Object)?[channel == "rate" ? "rate_wps" : "energy_db"] as? Double {
                add(a, b, channel == "rate" ? String(format: "%.0f wpm", value * 60) : String(format: "%.1f dB", value))
            }
        } else if channel == "turns", let obj = data as? Object,
                  let turns = obj["turns"] as? [Object], !turns.isEmpty {
            for turn in turns {
                if let lo = turn["start"] as? Int, let hi = turn["end"] as? Int,
                   let speaker = speakerNumber(turn) {
                    add(lo, hi, "Speaker \(speaker) · " + (obj["coverage"] as? String ?? ""))
                }
            }
        } else if channel == "diarization" {
            if let obj = data as? Object, let source = obj["reader"] as? String {
                add(a, b, source + (obj["late"] as? Bool == true ? " · late" : ""))
            }
        } else if channel == "words" {
            // The word clock already includes the window's offset.
            marks.removeAll {
                ($0.channel == "words" || $0.channel == "timing") && $0.start >= base + a && $0.start < base + b
            }
            for w in data as? [Object] ?? [] {
                guard let lo = w["start"] as? Int, let hi = w["end"] as? Int, hi > lo,
                      let word = w["text"] as? String else { continue }
                add(lo, hi, word, "words")
                if w["estimated"] as? Bool != false { add(lo, hi, "Estimated", "timing") }
            }
        } else if channel == "speakers" {
            for window in data as? [Object] ?? [] {
                guard let labels = window["labels"] as? [Object], !labels.isEmpty else { continue }
                if let lo = window["start"] as? Int, let hi = window["end"] as? Int,
                   lo >= 0, hi <= 181 * Self.rate {
                    marks.removeAll { $0.channel == channel && $0.start >= base + lo && $0.start < base + hi }
                }
                for label in labels {
                    guard let lo = label["start"] as? Int, let hi = label["end"] as? Int,
                          let n = speakerNumber(label) else { continue }
                    add(lo, hi, "Speaker \(n) · from \(base / Self.rate)s")
                }
            }
        } else {
            let summary = fields["summary"] as? String ?? ""
            add(a, b, summary.isEmpty ? (fields["detail"] as? String ?? "") : summary)
            if channel == "prosody", let info = data as? Object {
                for w in info["words"] as? [Object] ?? [] {
                    if let lo = w["start"] as? Int, let hi = w["end"] as? Int,
                       let hz = w["pitch_hz"] as? Double { add(lo, hi, String(format: "%.0f Hz", hz), "pitch") }
                }
            }
        }
    }

    // One cached peak per delivered packet. Zooming and resizing never
    // rescan the PCM. Dictation without audio shows timed word spans.
    func envelope(columns: Int) -> [UInt16] {
        guard columns > 0, first < end else { return [] }
        var result = [UInt16](repeating: 0, count: columns)
        func fill(_ a: Int, _ b: Int, _ value: UInt16) {
            let lo = max(0, (a - first) * columns / (end - first))
            let hi = min(columns, max(lo + 1, (b - first) * columns / (end - first)))
            if hi > lo {
                for index in lo..<hi { result[index] = max(result[index], value) }
            }
        }
        if rolling {
            for part in chunks[firstChunk...] { fill(part.start, part.end, part.peak) }
        } else {
            for mark in marks where mark.channel == "words" { fill(mark.start, mark.end, 8000) }
        }
        return result
    }

    func clip(_ selection: Range<Int>, audio: Bool = true) -> VoiceClip? {
        expire()
        guard selection.lowerBound >= first, selection.upperBound <= end,
              !selection.isEmpty, selection.count <= Self.clipLimit else { return nil }
        var pcm = Data()
        if audio && rolling {
            pcm.reserveCapacity(selection.count * 2)
            var l = firstChunk, r = chunks.count
            while l < r {
                let mid = (l + r) / 2
                if chunks[mid].end <= selection.lowerBound { l = mid + 1 } else { r = mid }
            }
            for part in chunks[l...] {
                if part.start >= selection.upperBound { break }
                let lo = max(part.start, selection.lowerBound) - part.start
                let hi = min(part.end, selection.upperBound) - part.start
                pcm.append(part.bytes[lo * 2 ..< hi * 2])
            }
            guard pcm.count == selection.count * 2 else { return nil }
        }
        let visible = marks.filter { $0.start < selection.upperBound && $0.end > selection.lowerBound }
            .sorted { $0.start < $1.start }
        var pieces = [String]()
        // A complete sentence is discarded as soon as its first audio
        // expires. Its surviving, individually timed words remain usable.
        let earliest = sentences.first?.start ?? settled
        if selection.lowerBound < earliest {
            pieces.append(visible.filter { $0.channel == "words" && $0.start < earliest }
                .map(\.label).joined(separator: " "))
        }
        for segment in sentences where segment.start < selection.upperBound && segment.end > selection.lowerBound {
            if segment.start >= selection.lowerBound && segment.end <= selection.upperBound {
                pieces.append(segment.raw)
            } else {
                pieces.append(visible.filter { $0.channel == "words" && $0.start >= segment.start && $0.start < segment.end }
                    .map(\.label).joined(separator: " "))
            }
        }
        return VoiceClip(start: selection.lowerBound, end: selection.upperBound,
            raw: pieces.filter { !$0.isEmpty }.joined(separator: " "), marks: visible, samples: pcm)
    }
}
