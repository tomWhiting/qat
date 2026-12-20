// No mic, app defaults or network. Feed the restored settings into the Rust trial.
import Foundation

@main
struct SpeechTrial {
    static func main() throws {
        let id = "kks.speech.trial." + UUID().uuidString
        let defaults = UserDefaults(suiteName: id)!
        defer { defaults.removePersistentDomain(forName: id) }
        let app = URL(fileURLWithPath: CommandLine.arguments[1])
        let old = "/gone/voice/voicecore/target/voicecore-evidence/models/"
        var original = GateOptions()
        original.engine = "Both"
        original.requireBoth = false
        original.paragraph = 2345
        var legacy = original
        legacy.model = old + "silero_vad.onnx"
        legacy.library = old + "libonnxruntime.1.32.0.dylib"
        for retain in ["neither", "model", "library", "both"] {
            var input = legacy, expected = original
            if retain == "model" || retain == "both" {
                input.model = "/custom/silero_vad.onnx"
                expected.model = input.model
            }
            if retain == "library" || retain == "both" {
                input.library = "/custom/libonnxruntime.1.32.0.dylib"
                expected.library = input.library
            }
            input.save(to: defaults)
            let restored = GateOptions.load(from: defaults)
            precondition(restored == expected)
            let saved = try JSONDecoder().decode(GateOptions.self, from: defaults.data(forKey: "speechGate")!)
            precondition(saved == expected)
        }
        legacy.save(to: defaults)
        let restored = GateOptions.load(from: defaults)
        let packet = restored.wire(in: app)!
        let files = try JSONDecoder().decode(GateOptions.self, from: Data(packet.utf8))
        precondition(files.problem == nil && files.library.hasPrefix(app.path + "/Contents/Frameworks/"))
        precondition(files.model.hasPrefix(app.path + "/Contents/Resources/"))
        precondition(restored.wire(in: URL(fileURLWithPath: "/Moved/KKS.app")) != packet)
        precondition(legacy.problem?.contains("Cargo") == true)
        print(packet)
    }
}
