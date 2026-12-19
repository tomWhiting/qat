// Synthetic fixtures only. Run from kks-reader/desktop with
// swiftc -swift-version 6 -warnings-as-errors -parse-as-library -module-cache-path ../target/measure/attachment-test/modules TakeAttachments.swift WorkspacePanel.swift Glass.swift LiveGlass.swift ClipboardPolicy.swift ../../research/dictation-attachments.swift -o ../target/measure/attachment-test/trial
// ../target/measure/attachment-test/trial
import AppKit

@main
struct AttachmentTrial {
    static func refuses(_ expected: String, _ body: () throws -> Void) {
        do { try body(); fatalError("accepted invalid reference: \(expected)") }
        catch { precondition(error.localizedDescription.contains(expected), error.localizedDescription) }
    }

    static func main() throws {
        let root = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
            .appendingPathComponent("trial-" + UUID().uuidString)
        let fm = FileManager.default
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let a = root.appendingPathComponent("long name 🚂.txt")
        let b = root.appendingPathComponent("second.txt")
        let quote = "One station🚂\r\nAnother station🚂"
        try Data(quote.utf8).write(to: a)
        try Data("B".utf8).write(to: b)
        let urls = try TakeReference.paths("\"\(a.path)\"\r\n\(b.absoluteString)")
        let refs = try TakeReference.files(urls)
        try TakeReference.validate(refs)
        precondition(refs.count == 2 && refs[0].text == quote && refs[1].text == "B")
        try Data("Changed".utf8).write(to: a)
        try fm.removeItem(at: b)
        let snapshots = try JSONDecoder().decode([TakeReference].self, from: JSONEncoder().encode(refs))
        precondition(snapshots == refs)
        let ref = snapshots[0]
        let range = (quote as NSString).range(of: "station🚂", options: .backwards)
        let part = ref.excerpt(range)!
        precondition(part.offset == range.location && part.length == range.length && part.origin == a.absoluteString)
        precondition(part.text == "station🚂" && part.id != ref.id && !part.title.contains("long name"))
        precondition(part.excerpt(NSRange(location: 7, length: 2))?.offset == range.location + 7)
        precondition(part.excerpt(NSRange(location: 7, length: 1)) == nil)
        precondition(part.excerpt(NSRange(location: 0, length: 0)) == nil)
        refuses("Can’t open") { _ = try TakeReference.files([a,b]) }
        refuses("regular file") { _ = try TakeReference.files([root]) }
        refuses("absolute path") { _ = try TakeReference.paths("https://example.invalid") }
        refuses("absolute path") { _ = try TakeReference.paths("file.txt") }
        refuses("12") { _ = try TakeReference.paths(Array(repeating:a.path, count:13).joined(separator:"\n")) }
        refuses("12") { try TakeReference.validate(Array(repeating:part, count:13)) }
        try fm.createSymbolicLink(at: b, withDestinationURL: a)
        refuses("Can’t open") { _ = try TakeReference.files([b]) }
        try fm.removeItem(at: b)
        for invalid in [Data(), Data([32]), Data([0,65]), Data([255])] {
            try invalid.write(to: a)
            refuses("UTF-8") { _ = try TakeReference.files([a]) }
        }
        try Data(repeating: 65, count: TakeReference.limit).write(to: a)
        let full = try TakeReference.files([a])
        try TakeReference.validate(full)
        refuses("128 KiB") { try TakeReference.validate(full + [part]) }
        refuses("128 KiB") { _ = try TakeReference.files([a, a]) }
        print("Attachment snapshots, path forms, UTF-16 excerpts, invalid sources and count/size limits passed.")
    }
}
