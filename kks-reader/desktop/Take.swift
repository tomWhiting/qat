import Foundation

enum Frequency: String, Codable, CaseIterable, Sendable {
    case off = "Off", chunks = "As I speak", sentences = "Each sentence", paragraphs = "Each paragraph", sections = "Each section", whole = "At finish"
    static let ordered:[Self] = [.chunks,.sentences,.paragraphs,.sections,.whole]
    var destinations:[TakePlacement] {
        switch self {
        case .chunks,.sentences: [.rewrite]
        case .whole: [.separate,.after,.before,.rewrite]
        default: [.rewrite,.after,.before]
        }
    }
    var stage:String {
        switch self {
        case .paragraphs: "Paragraphs"
        case .sections: "Sections"
        case .whole: "Whole document"
        default: rawValue
        }
    }
}

enum TakePlacement: String, Codable, Sendable, CaseIterable {
    case rewrite = "Rewrite in order", before = "Above text", after = "Below text", separate = "Separate version from original"
    var label:String {
        switch self {
        case .rewrite: "Transform"
        case .before: "Prepend"
        case .after: "Append"
        case .separate: "New version"
        }
    }
    var added: Bool { self == .before || self == .after }
}

struct TakePass: Identifiable, Codable, Sendable, Equatable {
    var id = UUID()
    var rule: TakeRule
    var placement: TakePlacement
    var suspended: Frequency?
    var paragraphCount:Int?
    var groupSize:Int { rule.when == .paragraphs ? min(50,max(1,paragraphCount ?? 1)) : 1 }
    // UTF-16 boundary in the working transcript.
    var cursor = 0
    var result = ""
    var complete = false
    var handEdited: Bool?
    mutating func reset() { handEdited = nil; cursor = 0; result = ""; complete = false }
}

func assemble(_ parts: [String]) -> String {
    parts.filter { !$0.isEmpty }.joined(separator: "\n\n")
}

extension Array where Element == TakePass {
    func joined(at position: TakePlacement) -> String {
        assemble(compactMap { $0.placement == position && $0.suspended == nil ? $0.result : nil })
    }
}

struct TakeVersion: Identifiable, Codable, Sendable {
    var id = UUID()
    var date = Date()
    var parent: UUID?
    var title: String
    var text: String
    var appendix: String
    var instruction: String
    var references: [UUID]
    var system = ""
    var selection: NSRange?
    var spokenLength: Int?
    var passes: [TakePass]?
    var protectedRanges: [NSRange]?
    var combined: String { assemble([passes?.joined(at: .before) ?? "", text, appendix]) }
}

struct Take: Identifiable, Codable, Sendable {
    var id = UUID()
    var date = Date()
    var modified = Date()
    var source: String
    var original = ""
    var versions = [TakeVersion]()
    var head: UUID?
    var refs = [TakeReference]()
    var attached = [UUID]()
    var interrupted = true
    var modelOverride: String?
    var rewrite = TakeRule.clean
    var append = TakeRule.points
    var text = ""
    var appendix = ""
    var passes: [TakePass]?
    var protectedRanges: [NSRange]?
    var combined: String { assemble([passes?.joined(at: .before) ?? "", text, appendix]) }
    var current: TakeVersion? { versions.last { $0.id == head } }
    var visibleRefs: [TakeReference] { attached.compactMap { key in refs.first { $0.id == key } } }

    mutating func attach(_ items: [TakeReference]) {
        for item in items where !refs.contains(where: { $0.id == item.id }) { refs.append(item) }
        attached = items.map(\.id)
    }

    mutating func snapshot(_ title: String, instruction: String = "", system: String = "",
                           selection: NSRange? = nil, force: Bool = false) {
        guard !text.isEmpty || !appendix.isEmpty || !original.isEmpty else { return }
        if !force, let version = current, version.text == text, version.appendix == appendix,
           version.references == attached, version.passes == passes, version.protectedRanges == protectedRanges, instruction.isEmpty { return }
        let next = TakeVersion(parent: head, title: title, text: text, appendix: appendix,
                               instruction: instruction, references: attached, system: system, selection: selection, spokenLength: original.utf16.count, passes: passes, protectedRanges: protectedRanges)
        versions.append(next)
        head = next.id
    }

    mutating func select(_ version: TakeVersion?, reverting: Bool = false) {
        text = version?.text ?? original
        appendix = version?.appendix ?? ""
        passes = version?.passes
        protectedRanges = version?.protectedRanges
        if let version { attached = version.references }
        if reverting { snapshot("Restored · " + (version?.title ?? "Original"), force: true) }
        else { head = version?.id }
    }

    mutating func alternative(_ value: String, title: String, parent: UUID?) {
        guard !value.isEmpty, value != text, value != original else { return }
        versions.append(TakeVersion(parent: parent, title: title, text: value, appendix: "",
                                    instruction: "", references: attached))
    }
}

// The mutable working document is checkpointed independently of named versions.
// File replacement and deletion share one ordered queue. Only the newest queued
// checkpoint for a take is needed while a slower write is in flight.
@MainActor
final class TakeStore {
    let directory: URL
    var audio: URL { directory.appendingPathComponent("audio", isDirectory: true) }
    private let io = DispatchQueue(label: "kks.dictation.history", qos: .utility)
    private var pending = [UUID: Take]()
    private var loading = false
    private var writing = Set<UUID>()
    private var deleted = Set<UUID>()
    private(set) var takes = [Take]()
    private var failures = Set<UUID>()
    var changed: (() -> Void)?
    var problem: ((String) -> Void)?
    private var days: Int { max(0, UserDefaults.standard.integer(forKey: "takeDays")) }
    private var timer: Task<Void, Never>?

