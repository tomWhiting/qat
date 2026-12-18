import Foundation
import Darwin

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

    func start(remote: Bool, rolling: Bool = false, system: Bool = false) throws {
        let output = Pipe()
        process.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/kks-recent")
        process.arguments = ["--desktop-worker"]
        var env = ProcessInfo.processInfo.environment
        env["KKS_DICTATION"] = remote ? "remote" : "local"
        env["KKS_VOICE_INPUT"] = UserDefaults.standard.string(forKey: "voiceInput")
        if remote {
            // The SSH forward ends on Rocket Fish. No local model is required.
            env["KKS_VOICE_TUNNEL_PORT"] = env["KKS_VOICE_TUNNEL_PORT"] ?? "47443"
        }
        // An environment inherited from another tool is not desktop consent.
        env.removeValue(forKey: "KKS_CONSENTED_VOICES")
        if !remote, let path = UserDefaults.standard.string(forKey: "speakerReferences"), !path.isEmpty {
            env["KKS_CONSENTED_VOICES"] = path
        }
        process.environment = env
        process.standardInput = control
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        _ = fcntl(control.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
        try process.run()
        receive(from: output.fileHandleForReading)
        try control.fileHandleForWriting.write(contentsOf: Data([system ? 0x61 : (rolling ? 0x62 : 0x6d)]))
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
