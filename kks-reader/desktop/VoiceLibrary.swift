import Foundation

// A managed reference is distinct from a local, per-item display label.
// Never modify an imported list. Only remove files created by this app.
@MainActor enum VoiceLibrary {
    struct Issue: LocalizedError {
        var why:String
        init(_ why:String) { self.why = why }
        var errorDescription:String? { why }
    }
    static var folder:URL {
        FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".local/state/kks-reader/voice-references",isDirectory:true)
    }
    static var list: URL { folder.appendingPathComponent("names.tsv") }
    static var entries: [(String,String)] {
        guard let text = try? String(contentsOf:list,encoding:.utf8) else { return [] }
        return text.split(separator:"\n").compactMap {
            let pair = $0.split(separator:"\t")
            guard pair.count == 2, pair[1].hasSuffix(".wav"), UUID(uuidString:String(pair[1].dropLast(4))) != nil else { return nil }
            return (String(pair[0]),String(pair[1]))
        }
    }
    private static func publish(_ rows:[(String,String)]) throws {
        let body = rows.map { "\($0.0)\t\($0.1)\n" }.joined()
        try Data(body.utf8).write(to:list,options:.atomic)
        UserDefaults.standard.set(rows.isEmpty ? "" : list.path,forKey:"speakerReferences")
    }
    static func save(_ clip:VoiceClip,name:String) throws {
        let clean = name.trimmingCharacters(in:.whitespacesAndNewlines)
        let existing = UserDefaults.standard.string(forKey:"speakerReferences") ?? ""
        guard existing.isEmpty || existing == list.path else { throw Issue("Remove the imported list in Speakers settings first.") }
        guard (64000...96000).contains(clip.samples.count), clip.samples.count % 2 == 0,
              !clean.hasPrefix("#"), (1...64).contains(clean.utf8.count), clean.rangeOfCharacter(from:.controlCharacters) == nil else {
            throw Issue("Use a short name and a 2–3 second selection.")
        }
        let rows = entries
        guard rows.count < 4, !rows.contains(where:{ $0.0.caseInsensitiveCompare(clean) == .orderedSame }) else {
            throw Issue("Use up to four distinct names. Remove an old voice in Speakers settings to replace it.")
        }
        try FileManager.default.createDirectory(at:folder,withIntermediateDirectories:true,attributes:[.posixPermissions:0o700])
        let id = UUID().uuidString + ".wav"
        let url = folder.appendingPathComponent(id)
        try clip.wave.write(to:url,options:.atomic)
        do { try publish(rows+[(clean,id)]) }
        catch { try? FileManager.default.removeItem(at:url); throw error }
    }
    static func forget(_ id:String) throws {
        let rows = entries
        guard rows.contains(where:{ $0.1 == id }) else { return }
        let url = folder.appendingPathComponent(id)
        if FileManager.default.fileExists(atPath:url.path) { try FileManager.default.removeItem(at:url) }
        try publish(rows.filter { $0.1 != id })
    }
}
