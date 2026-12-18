// Convert only the generated garden fixture to Core Media audio buffers.
// Exercise the shipping output sink without requesting screen or mic access.
import Foundation
import CoreMedia
import AudioToolbox

@main
struct Trial {
    static func make(_ bytes: ArraySlice<Float>, at: Int, rate: Int = 48000) -> CMSampleBuffer {
        var fmt = AudioStreamBasicDescription(mSampleRate: Double(rate), mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked, mBytesPerPacket: 4,
            mFramesPerPacket: 1, mBytesPerFrame: 4, mChannelsPerFrame: 1, mBitsPerChannel: 32, mReserved: 0)
        var description: CMAudioFormatDescription?
        precondition(CMAudioFormatDescriptionCreate(allocator: nil, asbd: &fmt, layoutSize: 0,
            layout: nil, magicCookieSize: 0, magicCookie: nil, extensions: nil,
            formatDescriptionOut: &description) == noErr)
        var buffer: CMBlockBuffer?
        let size = bytes.count * 4
        precondition(CMBlockBufferCreateWithMemoryBlock(allocator: nil, memoryBlock: nil,
            blockLength: size, blockAllocator: nil, customBlockSource: nil, offsetToData: 0,
            dataLength: size, flags: 0, blockBufferOut: &buffer) == noErr)
        bytes.withUnsafeBytes { words in
            precondition(CMBlockBufferReplaceDataBytes(with: words.baseAddress!,
                blockBuffer: buffer!, offsetIntoDestination: 0, dataLength: size) == noErr)
        }
        var sample: CMSampleBuffer?
        precondition(CMAudioSampleBufferCreateReadyWithPacketDescriptions(allocator: nil,
            dataBuffer: buffer!, formatDescription: description!, sampleCount: bytes.count,
            presentationTimeStamp: CMTime(value: Int64(at), timescale: 48000),
            packetDescriptions: nil, sampleBufferOut: &sample) == noErr)
        return sample!
    }

    static func main() throws {
        let data = try Data(contentsOf: URL(fileURLWithPath: "target/measure/garden.wav"))
        let body = data.range(of: Data("data".utf8))!.upperBound + 4
        var mono = [Float]()
        for offset in stride(from: body, to: data.count, by: 2) {
            let n = Int16(bitPattern: UInt16(data[offset]) | UInt16(data[offset+1]) << 8)
            mono += Array(repeating: Float(n) / 32768, count: 3)
        }
        do {
            _ = try MacAudioSink.packet(make(mono[0..<480], at: 0, rate: 44100))
            fatalError("wrong rate accepted")
        } catch is WorkspaceError {}
        let writer = FileHandle.standardOutput
        try writer.write(contentsOf: Data([0x61]))
        let output = MacAudioSink(writer) { message in fatalError(message) }
        let start = ContinuousClock.now
        for i in stride(from: 0, to: mono.count, by: 960) {
            let sample = make(mono[i..<min(i+960,mono.count)], at: i)
            output.queue.sync { output.append(sample) }
            Thread.sleep(until: Date().addingTimeInterval(max(0,
                Double(i+960)/48000 - Double(start.duration(to: .now).components.seconds)
                   - Double(start.duration(to: .now).components.attoseconds) / 1e18)))
        }
        output.finish(commit: true)
        output.queue.sync {}
    }
}
