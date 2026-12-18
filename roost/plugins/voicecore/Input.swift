import AVFoundation
import Foundation
import os

// Only this consumer calls the sample-rate converter. Its filter state
// survives input buffers and the last short packet drains before finish.
final class Packets {
    private let target = AVAudioFormat(standardFormatWithSampleRate: 16_000, channels: 1)!
    private var converter: AVAudioConverter?
    private var pending = Data()
    private let link: Link
    private let block = 320 * MemoryLayout<Float>.size

    init(_ link: Link) { self.link = link }

    func send(_ input: AVAudioPCMBuffer?) async throws {
        if let input, converter == nil {
            converter = AVAudioConverter(from: input.format, to: target)
        }
        guard let converter else {
            if input == nil { return }
            throw VoiceFailure("Cannot convert input to 16 kHz mono")
        }
        let next = OSAllocatedUnfairLock(uncheckedState: input)
        let last = input == nil
        while true {
            guard let out = AVAudioPCMBuffer(pcmFormat: target, frameCapacity: 2048) else {
                throw VoiceFailure("Cannot allocate a speech buffer")
            }
            var error: NSError?
            let status = converter.convert(to: out, error: &error) { _, state in
                let pending = next.withLockUnchecked { value in
                    defer { value = nil }
                    return value
                }
                if let buffer = pending {
                    state.pointee = .haveData
                    return buffer
                }
                state.pointee = last ? .endOfStream : .noDataNow
                return nil
            }
            guard status != .error, let samples = out.floatChannelData?[0] else {
                throw VoiceFailure("Audio conversion failed")
            }
            pending.append(Data(bytes: samples, count: Int(out.frameLength) * 4))
            while pending.count >= block {
                try await link.socket.send(.data(pending.prefix(block)))
                pending.removeFirst(block)
            }
            if status != .haveData { break }
            guard out.frameLength != 0 else { throw VoiceFailure("Audio converter stalled") }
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

final class Microphone {
    private let engine = AVAudioEngine()
    private var installed = false

    func start(_ events: Events.Continuation) throws {
        let node = engine.inputNode
        let format = node.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0, !format.isInterleaved,
              format.commonFormat == .pcmFormatFloat32,
              let mono = AVAudioFormat(standardFormatWithSampleRate: format.sampleRate, channels: 1)
        else { throw VoiceFailure("No compatible microphone available · check Sound input") }
        node.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
            // The tap owns its buffer only until return. Copy one channel.
            guard buffer.frameLength > 0, buffer.frameLength <= 16384,
                  let copy = AVAudioPCMBuffer(pcmFormat: mono, frameCapacity: buffer.frameLength),
                  let source = buffer.floatChannelData?[0], let output = copy.floatChannelData?[0] else {
                events.finish(throwing: VoiceFailure("Microphone input changed"))
                return
            }
            copy.frameLength = buffer.frameLength
            output.update(from: source, count: Int(buffer.frameLength))
            events.offer(.samples(copy))
        }
        installed = true
        do { try engine.start() }
        catch { throw VoiceFailure("Mic failed to start · check Sound input and retry") }
    }

    func stop() {
        if installed {
            engine.inputNode.removeTap(onBus: 0)
            engine.stop()
            installed = false
        }
    }
}
