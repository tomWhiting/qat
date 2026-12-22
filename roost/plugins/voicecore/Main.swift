import AVFoundation
import Foundation

@main
struct Voice {
    static func main() async {
        do {
            let operation = CommandLine.arguments.dropFirst().first
            let service = try Service(operation: operation)
            switch operation {
            case "read": try await service.readAloud()
            case "dictate":
                let reply = try await service.recognise(.microphone)
                FileHandle.standardOutput.write(Data(reply.text.utf8))
            case "voices":
                let voices = try await service.voices()
                print(voices.joined(separator: "\n"))
            case "mic-check":
                let reply = try await service.recognise(.check)
                print("Dictation handshake · \(service.shared ? "shared" : "private") · \(reply.model) · no audio sent")
            case "check":
                let voices = try await service.voices()
                print("Mouth \(service.mouth) · \(voices.count) voices")
                if let style = service.style, !voices.contains(style) { throw VoiceFailure("Unknown ROOST_VOICE_STYLE") }
                let reply = try await service.recognise(.check)
                print("Ears \(service.recognition) · \(reply.model) · \(service.shared ? "shared" : "private")")
            case "verify":
                var blocks = [AVAudioPCMBuffer]()
                var seconds = 0.0
                try await service.synthesise("The blue boat arrives at seven.") { block in
                    seconds += Double(block.frameLength) / block.format.sampleRate
                    guard seconds <= 15, blocks.count < 1024 else { throw VoiceFailure("Unexpectedly long synthesis") }
                    blocks.append(block)
                }
                let reply = try await service.recognise(.buffers(blocks))
                let words = reply.text.lowercased().split { !$0.isLetter && !$0.isNumber }
                guard reply.text.utf8.count < 128,
                      !reply.text.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains),
                      words == ["the","blue","boat","arrives","at","seven"] ||
                      words == ["the","blue","boat","arrives","at","7"]
                else { throw VoiceFailure("Recognition did not match the test sentence") }
                if ProcessInfo.processInfo.environment["ROOST_STT_STREAM"] == "1" {
                    FileHandle.standardOutput.write(Data(reply.text.utf8))
                } else {
                    print("\(Int(seconds * 1000)) ms · \(reply.model) · \(reply.text)")
                }
            default: throw VoiceFailure("Expected mic-check, check, voices, verify, read or dictate")
            }
        } catch let error as VoiceFailure {
            note(error.message)
            exit(1)
        } catch {
            let reason = error as NSError
            note("VoiceCore error (\(reason.domain) \(reason.code)) · check service addresses and network")
            exit(1)
        }
    }
}
