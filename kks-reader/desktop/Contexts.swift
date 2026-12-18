import AppKit

struct Passage: Codable, Equatable {
    var offset: Int
    var length: Int
    var quote: String
    var range: NSRange { NSRange(location: offset, length: length) }

    init?(_ range: NSRange, in text: String) {
        guard range.length > 0, range.length <= 8192, Range(range, in: text) != nil else { return nil }
        offset = range.location
        length = range.length
        quote = (text as NSString).substring(with: range)
    }

    func matches(_ text: String) -> Bool {
        guard offset >= 0, length >= 0, offset <= text.utf16.count,
              length <= text.utf16.count - offset, Range(range, in: text) != nil else { return false }
        return (text as NSString).substring(with: range).utf16.elementsEqual(quote.utf16)
    }
}

struct Annotation: Codable, Identifiable {
    let id: UUID
    let passage: Passage?
    let body: String
    let target: UUID?
}

struct Material: Codable, Identifiable {
    let id: UUID
    let source: String
    let date: Date
    let text: String
    var media: String?
    var manualKeepOnly: Bool?
    var voice: VoiceClip?
    var annotations: [Annotation] = []

    init(_ text: String, from source: String, id: UUID = UUID(), media: String? = nil) {
        self.id = id
        self.source = source
        self.text = text
        self.date = Date()
        self.media = media
    }

    var label: String {
        String(text.prefix(100)).split(whereSeparator: \.isWhitespace).joined(separator: " ")
    }

    var tags: [String] {
        Array(Set(annotations.flatMap { $0.body.split(whereSeparator: \.isWhitespace)
            .filter { $0.hasPrefix("#") && $0.count > 1 }.map(String.init) })).sorted()
    }
}

struct MessageFile: Decodable, Sendable {
    let path: String
    let label: String
}

struct WorkspaceError: LocalizedError {
    let message: String
    init(_ text: String) { message = text }
    var errorDescription: String? { message }
}

/// Explicit keeps and documents read aloud go to disk. A pair of linked snapshots and its edge
/// share a single atomic replacement. No location-dependent IDs.
@MainActor
final class Contexts {
    private(set) var saved: [Material] = []
    private(set) var recent: [Material] = []
    private(set) var files: [MessageFile] = []
    private(set) var ready = false
    var update: (() -> Void)?
    var problem: ((String) -> Void)?
    private var watch: Timer?
    private var expiry: Task<Void, Never>?
    private var change = 0
    private var loadingFiles = false
    private var lastRefresh: Date?
    private enum Edit {
        case save([Material], () -> Void)
        case remove(Material)
    }
    private var writing = false
    private var loading = false
    private var afterDrain: ((Bool) -> Void)?
    var hasPendingWrites: Bool { writing || !edits.isEmpty || !pendingKeeps.isEmpty }

    func whenDrained(_ done: @escaping (Bool) -> Void) {
        if hasPendingWrites { afterDrain = done } else { done(true) }
    }

    func cancelDrainNotification() { afterDrain = nil }

    private func notifyIfDrained() {
        guard !hasPendingWrites else { return }
        let action = afterDrain
        afterDrain = nil
        action?(true)
    }

    private func saveFailed(_ reason: String) {
        let action = afterDrain
        afterDrain = nil
        action?(false)
        problem?(reason)
    }

    private var edits = [Edit]()
    private var pendingKeeps = Set<UUID>()
    let root: URL
    private var index: URL { root.appendingPathComponent("library.json") }
    var tracking: Bool { watch != nil }

