// Optional macOS speech-to-text helper. No audio file and no network fallback.
// All state transitions happen on the main queue. A newline commits the draft,
// closing the control pipe alone cancels recording.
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

final class Dictation {
    private let engine = AVAudioEngine()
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
            fail("On-device recognition unavailable for \(locale.identifier)")
        }
        self.recognizer = recognizer
        SFSpeechRecognizer.requestAuthorization { access in
            guard access == .authorized else { fail("Speech recognition permission denied") }
            AVCaptureDevice.requestAccess(for: .audio) { allowed in
                guard allowed else { fail("Microphone permission denied") }
                DispatchQueue.main.async { self.record() }
            }
        }
    }

    private func record() {
        guard let recognizer, recognizer.isAvailable else { fail("Recognition unavailable") }
        request.requiresOnDeviceRecognition = true
        request.shouldReportPartialResults = true
        if #available(macOS 13, *) { request.addsPunctuation = true }
        let node = engine.inputNode
        let format = node.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else { fail("No microphone available") }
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
                if result?.isFinal == true || error != nil { self.returnDraft() }
            }
        }
        engine.prepare()
        do { try engine.start() } catch { fail("Could not start microphone") }
        recording = true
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
        guard recording else { fail("Recording had not started") }
        endAudio()
        DispatchQueue.main.asyncAfter(deadline: .now() + 3) { self.returnDraft() }
    }

    private func returnDraft() {
        endAudio()
        guard !last.isEmpty else { fail("No speech recognised") }
        print(last)
        exit(0)
    }
}

let dictation = Dictation()
DispatchQueue.global().async {
    guard readLine() != nil else { exit(1) }
    DispatchQueue.main.async { dictation.finish() }
}
dictation.start()
dispatchMain()
