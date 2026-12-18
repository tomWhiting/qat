import AVFoundation
import Foundation

// Keep at most twenty 100 ms blocks scheduled. Wait for the device's last
// played sample before reporting completion, even when synthesis runs ahead.
final class Playback {
    private let engine: AVAudioEngine
    private let player = AVAudioPlayerNode()
    // Count completions from zero. On early close AVFoundation may
    // discard callbacks. A semaphore with borrowed permits would trap
    // on destruction. Only the producer touches the outstanding count.
    private let completed = DispatchSemaphore(value: 0)
    private var outstanding = 0

    private func waitForOne() throws {
        guard completed.wait(timeout: .now() + 6) == .success else {
            throw VoiceFailure("Audio output stalled")
        }
        outstanding -= 1
    }

    init(_ format: AVAudioFormat, engine: AVAudioEngine = AVAudioEngine()) throws {
        self.engine = engine
        engine.attach(player)
        engine.connect(player, to: engine.mainMixerNode, format: format)
        try engine.start()
    }

    deinit {
        if engine.isRunning {
            player.stop()
            engine.stop()
        }
    }

    func play(_ block: AVAudioPCMBuffer) throws {
        if outstanding == 20 { try waitForOne() }
        outstanding += 1
        // Manual rendering has no device to deliver a played-back event.
        let callback: AVAudioPlayerNodeCompletionCallbackType =
            engine.isInManualRenderingMode ? .dataRendered : .dataPlayedBack
        player.scheduleBuffer(block, completionCallbackType: callback) { [completed] _ in
            completed.signal()
        }
        if !player.isPlaying {
            player.play()
            note("@roost speaking")
        }
    }

    func drain() throws {
        while outstanding > 0 { try waitForOne() }
        player.stop()
        engine.stop()
    }
}

extension Service {
    // Also feeds the device-free round trip. The socket carries just one
    // request. Killing this process drops both playback and the connection.
    func synthesise(_ text: String, consume: (AVAudioPCMBuffer) throws -> Void) async throws {
        struct Say: Encodable {
            let type = "say"
            let id = 1
            let text: String
            let style: String?
            let speed: Double?
        }
        let link = Link(mouth.appendingPathComponent("v1/stream"))
        defer { link.close() }
        var idle = link.deadline(15)
        defer { idle.cancel() }
        try await link.send(Say(text: text, style: style, speed: speed))
        var format: AVAudioFormat?
        var received = 0
        while true {
            let frame = try await link.socket.receive()
            idle.cancel()
            switch frame {
            case .string:
                let event = try link.control(frame)
                guard event.id == 1 else { throw VoiceFailure("Unexpected speech response ID") }
                switch event.type {
                case "begin":
                    guard format == nil, event.format == "f32le", event.channels == 1,
                          let rate = event.sample_rate, (8000...96000).contains(rate),
                          let audio = AVAudioFormat(standardFormatWithSampleRate: Double(rate), channels: 1)
                    else { throw VoiceFailure("Unsupported VoiceCore playback format") }
                    format = audio
                case "word", "words":
                    guard format != nil else { throw VoiceFailure("Speech timing before audio format") }
                case "spoken":
                    guard received > 0, received == event.bytes else {
                        throw VoiceFailure("Incomplete VoiceCore audio")
                    }
                    return
                case "error": throw VoiceFailure("VoiceCore refused speech · check voice and speed")
                default: throw VoiceFailure("Unexpected VoiceCore speech event")
                }
            case .data(let data):
                guard let format, !data.isEmpty, data.count % 4 == 0 else {
                    throw VoiceFailure("Invalid VoiceCore audio")
                }
                try data.withUnsafeBytes { raw in
                    let samples = raw.count / MemoryLayout<Float>.size
                    let length = Int(format.sampleRate) / 10
                    for i in stride(from: 0, to: samples, by: length) {
                        let count = min(length, samples - i)
                        guard let block = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: UInt32(count)),
                              let channel = block.floatChannelData?[0] else {
                            throw VoiceFailure("Cannot prepare playback buffer")
                        }
                        block.frameLength = UInt32(count)
                        for j in 0..<count {
                            let value = raw.loadUnaligned(fromByteOffset: (i + j) * 4, as: Float.self)
                            guard value.isFinite else { throw VoiceFailure("Non-finite VoiceCore audio") }
                            channel[j] = max(-1, min(1, value))
                        }
                        try consume(block)
                    }
                }
                received += data.count
            @unknown default: throw VoiceFailure("Unknown speech frame")
            }
            idle = link.deadline(30)
        }
    }

    func readAloud() async throws {
        let input = FileHandle.standardInput
        var bytes = Data()
        while let data = try input.read(upToCount: 16384), !data.isEmpty {
            guard bytes.count + data.count <= 512 * 1024 else {
                throw VoiceFailure("Select a shorter passage to read")
            }
            bytes.append(data)
        }
        guard let text = String(data: bytes, encoding: .utf8),
              !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw VoiceFailure("Nothing to speak")
        }
        var playback: Playback?
        try await synthesise(text) { block in
            if playback == nil { playback = try Playback(block.format) }
            try playback?.play(block)
        }
        try playback?.drain()
    }
}
