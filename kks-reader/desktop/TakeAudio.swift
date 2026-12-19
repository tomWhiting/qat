import Foundation
import Darwin

// Foreground recovery is independent of rolling history. The helper supplies
// mono PCM16 LE at 16 kHz, starting at zero on each resume. An explicit retry
// receives a read-only descriptor. No path, mic control byte or model prompt.
@MainActor
final class TakeAudio {
    private static let store = AudioStore()
    private let writer: AudioWriter?
    private var position = 0
    private var closed = false
    var failed: (@MainActor (String) -> Void)?

    init(directory: URL, id: UUID, minutes: Int) {
        writer = minutes == -1 || (1...60).contains(minutes)
            ? AudioWriter(Self.url(directory, id), minutes) : nil
    }

    private static func url(_ directory: URL, _ id: UUID) -> URL {
        directory.appendingPathComponent(id.uuidString + ".pcm")
    }

    func accept(_ event: Reading) throws {
        guard let writer, !closed else { return }
        guard event.kind == "pcm", event.level == position, event.text.utf8.count <= 512 * 1024,
              let samples = Data(base64Encoded: event.text), !samples.isEmpty, samples.count % 2 == 0
        else { close(); throw RecoveryError("Recovery audio interrupted") }
        // Never let storage backpressure stall transcription or grow a queue
        // without bound. An interrupted file remains usable up to the gap.
        guard writer.slots.wait(timeout: .now()) == .success else {
            close()
            throw RecoveryError("Recovery disk fell behind. Earlier audio kept.")
        }
        position += samples.count / 2
        let store = Self.store
        let report = failed
        store.queue.async {
            defer { writer.slots.signal() }
            guard !writer.ended else { return }
            do { try store.append(samples, to: writer) }
            catch {
                store.close(writer)
                let message = "Audio recovery stopped. " + error.localizedDescription
                DispatchQueue.main.async { report?(message) }
            }
        }
    }

    func close() {
        guard let writer, !closed else { return }
        closed = true
        let store = Self.store
        store.queue.async { store.close(writer) }
    }

    // Each resumed capture starts its own sample clock at zero, while
    // recovery appends to the same file. Resolve offsets on the writer queue.
    func excerpt(_ span:Range<Int>) -> Data? {
        guard let writer, span.lowerBound >= 0, span.upperBound <= position,
              (32000...48000).contains(span.count) else { return nil }
        let archive = Self.store
        return archive.queue.sync {
            guard let start = writer.start, start + span.upperBound*2 <= writer.size,
                  let clip = try? archive.inspect(writer.url),
                  clip.size >= writer.size,
                  (try? clip.file.seek(toOffset:UInt64(8+start+span.lowerBound*2))) != nil,
                  let data = try? clip.file.read(upToCount:span.count*2),
                  data.count == span.count*2 else { return nil }
            return data
        }
    }

    static func available(directory: URL, id: UUID) -> Bool {
        let path = url(directory, id)
        return store.queue.sync { (try? store.inspect(path).size) ?? 0 >= 3200 }
    }

    static func isKept(directory: URL, id: UUID) -> Bool {
        let path = url(directory, id)
        return store.queue.sync { (try? store.inspect(path).minutes) == -1 }
    }

    @discardableResult
    static func setKept(_ keep: Bool, directory: URL, id: UUID, minutes: Int = 15) -> Bool {
        let path = url(directory, id)
        return store.queue.sync {
            do {
                let clip = try store.inspect(path, writable: true)
                let duration = keep ? -1 : min(60, max(1, minutes))
                try clip.file.seek(toOffset: 0)
                try clip.file.write(contentsOf: AudioStore.header(duration))
                store.schedule(path, minutes: duration)
                return true
            } catch { return false }
        }
    }

    static func remove(directory: URL, id: UUID) {
        let path = url(directory, id)
        let archive = store
        archive.queue.async { archive.delete(path) }
    }

    static func prune(directory: URL) {
        let archive = store
        archive.queue.async { archive.prune(directory) }
    }

    static func drain(_ completion: @escaping @MainActor () -> Void) {
        store.queue.async { DispatchQueue.main.async { completion() } }
    }

    static func retry(directory: URL, id: UUID, remote: Bool,
                      completion: @escaping @MainActor (Result<String, Error>) -> Void) {
        let path = url(directory, id)
        let archive = store
        archive.queue.async {
            do { try archive.retry(path, remote: remote, completion: completion) }
            catch { DispatchQueue.main.async { completion(.failure(error)) } }
        }
    }
}

