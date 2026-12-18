// Exercise the actual player and mixer in offline mode. No audio device.
import AVFoundation
import Foundation

@main
struct PlaybackTest {
    static func main() {
        do {
            try run(interrupted: false)
            try run(interrupted: true)
            print("48 ordered blocks, 115200 samples, drain and early close OK")
        } catch {
            note(String(describing: error))
            exit(1)
        }
    }

    static func run(interrupted: Bool) throws {
        let engine = AVAudioEngine()
        let format = AVAudioFormat(standardFormatWithSampleRate: 24_000, channels: 1)!
        try engine.enableManualRenderingMode(.offline, format: format, maximumFrameCount: 2400)
        precondition(engine.isInManualRenderingMode)
        let player = try Playback(format, engine: engine)
        func queue(_ index: Int) throws {
            let source = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 2400)!
            source.frameLength = 2400
            source.floatChannelData![0].update(repeating: Float(index) / 64, count: 2400)
            try player.play(source)
        }
        for i in 1...4 { try queue(i) }
        // A malformed or interrupted stream may never render queued buffers.
        if interrupted { return }

        let output = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 2400)!
        // More than the queue limit. Maintain a four-block lead, then
        // render silence once to deliver the last completion callback.
        for index in 1...49 {
            let expected = index <= 48 ? Float(index) / 64 : 0
            let status = try engine.renderOffline(2400, to: output)
            guard status == .success && output.frameLength == 2400 else {
                throw VoiceFailure("Render failed at block \(index)")
            }
            let samples = output.floatChannelData![0]
            for frame in 0..<2400 where samples[frame] != expected {
                throw VoiceFailure("Unexpected sample at block \(index), frame \(frame)")
            }
            if index <= 44 { try queue(index + 4) }
        }
        try player.drain()
        guard !engine.isRunning else { throw VoiceFailure("Still running") }
    }
}
