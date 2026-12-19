// Compile with desktop/{Worker,EventPipe,TakeAudio}.swift. Run from kks-reader.
// Only generated PCM, no devices, services, clipboard or real session data.
import Foundation

@main @MainActor
struct RecoveryAudioTrial {
    static func drain() async {
        await withCheckedContinuation { done in TakeAudio.drain { done.resume() } }
    }

    static func main() async throws {
        let fs = FileManager.default
        let root = URL(fileURLWithPath: "target/measure/take-audio/" + UUID().uuidString, isDirectory: true)
        defer { try? fs.removeItem(at: root) }
        let id = UUID()
        let path = root.appendingPathComponent(id.uuidString + ".pcm")
        let data = Data((0..<3200).map { UInt8($0 % 249) })
        func pcm(_ offset: Int) -> Reading {
            Reading(kind: "pcm", text: data.base64EncodedString(), original: "", level: offset)
        }
        let disabled = TakeAudio(directory: root, id: id, minutes: 0)
        try disabled.accept(pcm(0))
        disabled.close()
        await drain()
        precondition(!fs.fileExists(atPath: path.path))
        var failures: [String] = []
        let first = TakeAudio(directory: root, id: id, minutes: 15)
        first.failed = { failures.append($0) }
        try first.accept(pcm(0))
        try first.accept(pcm(1600))
        first.close()
        let second = TakeAudio(directory: root, id: id, minutes: 15)
        second.failed = { failures.append($0) }
        try second.accept(pcm(0))
        do { try second.accept(pcm(1601)); fatalError("gap accepted") } catch {}
        try second.accept(pcm(1600))
        second.close()
        await drain()
        if let message = failures.first { fatalError(message) }
        let saved = try Data(contentsOf: path)
        precondition(saved.prefix(8) == Data([75,75,83,49,15,0,0,0]))
        precondition(saved.dropFirst(8) == data + data + data)
        precondition(TakeAudio.available(directory: root, id: id))
        let mode = try fs.attributesOfItem(atPath: path.path)[.posixPermissions] as! NSNumber
        let permissions = try fs.attributesOfItem(atPath: root.path)[.posixPermissions] as! NSNumber
        precondition(mode.intValue == 0o600 && permissions.intValue == 0o700)
        precondition(TakeAudio.setKept(true, directory: root, id: id))
        precondition(TakeAudio.isKept(directory: root, id: id))
        let old = [FileAttributeKey.modificationDate: Date(timeIntervalSinceNow: -4000)]
        try fs.setAttributes(old, ofItemAtPath: path.path)
        TakeAudio.prune(directory: root)
        await drain()
        precondition(TakeAudio.available(directory: root, id: id))
        precondition(TakeAudio.setKept(false, directory: root, id: id, minutes: 1))
        precondition(!TakeAudio.isKept(directory: root, id: id))
        try fs.setAttributes(old, ofItemAtPath: path.path)
        precondition(!TakeAudio.available(directory: root, id: id))
        TakeAudio.prune(directory: root)
        await drain()
        precondition(!fs.fileExists(atPath: path.path))
        let last = TakeAudio(directory: root, id: id, minutes: 15)
        try last.accept(pcm(0))
        last.close()
        await drain()
        precondition(TakeAudio.available(directory: root, id: id))
        TakeAudio.remove(directory: root, id: id)
        await drain()
        precondition(!fs.fileExists(atPath: path.path))
        let expiryTest = TakeAudio(directory: root, id: id, minutes: 1)
        try expiryTest.accept(pcm(0))
        expiryTest.close()
        await drain()
        try fs.setAttributes([.modificationDate: Date(timeIntervalSinceNow: -59.7)], ofItemAtPath: path.path)
        TakeAudio.prune(directory: root)
        await drain()
        precondition(TakeAudio.available(directory: root, id: id))
        try await Task.sleep(for: .seconds(1))
        await drain()
        precondition(!fs.fileExists(atPath: path.path))
        print("PCM resume and gap, disabled capture, owner-only permissions, expiry on launch and while active, keep, unkeep and delete passed")
    }
}
