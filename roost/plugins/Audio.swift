import AVFoundation
import Foundation
import os

struct VoiceFailure: Error {
    let message: String
    init(_ message: String) { self.message = message }
}

func note(_ message: String) {
    FileHandle.standardError.write(Data((message + "\n").utf8))
}

final class Microphone {
    private let engine = AVAudioEngine()
    private var installed = false

    func start(_ samples: @escaping (AVAudioPCMBuffer) -> Void, failed: @escaping (Error) -> Void) throws {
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
                failed(VoiceFailure("Microphone input changed"))
                return
            }
            copy.frameLength = buffer.frameLength
            output.update(from: source, count: Int(buffer.frameLength))
            samples(copy)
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

// One converter per recording. Send nil once at the end to drain its tail.
final class Resampler {
    private let target: AVAudioFormat
    private var converter: AVAudioConverter?

    init(_ target: AVAudioFormat) { self.target = target }

    func send(_ input: AVAudioPCMBuffer?, emit: (AVAudioPCMBuffer) async throws -> Void) async throws {
        if let input, converter == nil {
            converter = AVAudioConverter(from: input.format, to: target)
        }
        guard let converter else {
            if input == nil { return }
            throw VoiceFailure("Cannot convert microphone input")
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
            guard status != .error else { throw VoiceFailure("Audio conversion failed") }
            if out.frameLength > 0 { try await emit(out) }
            if status != .haveData { break }
            guard out.frameLength != 0 else { throw VoiceFailure("Audio converter stalled") }
        }
    }
}
