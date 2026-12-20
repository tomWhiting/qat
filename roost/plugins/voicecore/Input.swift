import AVFoundation
import Foundation

final class Packets {
    private let audio = Resampler(AVAudioFormat(standardFormatWithSampleRate: 16_000, channels: 1)!)
    private var pending = Data()
    private let link: Link
    private let block = 320 * MemoryLayout<Float>.size

    init(_ link: Link) { self.link = link }

    func send(_ input: AVAudioPCMBuffer?) async throws {
        try await audio.send(input) { out in
            guard let samples = out.floatChannelData?[0] else {
                throw VoiceFailure("Audio conversion failed")
            }
            pending.append(Data(bytes: samples, count: Int(out.frameLength) * 4))
            while pending.count >= block {
                try await link.socket.send(.data(pending.prefix(block)))
                pending.removeFirst(block)
            }
        }
        if input == nil && !pending.isEmpty {
            try await link.socket.send(.data(pending))
            pending.removeAll()
        }
    }
}

enum Event {
    case access(Bool)
    case samples(AVAudioPCMBuffer)
    case control(Control)
    case stop
}

typealias Events = AsyncThrowingStream<Event, Error>

extension Events.Continuation {
    func offer(_ event: Event) {
        if case .dropped = yield(event) {
            finish(throwing: VoiceFailure("VoiceCore fell behind · dictation stopped"))
        }
    }
}
