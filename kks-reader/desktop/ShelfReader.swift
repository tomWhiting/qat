import Foundation
import Darwin

enum Helper {
    static func process(_ name: String, _ arguments: [String]) -> Process {
        let p = Process()
        p.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/" + name)
        p.arguments = arguments
        p.standardInput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        var env = ProcessInfo.processInfo.environment
        let bin = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".local/bin").path
        env["PATH"] = (env["PATH"] ?? "/usr/bin:/bin") + ":\(bin):/opt/homebrew/bin:/usr/local/bin"
        p.environment = env
        return p
    }

    static func collect(_ name: String, arguments: [String], limit: Int, input: Data? = nil) throws -> Data {
        let process = process(name, arguments)
        let output = Pipe()
        let request = Pipe()
        if input != nil { process.standardInput = request }
        process.standardOutput = output
        try process.run()
        defer { if process.isRunning { process.terminate() } }
        DispatchQueue.global().asyncAfter(deadline: .now() + 10) {
            if process.isRunning { process.terminate() }
        }
        if let input {
            let writer = request.fileHandleForWriting
            _ = fcntl(writer.fileDescriptor, F_SETNOSIGPIPE, 1)
            try writer.write(contentsOf: input)
            try writer.close()
        }
        var data = Data()
        while let chunk = try output.fileHandleForReading.read(upToCount: 16384), !chunk.isEmpty {
            guard data.count + chunk.count <= limit else { throw WorkspaceError("Result exceeds the widget limit") }
            data.append(chunk)
        }
        process.waitUntilExit()
        guard process.terminationStatus == 0 else { throw WorkspaceError("Service unavailable or refused") }
        return data
    }
}

private enum ReaderEvent: Decodable, Sendable {
    struct Source: Decodable, Sendable { let offset, length: Int }
    case spoken(String, [Source])
    case position(ReadPosition)
    case idle(partial: Bool)
    case notice(String)

    private enum Keys: String, CodingKey { case spoken, sources, idle, partial, notice }
    init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: Keys.self)
        if try fields.decodeIfPresent(Bool.self, forKey: .idle) == true {
            self = .idle(partial: try fields.decode(Bool.self, forKey: .partial))
        } else if let notice = try fields.decodeIfPresent(String.self, forKey: .notice) {
            self = .notice(notice)
        } else if let text = try fields.decodeIfPresent(String.self, forKey: .spoken) {
            self = .spoken(text, try fields.decodeIfPresent([Source].self, forKey: .sources) ?? [])
        } else {
            self = .position(try ReadPosition(from: decoder))
        }
    }
}

struct ReadPosition: Decodable, Sendable {
    let sentence: Int?
    let spokenOffset, spokenLength: Int?
    let offset, length, ms, total: Int
    let paused: Bool
}

enum ReadingMode: String, CaseIterable {
    case direct, full, summary, points = "key-points"

    static var preferred: ReadingMode {
        ReadingMode(rawValue: UserDefaults.standard.string(forKey: "speechMode") ?? "") ?? .direct
    }
    var index: Int { Self.allCases.firstIndex(of: self)! }
    var title: String {
        switch self {
        case .direct: "Local · As written"
        case .full: "Claude · Rewrite"
        case .summary: "Claude · Abridged"
        case .points: "Claude · Key points"
        }
    }
}

@MainActor
final class ShelfReader {
    private var process: Process?
    private var input: FileHandle?
    private let writes = DispatchQueue(label: "kks.reader.commands", qos: .userInitiated)
    private var generation = UUID()
    private var original = ""
    private var base = 0
    private(set) var loaded: UUID?
    private(set) var reading: UUID?
    var notice: ((String) -> Void)?
    var line: ((String, [NSRange]) -> Void)?
    var position: ((ReadPosition, NSRange?) -> Void)?
    var ended: ((String?) -> Void)?