    init(root: URL? = nil) {
        let state = ProcessInfo.processInfo.environment["XDG_STATE_HOME"]
            .flatMap { $0.hasPrefix("/") ? URL(fileURLWithPath: $0) : nil }
            ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".local/state")
        directory = root ?? state.appendingPathComponent("kks-reader/dictations", isDirectory: true)
    }
    func load() {
        loading = true
        let folder = directory
        io.async {
            let fm = FileManager.default
            var loaded = [Take]()
            var unreadable = false
            if fm.fileExists(atPath: folder.path) {
                do {
                    for file in try fm.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil) where file.pathExtension == "take" {
                        do {
                            let attrs = try file.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
                            guard attrs.isRegularFile == true, attrs.isSymbolicLink != true else { continue }
                            let bytes = try Data(contentsOf: file)
                            var record = try PropertyListDecoder().decode(Take.self, from: bytes)
                            guard record.id.uuidString == file.deletingPathExtension().lastPathComponent else { unreadable = true; continue }
                            // A manual edit can reach disk before its debounced
                            // version, even after recording finished. History
                            // opens the head, so recover the working copy first.
                            // A deliberately selected Original has no head.
                            if record.interrupted || record.head != nil || record.text != record.original ||
                               !record.appendix.isEmpty || record.passes?.contains(where: { !$0.result.isEmpty }) == true {
                                record.snapshot("Recovered draft")
                            }
                            loaded.append(record)
                        } catch { unreadable = true }
                    }
                } catch { unreadable = true }
            }
            let restored = loaded.sorted { $0.modified > $1.modified }
            DispatchQueue.main.async { [restored, unreadable] in
                self.loading = false
                let existing = Set(self.takes.map(\.id)).union(self.deleted)
                self.takes += restored.filter { !existing.contains($0.id) }
                self.deleted.removeAll()
                self.expire()
                if unreadable { self.problem?("Couldn’t open some dictations. Their files are unchanged.") }
            }
        }
    }
    func save(_ take: Take) {
        var copy = take
        copy.modified = Date()
        takes.removeAll { $0.id == copy.id }
        takes.insert(copy, at: 0)
        pending[copy.id] = copy
        write(copy.id)
        changed?()
    }
    private func write(_ id: UUID) {
        guard !writing.contains(id), let take = pending.removeValue(forKey: id) else { return }
        writing.insert(id)
        let folder = directory
        io.async {
            var failure: String?
            do {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true,
                                                        attributes: [.posixPermissions: 0o700])
                let url = folder.appendingPathComponent(id.uuidString + ".take")
                let bytes = try PropertyListEncoder().encode(take)
                try bytes.write(to: url, options: .atomic)
                try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
            } catch { failure = error.localizedDescription }
            DispatchQueue.main.async { [failure] in
                self.writing.remove(id)
                if let failure, self.takes.contains(where: { $0.id == id }) {
                    if self.failures.insert(id).inserted { self.problem?("Draft in memory only. " + failure) }
                } else { self.failures.remove(id) }
                self.write(id)
            }
        }
    }
    func remove(_ id: UUID) {
        if loading { deleted.insert(id) }
        pending.removeValue(forKey: id)
        failures.remove(id)
        let file = directory.appendingPathComponent(id.uuidString + ".take")
        let saved = takes.first { $0.id == id }
        takes.removeAll { $0.id == id }
        changed?()
        io.async {
            do {
                if FileManager.default.fileExists(atPath: file.path) { try FileManager.default.removeItem(at: file) }
            } catch {
                DispatchQueue.main.async {
                    if let saved { self.takes.append(saved) }
                    self.changed?()
                    self.problem?("Couldn’t delete dictation.")
                }
            }
        }
    }
    var onExpire: ((UUID) -> Void)?
    var active: UUID?
    func expire() {
        timer?.cancel()
        if days > 0 {
            let span = TimeInterval(days) * 86400
            for item in takes where item.id != active && -item.modified.timeIntervalSinceNow >= span {
                onExpire?(item.id)
                remove(item.id)
            }
            if let next = takes.last(where: { $0.id != active }) {
                let delay = max(1, span + next.modified.timeIntervalSinceNow)
                timer = Task { [weak self] in
                    do { try await Task.sleep(for: .seconds(delay)) } catch { return }
                    self?.expire()
                }
            }
        }
        changed?()
    }

    func drain(_ completion: @escaping @MainActor @Sendable (Bool) -> Void) {
        for id in failures {
            if let value = takes.first(where: { $0.id == id }) { pending[id] = value; write(id) }
        }
        barrier(completion)
    }
    private func barrier(_ completion: @escaping @MainActor @Sendable (Bool) -> Void) {
        io.async {
            DispatchQueue.main.async {
                if self.writing.isEmpty && self.pending.isEmpty { completion(self.failures.isEmpty) }
                else { self.barrier(completion) }
            }
        }
    }
}