    init(root: URL? = nil) {
        let env = ProcessInfo.processInfo.environment
        let state = env["XDG_STATE_HOME"].flatMap { $0.hasPrefix("/") ? URL(fileURLWithPath: $0) : nil }
            ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".local/state")
        self.root = root ?? state.appendingPathComponent("kks-reader/workspace")
    }

    func load() {
        guard !ready, !loading else { return }
        loading = true
        let url = index
        Task {
            defer { loading = false; notifyIfDrained() }
            do {
                saved = try await Task.detached(priority: .utility) {
                    guard FileManager.default.fileExists(atPath: url.path) else { return [Material]() }
                    let data = try Self.bounded(url, limit: 32 * 1024 * 1024)
                    return try JSONDecoder().decode([Material].self, from: data)
                }.value
                ready = true
                drain()
                update?()
            } catch {
                edits.removeAll()
                pendingKeeps.removeAll()
                saveFailed("Library could not be loaded. Saves disabled.")
            }
        }
    }

    nonisolated static func bounded(_ url: URL, limit: Int) throws -> Data {
        let values = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true,
              let size = values.fileSize, size <= limit else { throw WorkspaceError("Unavailable or too large") }
        let file = try FileHandle(forReadingFrom: url)
        defer { try? file.close() }
        let bytes = try file.read(upToCount: limit + 1) ?? Data()
        guard bytes.count == size else { throw WorkspaceError("File changed. Reload history.") }
        return bytes
    }

    func loadFiles(force: Bool = false) {
        guard !loadingFiles else { return }
        if !force, let lastRefresh, lastRefresh.timeIntervalSinceNow > -60 { return }
        loadingFiles = true
        Task {
            defer { loadingFiles = false }
            do {
                files = try await Task.detached(priority: .utility) {
                    let data = try Helper.collect("kks-reader", arguments: ["desktop-history"], limit: 2_097_152)
                    return try data.split(separator: 10).map { try JSONDecoder().decode(MessageFile.self, from: $0) }
                }.value
                lastRefresh = Date()
                update?()
            } catch { problem?("Couldn’t load KKS history") }
        }
    }

    func find(_ id: UUID) -> Material? {
        saved.first { $0.id == id } ?? recent.first { $0.id == id }
    }

    func add(_ value: Material) {
        guard value.text.utf8.count <= 1_048_576 else { problem?("Item exceeds 1 MiB"); return }
        recent.insert(value, at: 0)
        prune()
    }

    func clearRecent() { recent.removeAll(); prune() }

    func prune() {
        expiry?.cancel()
        let now = Date()
        var bytes = 0
        recent = Array(recent.lazy.filter {
            let age = now.timeIntervalSince($0.date)
            return age >= 0 && age < 1800
        }.prefix(100).prefix {
            bytes += $0.text.utf8.count + ($0.voice?.samples.count ?? 0)
            return bytes <= 8 * 1024 * 1024
        })
        if !pendingKeeps.isEmpty { pendingKeeps.formIntersection(recent.map(\.id)) }
        update?()
        if let last = recent.last {
            let wait = max(0.1, 1800 + last.date.timeIntervalSinceNow)
            expiry = Task { [weak self] in
                do { try await Task.sleep(for: .seconds(wait)) } catch { return }
                self?.prune()
            }
        }
    }

    // Queue only the identity until initial load or a previous atomic write
    // finishes. Read the latest version so a note can never be overwritten.
    func keepOnRead(_ value: Material) {
        guard ready || loading, UserDefaults.standard.object(forKey: "keepReadings") as? Bool != false,
              value.voice == nil, value.media == nil, value.manualKeepOnly != true,
              !saved.contains(where: { $0.id == value.id }) else { return }
        pendingKeeps.insert(value.id)
        drain()
    }

    // Apply each user action to the last successful snapshot. A removal
    // during an automatic keep must also remove the about-to-be-kept ID.
    func save(_ items: [Material], done: @escaping () -> Void = {}) {
        enqueue(.save(items, done))
    }

    func remove(_ item: Material) {
        enqueue(.remove(item))
    }

    private func enqueue(_ edit: Edit) {
        guard ready || loading, edits.count < 16 else { saveFailed("Library unavailable. Try again."); return }
        edits.append(edit)
        drain()
    }

    private func drain() {
        guard ready, !writing else { return }
        defer { notifyIfDrained() }
        while !edits.isEmpty {
            switch edits.removeFirst() {
            case let .save(items, done):
                saveNow(items, done: done)
            case let .remove(item): removeNow(item)
            }
            if writing { return }
        }
        guard !pendingKeeps.isEmpty else { return }
        let records = recent.filter { pendingKeeps.contains($0.id) }
        pendingKeeps.removeAll()
        if !records.isEmpty { write(records + saved, done: {}) }
    }

    private func saveNow(_ items: [Material], done: @escaping () -> Void) {
        // An edit may have waited behind a deletion or another annotation.
        // Never resurrect removed items, lose notes or reinstate a stale link.
        let ids = Set(items.map(\.id))
        for item in items {
            guard let current = find(item.id),
                  item.annotations.starts(with: current.annotations, by: { $0.id == $1.id && $0.target == $1.target }),
                  item.annotations.compactMap(\.target).allSatisfy({ ids.contains($0) || find($0) != nil })
            else { saveFailed("Item changed. Try again."); return }
        }
        write(items.reversed() + saved.filter { !ids.contains($0.id) }, done: done)
    }

    private func removeNow(_ item: Material) {
        pendingKeeps.remove(item.id)
        if !saved.contains(where: { $0.id == item.id }) {
            recent.removeAll { $0.id == item.id }
            prune()
            return
        }
        var next = saved.filter { $0.id != item.id }
        for i in next.indices {
            next[i].annotations = next[i].annotations.compactMap { note in
                guard note.target == item.id else { return note }
                guard !note.body.isEmpty else { return nil }
                return Annotation(id: note.id, passage: note.passage, body: note.body, target: nil)
            }
        }
        write(next) { [weak self] in
            guard let self, let url = self.media(item) else { return }
            do { try FileManager.default.removeItem(at: url) }
            catch { self.saveFailed("Entry removed. Media file remains in workspace.") }
        }
    }

    func media(_ item: Material) -> URL? {
        guard let file = item.media, ["png", "mov"].contains(where: { file == "\(item.id).\($0)" }) else { return nil }
        return root.appendingPathComponent(file)
    }

    private func write(_ next: [Material], done: @escaping () -> Void) {
        writing = true
        let url = index
        Task {
            defer { writing = false; drain() }
            do {
                try await Task.detached(priority: .utility) {
                    try FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                        withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
                    let data = try JSONEncoder().encode(next)
                    guard data.count <= 32 * 1024 * 1024 else { throw WorkspaceError("Library full. Remove a saved item.") }
                    try data.write(to: url, options: .atomic)
                }.value
                saved = next
                let kept = Set(next.map(\.id))
                recent.removeAll { kept.contains($0.id) }
                done()
                prune()
            } catch { saveFailed(error.localizedDescription) }
        }
    }

    func setTracking(_ enabled: Bool) {
        watch?.invalidate()
        watch = nil
        guard enabled else { return }
        change = NSPasteboard.general.changeCount
        // The system pasteboard has no change notification. One inexpensive
        // changeCount read per interval only while the user has opted in.
        let timer = Timer(timeInterval: 0.65, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.poll() }
        }
        timer.tolerance = 0.15
        RunLoop.main.add(timer, forMode: .common)
        watch = timer
    }

    func poll() {
        let board = NSPasteboard.general
        guard board.changeCount != change else { return }
        change = board.changeCount
        guard !ClipboardPolicy.protectedCopy(board), !ClipboardPolicy.excludedApp(),
              let text = board.string(forType: .string), text.utf8.count <= 1_048_576,
              board.changeCount == change, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              recent.first?.text != text else { return }
        let minimum = min(500, max(0, UserDefaults.standard.integer(forKey: "clipboardMinimum")))
        if minimum > 0 && text.prefix(minimum).count < minimum { return }
        add(Material(text, from: "Clipboard"))
    }

    func copy(_ text: String) {
        let pasteboard = NSPasteboard.general
        pasteboard.clearContents()
        if !pasteboard.setString(text, forType: .string) { problem?("Couldn’t copy") }
        change = pasteboard.changeCount
    }
}