    func start(_ item: Material, passage: Passage?, mode: ReadingMode = .preferred) throws {
        let source = passage?.quote ?? item.text
        guard source.utf8.count <= 65536, !source.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        else { throw WorkspaceError("Select a passage of up to 64 KiB") }
        stop()
        let token = generation
        let defaults = UserDefaults.standard
        let job = Helper.process("kks-reader", ["desktop-read", "--mode", mode.rawValue, "--retain"])
        var env = job.environment ?? [:]
        if let voice = defaults.string(forKey: "readerVoice")?.trimmingCharacters(in: .whitespaces),
           !voice.isEmpty { env["KKS_VOICE"] = voice }
        let speed = defaults.double(forKey: "readerSpeed")
        if (0.5...2.5).contains(speed) { env["KKS_SPEED"] = String(speed) }
        job.environment = env
        let incoming = Pipe(), outgoing = Pipe(), errors = Pipe()
        job.standardInput = incoming
        job.standardOutput = outgoing
        job.standardError = errors
        let handle = incoming.fileHandleForWriting
        _ = fcntl(handle.fileDescriptor, F_SETNOSIGPIPE, 1)
        var bytes = try JSONEncoder().encode(source)
        bytes.append(10)
        let document = bytes
        try job.run()
        process = job
        loaded = item.id
        reading = item.id
        input = handle
        base = passage?.offset ?? 0
        original = source
        writes.async { [weak self] in
            do { try handle.write(contentsOf: document) }
            catch { DispatchQueue.main.async { [weak self] in self?.finish(token, "Reader disconnected") } }
        }
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            do {
                try EventPipe.read(outgoing.fileHandleForReading, limit: 1024 * 1024) { [weak self] (event: ReaderEvent) in
                    guard let self, self.generation == token else { return }
                    switch event {
                    case let .spoken(text, refs):
                        self.line?(text, refs.compactMap { self.sourceSpan($0.offset, $0.length) })
                    case let .idle(partial):
                        self.reading = nil
                        self.ended?(partial ? "Stopped early. Replay covers the audio already generated." : nil)
                    case let .notice(text):
                        self.notice?(text)
                    case let .position(position):
                        self.reading = self.loaded
                        self.position?(position, self.sourceSpan(position.offset, position.length))
                    }
                }
                job.waitUntilExit()
                let error = String(decoding: errors.fileHandleForReading.availableData.prefix(240), as: UTF8.self)
                let failure = job.terminationStatus == 0 ? nil : (error.isEmpty ? "Reading interrupted" : error)
                DispatchQueue.main.async { [weak self] in self?.finish(token, failure) }
            } catch {
                DispatchQueue.main.async { [weak self] in self?.finish(token, "Couldn’t start KKS playback") }
            }
        }
    }

    private func sourceSpan(_ offset: Int, _ length: Int) -> NSRange? {
        let bytes = original.utf8
        guard length > 0, offset >= 0, offset <= bytes.count, length <= bytes.count - offset else { return nil }
        let lo = bytes.index(bytes.startIndex, offsetBy: offset)
        let hi = bytes.index(lo, offsetBy: length)
        guard let a = String.Index(lo, within: original), let b = String.Index(hi, within: original) else { return nil }
        let range = NSRange(a..<b, in: original)
        return NSRange(location: base + range.location, length: range.length)
    }

    func listenFromSource(_ utf16: Int) -> Bool {
        guard utf16 >= base, utf16 - base < original.utf16.count,
              let at = String.Index(utf16Offset: utf16 - base, in: original).samePosition(in: original.utf8)
        else { return false }
        control("from \(original.utf8.distance(from: original.utf8.startIndex, to: at))")
        return true
    }

    func replay() {
        guard let loaded else { return }
        reading = loaded
        control("seek 0")
    }

    func control(_ action: String) {
        guard let input else { return }
        let token = generation
        writes.async { [weak self] in
            do { try input.write(contentsOf: Data((action + "\n").utf8)) }
            catch { DispatchQueue.main.async { [weak self] in self?.finish(token, "Reader disconnected") } }
        }
    }

    private func finish(_ token: UUID, _ reason: String?) {
        guard generation == token else { return }
        stop()
        ended?(reason)
    }

    func stop() {
        generation = UUID()
        try? input?.close()
        input = nil
        process = nil
        loaded = nil
        reading = nil
        original = ""
    }
}
