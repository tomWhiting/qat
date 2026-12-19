import Foundation
import ScreenCaptureKit
import CoreMedia
import AudioToolbox

/// ScreenCaptureKit delivers audio only. No video stream output is attached.
/// All mutable sink state belongs to its serial sample queue.
final class MacAudioSink: NSObject, SCStreamOutput, SCStreamDelegate, @unchecked Sendable {
    let queue = DispatchQueue(label: "kks.mac-audio", qos: .userInitiated)
    private let pipe: FileHandle
    private var stopped = false
    private var next: CMTime?
    private let failure: @Sendable (String) -> Void

    init(_ pipe: FileHandle, failure: @escaping @Sendable (String) -> Void) {
        self.pipe = pipe
        self.failure = failure
    }

    func subscribe(_ packet:Data) {
        queue.async {
            guard !self.stopped else { return }
            do { try self.pipe.write(contentsOf:packet) }
            catch { self.failure("Mac audio disconnected") }
        }
    }

    func finish(commit: Bool) {
        queue.async {
            guard !self.stopped else { return }
            self.stopped = true
            if commit {
                do { try self.pipe.write(contentsOf: Data(repeating: 0, count: 4)) }
                catch { self.failure("Mac audio disconnected") }
            }
        }
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        queue.async {
            if !self.stopped { self.stopped = true; self.failure(error.localizedDescription) }
        }
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of outputType: SCStreamOutputType) {
        guard outputType == .audio else { return }
        append(sample)
    }

    func append(_ sample: CMSampleBuffer) {
        dispatchPrecondition(condition: .onQueue(queue))
        guard !stopped, sample.numSamples > 0 else { return }
        do {
            let stamp = sample.presentationTimeStamp
            if let next, abs(CMTimeSubtract(stamp, next).seconds) > 0.04 {
                throw WorkspaceError("Mac audio interrupted")
            }
            let packet = try Self.packet(sample)
            next = CMTimeAdd(stamp, CMTime(value: Int64(sample.numSamples), timescale: 48000))
            try pipe.write(contentsOf: packet)
        } catch {
            stopped = true
            failure(error.localizedDescription)
        }
    }

    static func packet(_ sample: CMSampleBuffer) throws -> Data {
        guard sample.isValid, sample.dataReadiness == .ready,
              sample.presentationTimeStamp.isNumeric,
              let format = sample.formatDescription?.audioStreamBasicDescription,
              format.mFormatID == kAudioFormatLinearPCM,
              format.mFormatFlags & kAudioFormatFlagIsFloat != 0,
              format.mFormatFlags & kAudioFormatFlagIsBigEndian == 0,
              format.mChannelsPerFrame == 1, format.mBytesPerFrame == 4,
              format.mSampleRate == 48000, (1...8192).contains(sample.numSamples),
              let block = sample.dataBuffer, block.dataLength == sample.numSamples * 4
        else { throw WorkspaceError("Expected 48 kHz mono Mac audio") }
        var bytes = Data(count: 4 + block.dataLength)
        try bytes.withUnsafeMutableBytes { (dst: UnsafeMutableRawBufferPointer) in
            dst.storeBytes(of: UInt32(sample.numSamples).littleEndian, as: UInt32.self)
            guard let address = dst.baseAddress, CMBlockBufferCopyDataBytes(block, atOffset: 0,
                dataLength: block.dataLength, destination: address.advanced(by: 4)) == noErr
            else { throw WorkspaceError("Incomplete Mac audio") }
        }
        return bytes
    }
}

@MainActor
final class MacAudio {
    private var stream: SCStream?
    private var sink: MacAudioSink?
    private var stopped = false

    private var source: SCDisplay?

    func prepare() async throws {
        let available = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        guard !stopped else { return }
        guard let display = available.displays.first else { throw WorkspaceError("No active display") }
        source = display
    }

    func start(_ pipe: FileHandle, failure: @escaping @Sendable (String) -> Void) async throws {
        guard let display = source, !stopped else { return }
        let filter = SCContentFilter(display: display, excludingWindows: [])
        let config = SCStreamConfiguration()
        config.width = 2
        config.height = 2
        config.minimumFrameInterval = CMTime(value: 1, timescale: 1)
        config.capturesAudio = true
        config.excludesCurrentProcessAudio = true
        config.sampleRate = 48000
        config.channelCount = 1
        let output = MacAudioSink(pipe, failure: failure)
        let capture = SCStream(filter: filter, configuration: config, delegate: output)
        try capture.addStreamOutput(output, type: .audio, sampleHandlerQueue: output.queue)
        self.sink = output
        self.stream = capture
        try await capture.startCapture()
        if stopped { try? await capture.stopCapture() }
    }

    func subscribe(_ selection:String) throws {
        guard let sink, !stopped else { throw WorkspaceError("Mac playback capture is not ready.") }
        let packet = try Worker.channelPacket(selection,system:true)
        sink.subscribe(packet)
    }

    func stop(commit: Bool) {
        guard !stopped else { return }
        stopped = true
        sink?.finish(commit: commit)
        stream?.stopCapture(completionHandler: nil)
        stream = nil
        sink = nil
    }
}
