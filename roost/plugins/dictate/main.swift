// Live dictation writes no audio file and never falls back to a network service.
// A newline finishes the draft. Closing the control pipe cancels recording.
import AVFoundation
import Foundation
import Speech

func fail(_ reason: String) -> Never {
    FileHandle.standardError.write(Data((reason + "\n").utf8))
    exit(1)
}

if CommandLine.arguments.contains("--check") {
    print("Roost on-device dictation · press F3 to start and finish")
    exit(0)
}

// Compatibility path for systems without SpeechAnalyzer.
final class Dictation {
    private lazy var engine = AVAudioEngine()
    private let request = SFSpeechAudioBufferRecognitionRequest()
    private var recognizer: SFSpeechRecognizer?
    private var task: SFSpeechRecognitionTask?
    private var recording = false
    private var last = ""

    func start() {
        let locale = ProcessInfo.processInfo.environment["ROOST_LOCALE"].map {
            Locale(identifier: $0)
        } ?? Locale.current
        guard let recognizer = SFSpeechRecognizer(locale: locale),
              recognizer.supportsOnDeviceRecognition else {
            fail("On-device speech unavailable · check ROOST_LOCALE")
        }
        self.recognizer = recognizer
        SFSpeechRecognizer.requestAuthorization { access in
            guard access == .authorized else { fail("Allow Speech Recognition in Privacy & Security") }
            AVCaptureDevice.requestAccess(for: .audio) { allowed in
                guard allowed else { fail("Allow Microphone in Privacy & Security") }
                DispatchQueue.main.async { self.record() }
            }
        }
    }

    private func record() {
        guard let recognizer, recognizer.isAvailable else { fail("Local recognition unavailable · check ROOST_LOCALE") }
        request.requiresOnDeviceRecognition = true
        request.shouldReportPartialResults = true
        if #available(macOS 13, *) { request.addsPunctuation = true }
        let node = engine.inputNode
        let format = node.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else { fail("No microphone available · check Sound input") }
        node.installTap(onBus: 0, bufferSize: 1024, format: format) { [request] buffer, _ in
            request.append(buffer)
        }
        task = recognizer.recognitionTask(with: request) { result, error in
            DispatchQueue.main.async {
                if let result {
                    self.last = result.bestTranscription.formattedString
                    if !result.isFinal, ProcessInfo.processInfo.environment["ROOST_STT_STREAM"] == "1" {
                        FileHandle.standardOutput.write(Data((self.last.replacingOccurrences(of: "\0", with: " ") + "\0").utf8))
                    }
                }
                if result?.isFinal == true { self.returnDraft() }
                if error != nil {
                    self.endAudio()
                    fail("Local recognition interrupted · check draft and retry")
                }
            }
        }
        engine.prepare()
        do { try engine.start() } catch { fail("Could not start microphone · check Sound input") }
        recording = true
        FileHandle.standardError.write(Data("@roost local\n".utf8))
    }

    private func endAudio() {
        if recording {
            engine.stop()
            engine.inputNode.removeTap(onBus: 0)
            recording = false
            request.endAudio()
        }
    }

    func finish() {
        guard recording else { fail("Mic still starting · retry and wait for Listening") }
        endAudio()
        DispatchQueue.main.asyncAfter(deadline: .now() + 3) { self.returnDraft() }
    }

    private func returnDraft() {
        endAudio()
        guard !last.isEmpty else { fail("No speech recognised · check Sound input and retry") }
        print(last)
        exit(0)
    }
}

#if compiler(>=6.2)
if #available(macOS 26.0, *) {
    Task {
        do { try await transcribe() }
        catch let error as VoiceFailure { fail(error.message) }
        catch { fail("On-device recognition failed · check ROOST_LOCALE or choose /voice") }
    }
    dispatchMain()
}
#endif

guard CommandLine.arguments.count == 1 else { fail("Audio verification requires macOS 26") }
let dictation = Dictation()
DispatchQueue.global().async {
    guard readLine() != nil else { fail("Local mic control closed · restart dictation") }
    DispatchQueue.main.async { dictation.finish() }
}
dictation.start()
dispatchMain()