private struct RecoveryError: LocalizedError {
    let errorDescription: String?
    init(_ message: String) { errorDescription = message }
}

// All mutable state below lives on the single storage queue. An append that
// was enqueued before pause always completes before a resume for the same id.
private final class AudioWriter: @unchecked Sendable {
    let url: URL
    let minutes: Int
    let slots = DispatchSemaphore(value: 64)
    var file: FileHandle?
    var start:Int?
    var size = 0
    var ended = false
    init(_ url: URL, _ minutes: Int) { self.url = url; self.minutes = minutes }
}

private final class AudioStore: @unchecked Sendable {
    let queue = DispatchQueue(label: "kks.dictation.audio", qos: .utility)
    private static let limit = 3600 * 32000
    private var deadlines = [URL: DispatchWorkItem]()
    private var workers = [URL: Process]()
    private var timeouts = [URL: DispatchWorkItem]()
    private var writers = [URL: AudioWriter]()

    static func header(_ minutes: Int) -> Data {
        withUnsafeBytes(of: Int32(minutes).littleEndian) { Data("KKS1".utf8) + Data($0) }
    }

    private func isPrivate(_ directory: URL) -> Bool {
        var info = stat()
        return lstat(directory.path, &info) == 0 && info.st_mode & S_IFMT == S_IFDIR &&
            info.st_uid == geteuid() && info.st_mode & 0o077 == 0
    }

    private func prepare(_ directory: URL) throws {
        var directory = directory
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        guard isPrivate(directory) else {
            throw RecoveryError("Recovery folder must be private")
        }
        var options = URLResourceValues()
        options.isExcludedFromBackup = true
        try directory.setResourceValues(options)
    }

    struct Clip {
        let file: FileHandle
        let size: Int
        let minutes: Int
        let age: Double
    }

    private enum Expired: LocalizedError {
        case recording
        var errorDescription: String? { "Recovery audio expired" }
    }

    func inspect(_ url: URL, writable: Bool = false) throws -> Clip {
        guard isPrivate(url.deletingLastPathComponent()) else { throw RecoveryError("No private recovery folder") }
        let fd = Darwin.open(url.path, (writable ? O_RDWR : O_RDONLY) | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK)
        guard fd >= 0 else { throw RecoveryError("No recovery audio available") }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        var info = stat()
        guard fstat(fd, &info) == 0, (info.st_mode & S_IFMT) == S_IFREG,
              info.st_uid == geteuid(), info.st_mode & 0o077 == 0, info.st_nlink == 1,
              info.st_size >= 8, info.st_size <= Self.limit + 8, info.st_size.isMultiple(of: 2),
              let header = try file.read(upToCount: 8), header.count == 8, header.prefix(4) == Data("KKS1".utf8)
        else { throw RecoveryError("Invalid recovery audio") }
        let minutes = Int(header.withUnsafeBytes { $0.loadUnaligned(fromByteOffset: 4, as: Int32.self).littleEndian })
        let age = Date().timeIntervalSince1970 - Double(info.st_mtimespec.tv_sec)
            - Double(info.st_mtimespec.tv_nsec) / 1_000_000_000
        guard minutes == -1 || ((1...60).contains(minutes) && age >= -0.01 && age < Double(minutes * 60))
        else { throw Expired.recording }
        return Clip(file: file, size: Int(info.st_size) - 8, minutes: minutes, age: age)
    }

    func append(_ samples: Data, to writer: AudioWriter) throws {
        let path = writer.url
        if writer.file == nil {
            try prepare(path.deletingLastPathComponent())
            guard writers[path] == nil && workers[path] == nil else { throw RecoveryError("Audio already in use") }
            if FileManager.default.fileExists(atPath: path.path) {
                let clip = try inspect(path, writable: true)
                writer.file = clip.file
                writer.size = clip.size
                _ = try clip.file.seekToEnd()
            } else {
                let fd = Darwin.open(path.path, O_RDWR | O_CREAT | O_NOFOLLOW | O_EXCL | O_CLOEXEC, 0o600)
                guard fd >= 0 else { throw RecoveryError("Could not create private recovery audio") }
                writer.file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
                try writer.file?.write(contentsOf: Self.header(writer.minutes))
            }
            writer.start = writer.size
            writers[path] = writer
            schedule(path, minutes: writer.minutes)
        }
        guard writer.size + samples.count <= Self.limit else {
            throw RecoveryError("Reached the one-hour audio limit")
        }
        try writer.file?.write(contentsOf: samples)
        writer.size += samples.count
    }

