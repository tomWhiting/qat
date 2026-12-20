import Foundation

struct GateOptions: Codable, Equatable {
    var engine = "WebRTC"
    var requireBoth: Bool? // Missing in settings written before dual detection.
    var mode = 0
    var margin = 2.0, follow = 0.05, rise = 1.02
    var on = 0.50, off = 0.35, hang = 3
    var before = 160, after = 300
    var suppress = true
    // Only explicit overrides belong to preferences. Resolve defaults once per
    // worker launch so the app can move, even between disks.
    var model = "", library = ""
    var pause = 800, paragraph = 1800, overlap = 2

    static var saved: Self { load(from: .standard) }

    static func load(from defaults: UserDefaults) -> Self {
        guard let data = defaults.data(forKey: "speechGate"),
              var value = try? JSONDecoder().decode(Self.self, from: data) else { return Self() }

        // Only the two former automatic paths are portable defaults. A user
        // may have changed one file and left the other at its original value.
        let legacy = "/voice/voicecore/target/voicecore-evidence/models/"
        let original = value
        if value.model.hasSuffix(legacy + "silero_vad.onnx") { value.model = "" }
        if value.library.hasSuffix(legacy + "libonnxruntime.1.32.0.dylib") { value.library = "" }
        if value != original { value.save(to: defaults) }
        return value
    }

    func save(to defaults: UserDefaults = .standard) {
        if let data = try? JSONEncoder().encode(self) {
            defaults.set(data, forKey: "speechGate")
        }
    }

    func resolved(in bundle: URL) -> Self {
        var result = self
        if model.isEmpty {
            result.model = bundle.appendingPathComponent("Contents/Resources/silero_vad.onnx").path
        }
        if library.isEmpty {
            result.library = bundle.appendingPathComponent("Contents/Frameworks/libonnxruntime.dylib").path
        }
        return result
    }

    private static func inBuildFolder(_ path: String) -> Bool {
        let file = URL(fileURLWithPath: path)
        return [file, file.resolvingSymlinksInPath()].contains { url in
            url.pathComponents.contains { $0.lowercased() == "target" }
        }
    }

    var problem: String? {
        guard engine == "Silero" || engine == "Both" else { return nil }
        if off >= on { return "Release must be lower than onset." }
        if [model, library].contains(where: { !$0.isEmpty && Self.inBuildFolder($0) }) {
            return "Use the bundled files or choose files outside Cargo’s target folders."
        }
        let files = resolved(in: Bundle.main.bundleURL)
        for (name, path) in [("Silero v5.1", files.model), ("ONNX Runtime", files.library)] {
            var directory: ObjCBool = false
            guard FileManager.default.fileExists(atPath: path, isDirectory: &directory),
                  !directory.boolValue, FileManager.default.isReadableFile(atPath: path) else {
                return "Cannot read \(name). Choose a file or restore the bundled files."
            }
        }
        return nil
    }

    var wire: String? { wire(in: Bundle.main.bundleURL) }

    func wire(in bundle: URL) -> String? {
        guard engine != "Service only",
              let bytes = try? JSONEncoder().encode(resolved(in: bundle)) else { return nil }
        return String(decoding: bytes, as: UTF8.self)
    }
}
