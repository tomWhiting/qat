// Exercise the actual worker receive path without starting capture.
import Foundation

@main @MainActor
struct PipeTrial {
    @MainActor final class Events {
        var seen = [Int]()
        var message: String?
    }
    static func main() async throws {
        signal(SIGPIPE, SIG_IGN)
        let worker = Worker()
        var failures = 0
        func bytes(_ text: String) throws -> Data {
            try JSONSerialization.data(withJSONObject: ["kind": "draft", "text": text, "original": "", "level": 0])
        }
        @MainActor func run(_ title: String, _ lines: Data, lengths: [Int], rejected: Bool) async throws {
            let pipe = Pipe()
            let output = Events()
            worker.onReading = { output.seen.append($0.text.utf8.count) }
            worker.onEnd = { output.message = $0 }
            worker.receive(from: pipe.fileHandleForReading)
            let writer = pipe.fileHandleForWriting
            DispatchQueue.global().async {
                try? writer.write(contentsOf: lines)
                try? writer.close()
            }
            for _ in 0..<500 where output.message == nil { try await Task.sleep(for: .milliseconds(10)) }
            let ok = output.seen == lengths && output.message == (rejected ? "Couldn’t read the transcript" : "Voice connection closed")
            print(ok ? "PASS" : "FAIL", title, output.seen.count, output.message ?? "timeout")
            if !ok { failures += 1 }
        }
        let prefix = try bytes("First 🪐") + Data([10])
        let next = try bytes("Next")
        try await run("two rows", prefix + next + Data([10]), lengths: [10,4], rejected: false)
        try await run("cut final row", prefix + next.dropLast(), lengths: [10], rejected: true)
        try await run("malformed row", prefix + Data("!\n".utf8), lengths: [10], rejected: true)
        var burst = Data()
        let counts = Array(1...160)
        for n in counts {
            burst += try bytes(String(repeating: "a", count: n))
            burst.append(10)
        }
        try await run("ordered burst beyond queue capacity", burst, lengths: counts, rejected: false)
        let size = 4 * 1024 * 1024 - (try bytes("")).count - 1
        let full = try bytes(String(repeating: "A", count: size))
        try await run("maximum row followed by another", prefix + full + Data([10]) + prefix,
                      lengths: [10, size, 10], rejected: false)
        try await run("over limit", full + Data([32,10]), lengths: [], rejected: true)
        if failures > 0 { exit(1) }
    }
}
