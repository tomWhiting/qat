import Foundation
import Darwin

enum HelperEnvironment {
    // Download credentials and operator declarations belong only to the desktop.
    static var values: [String:String] {
        ProcessInfo.processInfo.environment.filter { key,_ in
            key != "KKS_VOICE_DOWNLOAD_TOKEN" && key != "KKS_VOICE_TUNNEL_DOWNLOAD_TOKEN" &&
                !key.hasPrefix("KKS_MOUTH_PROFILES_")
        }
    }
}

struct Reading: Decodable, Sendable {
    let kind: String
    let text: String
    let original: String
    let level: Int
}

/// One process per take. The private pipe is also a lifetime lease on the mic.
@MainActor
final class Worker {
    private let process = Process()
    private let control = Pipe()
    var onReading: ((Reading) -> Void)?
    var onEnd: ((String) -> Void)?

    var destination: FileHandle { control.fileHandleForWriting }

    func start(remote: Bool, rolling: Bool = false, system: Bool = false, recover: Bool = false, monitor: String? = nil, testWords: Bool = false) throws {
        let output = Pipe()
        process.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/kks-recent")
        process.arguments = ["--desktop-worker"]
        var env = HelperEnvironment.values
        env.removeValue(forKey:"KKS_MOUTH_TOKEN")
        env.removeValue(forKey:remote ? "KKS_VOICE_TOKEN" : "KKS_VOICE_TUNNEL_TOKEN")
        if let selection = UserDefaults.standard.string(forKey:remote ? "remoteChannels" : "localChannels") {
            env["KKS_VOICE_CHANNELS"] = selection
        }
        env["MallocLargeCache"] = "0"
        env["ORT_DISABLE_TELEMETRY"] = "1"
        env["KKS_GATE"] = system ? nil : (monitor ?? GateOptions.saved.wire)
        env["KKS_DICTATION"] = remote ? "remote" : "local"
        env["KKS_TAKE_AUDIO"] = recover && !rolling && !system ? "1" : nil
        env["KKS_VOICE_INPUT"] = UserDefaults.standard.string(forKey: "voiceInput")
        if remote {
            // The SSH forward ends on Rocket Fish. No local model is required.
            env["KKS_VOICE_TUNNEL_PORT"] = env["KKS_VOICE_TUNNEL_PORT"] ?? "47443"
        }
        // An environment inherited from another tool is not desktop consent.
        env.removeValue(forKey: "KKS_CONSENTED_VOICES")
        if !testWords, !remote, let path = UserDefaults.standard.string(forKey: "speakerReferences"), !path.isEmpty {
            env["KKS_CONSENTED_VOICES"] = path
        }
        if testWords { env["KKS_VOICE_CHANNELS"] = "text words" }
        process.environment = env
        process.standardInput = control
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        _ = fcntl(control.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
        try process.run()
        receive(from: output.fileHandleForReading)
        try control.fileHandleForWriting.write(contentsOf: Data([testWords ? 0x77 : (monitor != nil ? 0x76 : (system ? 0x61 : (rolling ? 0x62 : 0x6d)))]))
    }

    func receive(from pipe: FileHandle) {
        DispatchQueue(label: "kks.dictation.read", qos: .userInitiated).async { [weak self] in
            do {
                try EventPipe.read(pipe, limit: 4 * 1024 * 1024) { [weak self] (event: Reading) in
                    self?.onReading?(event)
                }
                DispatchQueue.main.async { [weak self] in self?.onEnd?("Voice connection closed") }
            } catch {
                DispatchQueue.main.async { [weak self] in self?.onEnd?("Couldn’t read the transcript") }
            }
        }
    }

    static func channelPacket(_ selection: String, system: Bool) throws -> Data {
        let size = selection.utf8.count
        guard (1...4096).contains(size) else { throw CocoaError(.fileWriteOutOfSpace) }
        var packet = system ? Data(repeating:255,count:4) : Data([0x63])
        packet.append(UInt8(truncatingIfNeeded:size))
        packet.append(UInt8(size >> 8))
        packet.append(contentsOf:selection.utf8)
        return packet
    }

    func subscribe(_ selection:String) throws {
        try destination.write(contentsOf:Self.channelPacket(selection,system:false))
    }

    func stop() throws {
        try control.fileHandleForWriting.write(contentsOf: Data([0x73]))
    }

    func close() {
        onReading = nil
        onEnd = nil
        try? control.fileHandleForWriting.close()
        // Closing the lease releases capture before the helper clears its
        // private Voicecore item. Bound cleanup if the helper is stuck.
        if process.isRunning {
            let child = process
            DispatchQueue.global().asyncAfter(deadline: .now() + 1) {
                if child.isRunning { child.terminate() }
            }
        }
    }
}

struct GateOptions: Codable, Equatable {
    var engine = "WebRTC"
    var requireBoth: Bool? // Missing in settings written before dual detection.
    var mode = 0
    var margin = 2.0, follow = 0.05, rise = 1.02
    var on = 0.50, off = 0.35, hang = 3
    var before = 160, after = 300
    var suppress = true
    static var models: URL {
        let root = (0..<5).reduce(Bundle.main.bundleURL) { url, _ in url.deletingLastPathComponent() }
        return root.appendingPathComponent("voice/voicecore/target/voicecore-evidence/models")
    }
    var model = Self.models.appendingPathComponent("silero_vad.onnx").path
    var library = Self.models.appendingPathComponent("libonnxruntime.1.32.0.dylib").path
    var pause = 800, paragraph = 1800, overlap = 2

    static var saved: Self {
        if let data = UserDefaults.standard.data(forKey:"speechGate"),
           let value = try? JSONDecoder().decode(Self.self,from:data) { return value }
        return Self()
    }
    var problem: String? {
        guard engine == "Silero" || engine == "Both" else { return nil }
        if off >= on { return "Release must be lower than onset." }
        if !FileManager.default.fileExists(atPath:model) { return "Choose the Silero v5.1 model file." }
        if !FileManager.default.fileExists(atPath:library) { return "Choose the Voicecore ONNX Runtime library." }
        return nil
    }
    var wire: String? {
        guard engine != "Service only", let bytes = try? JSONEncoder().encode(self) else { return nil }
        return String(decoding:bytes,as:UTF8.self)
    }
}