    func close(_ writer: AudioWriter) {
        guard !writer.ended else { return }
        writer.ended = true
        try? writer.file?.close()
        writer.file = nil
        if writers[writer.url] === writer {
            writers.removeValue(forKey: writer.url)
            reschedule(writer.url)
        }
    }

    func delete(_ path: URL) {
        deadlines.removeValue(forKey: path)?.cancel()
        timeouts.removeValue(forKey: path)?.cancel()
        if let writer = writers.removeValue(forKey: path) { close(writer) }
        if let worker = workers.removeValue(forKey: path), worker.isRunning { worker.terminate() }
        if isPrivate(path.deletingLastPathComponent()) { _ = unlink(path.path) }
    }

    func prune(_ directory: URL) {
        guard isPrivate(directory),
              let urls = try? FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil) else { return }
        for path in urls where path.pathExtension == "pcm" && UUID(uuidString: path.deletingPathExtension().lastPathComponent) != nil {
            reschedule(path)
        }
    }

    private func reschedule(_ path: URL) {
        do {
            let clip = try inspect(path)
            schedule(path, minutes: clip.minutes, age: clip.age)
        } catch is Expired {
            delete(path)
        } catch {
            // A transient read failure isn't proof that a recording expired.
            deadlines.removeValue(forKey: path)?.cancel()
        }
    }

    func schedule(_ path: URL, minutes: Int, age: Double = 0) {
        deadlines.removeValue(forKey: path)?.cancel()
        guard minutes > 0 else { return }
        let work = DispatchWorkItem { [weak self] in self?.reschedule(path) }
        deadlines[path] = work
        queue.asyncAfter(wallDeadline: .now() + max(0.1, Double(minutes * 60) - age), execute: work)
    }

    func retry(_ path: URL, remote: Bool,
               completion: @escaping @MainActor (Result<String, Error>) -> Void) throws {
        guard workers[path] == nil && writers[path] == nil else { throw RecoveryError("Audio already in use") }
        let clip = try inspect(path)
        guard clip.size >= 3200 else { throw RecoveryError("Need at least 100 ms of audio") }
        try clip.file.seek(toOffset: 0)
        let child = Process()
        let output = Pipe()
        child.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/kks-recent")
        child.arguments = ["--desktop-recover"]
        child.standardInput = clip.file
        child.standardOutput = output
        child.standardError = FileHandle.nullDevice
        var env = ProcessInfo.processInfo.environment
        env.removeValue(forKey:"KKS_MOUTH_TOKEN")
        env.removeValue(forKey:remote ? "KKS_VOICE_TOKEN" : "KKS_VOICE_TUNNEL_TOKEN")
        env["KKS_DICTATION"] = remote ? "remote" : "local"
        if remote { env["KKS_VOICE_TUNNEL_PORT"] = env["KKS_VOICE_TUNNEL_PORT"] ?? "47443" }
        env["KKS_VOICE_CHANNELS"] = "text"
        env.removeValue(forKey: "KKS_CONSENTED_VOICES")
        child.environment = env
        try child.run()
        workers[path] = child
        let timeout = DispatchWorkItem { [weak child] in
            if let child, child.isRunning { child.terminate() }
        }
        timeouts[path] = timeout
        queue.asyncAfter(deadline: .now() + .seconds(max(180, 2 * clip.size / 32000 + 120)), execute: timeout)
        DispatchQueue.global(qos: .utility).async { [self] in
            let result = Result<String, Error> {
                let bytes = try output.fileHandleForReading.readToEnd() ?? Data()
                child.waitUntilExit()
                guard child.terminationStatus == 0, let event = try? JSONDecoder().decode(Reading.self, from: bytes)
                else { throw RecoveryError("Transcription interrupted") }
                guard event.kind == "final" else { throw RecoveryError(event.text) }
                return event.text
            }
            queue.async { [self] in
                guard workers[path] === child else {
                    DispatchQueue.main.async { completion(.failure(RecoveryError("Recovery audio removed"))) }
                    return
                }
                timeouts.removeValue(forKey: path)?.cancel()
                workers.removeValue(forKey: path)
                DispatchQueue.main.async { completion(result) }
            }
        }
    }
}
