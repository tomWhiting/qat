#if compiler(>=6.2)
import AVFoundation
import Foundation
import Speech

// SFSpeechRecognizer asks the enclosing terminal for speech authorization.
// SpeechAnalyzer runs on device. Only the live source requests microphone access.
@available(macOS 26.0, *)
func transcribe() async throws {
    let env = ProcessInfo.processInfo.environment
    let locale = env["ROOST_LOCALE"].map { Locale(identifier: $0) } ?? Locale.current
    guard let language = await SpeechTranscriber.supportedLocale(equivalentTo: locale),
          await SpeechTranscriber.installedLocales.contains(language) else {
        throw VoiceFailure("Local speech model missing · check ROOST_LOCALE or choose /voice")
    }
    let model = SpeechTranscriber(locale: language, preset: .progressiveTranscription)
    let analyzer = SpeechAnalyzer(modules: [model])
    guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [model])
    else { throw VoiceFailure("Local speech format unavailable · choose /voice") }
    let converter = Resampler(format)
    try await analyzer.prepareToAnalyze(in: format)
    let (inputs, pipe) = AsyncStream<AnalyzerInput>.makeStream(bufferingPolicy: .bufferingOldest(128))
    try await analyzer.start(inputSequence: inputs)
    let stream = env["ROOST_STT_STREAM"] == "1"
    let transcript = Task {
        var committed = ""
        for try await result in model.results {
            let draft = committed + String(result.text.characters)
            if result.isFinal { committed = draft }
            if stream {
                FileHandle.standardOutput.write(Data((draft.replacingOccurrences(of: "\0", with: " ") + "\0").utf8))
            }
        }
        return committed.trimmingCharacters(in: .whitespacesAndNewlines)
    }
    func push(_ buffer: AVAudioPCMBuffer?) async throws {
        try await converter.send(buffer) { block in
            guard case .enqueued = pipe.yield(AnalyzerInput(buffer: block)) else {
                throw VoiceFailure("Local recognition fell behind · check draft and retry")
            }
        }
    }
    if CommandLine.arguments.count == 3 && CommandLine.arguments[1] == "--verify" {
        let file = try AVAudioFile(forReading: URL(fileURLWithPath: CommandLine.arguments[2]))
        while file.framePosition < file.length {
            guard let block = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: 4096)
            else { throw VoiceFailure("Cannot allocate a speech buffer") }
            try file.read(into: block)
            if block.frameLength == 0 { break }
            try await push(block)
        }
    } else {
        guard CommandLine.arguments.count == 1 else { throw VoiceFailure("Expected --verify FILE") }
        let (samples, capture) = AsyncThrowingStream<AVAudioPCMBuffer, Error>.makeStream(bufferingPolicy: .bufferingOldest(32))
        DispatchQueue.global().async {
            guard readLine() != nil else { exit(1) }
            capture.finish()
        }
        guard await AVCaptureDevice.requestAccess(for: .audio) else {
            throw VoiceFailure("Allow Microphone in Privacy & Security")
        }
        let mic = Microphone()
        defer { mic.stop() }
        try mic.start({ block in
            if case .dropped = capture.yield(block) {
                capture.finish(throwing: VoiceFailure("Local mic fell behind · check draft and retry"))
            }
        }, failed: { capture.finish(throwing: $0) })
        note("@roost local")
        for try await block in samples { try await push(block) }
    }
    try await push(nil)
    pipe.finish()
    try await analyzer.finalizeAndFinishThroughEndOfInput()
    let text = try await transcript.value
    guard !text.isEmpty else { throw VoiceFailure("No speech recognised · check Sound input and retry") }
    print(text)
    exit(0)
}
#endif
