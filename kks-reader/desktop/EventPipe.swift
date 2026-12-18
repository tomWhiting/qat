import Foundation
import Darwin

/// Read the helpers' newline-delimited JSON off the main actor. One POSIX
/// read delivers what is ready, even if a draft is only a few bytes long.
/// The byte limit applies to one event, including its terminating newline.
enum EventPipe {
    static func read<Event: Decodable & Sendable>(
        _ pipe: FileHandle, limit: Int,
        deliver: @escaping @MainActor @Sendable (Event) -> Void
    ) throws {
        let decoder = JSONDecoder()
        let slots = DispatchSemaphore(value: 16)
        var pending = Data()
        var chunk = [UInt8](repeating: 0, count: 16384)
        while true {
            let count = chunk.withUnsafeMutableBytes {
                Darwin.read(pipe.fileDescriptor, $0.baseAddress, $0.count)
            }
            if count == 0 {
                guard pending.isEmpty else { throw CocoaError(.fileReadCorruptFile) }
                return
            }
            if count < 0 {
                if errno == EINTR { continue }
                throw CocoaError(.fileReadUnknown)
            }
            var slice = chunk.prefix(count)
            while !slice.isEmpty {
                let end = slice.firstIndex(of: 10) ?? count
                let part = slice[..<end]
                guard part.count < limit - pending.count else { throw CocoaError(.fileReadTooLarge) }
                pending.append(contentsOf: part)
                guard end < count else { break }
                let value = try decoder.decode(Event.self, from: pending)
                pending.removeAll(keepingCapacity: true)
                // A busy workspace must not grow an unbounded queue of
                // audio, text revisions or progress callbacks.
                slots.wait()
                DispatchQueue.main.async {
                    defer { slots.signal() }
                    deliver(value)
                }
                slice = slice[(end + 1)...]
            }
        }
    }
}
