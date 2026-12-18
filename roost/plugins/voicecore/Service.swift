// No transcript metadata, cookies or automatic redirects on either stream.
import Foundation

struct VoiceFailure: Error {
    let message: String
    init(_ message: String) { self.message = message }
}

func note(_ message: String) {
    FileHandle.standardError.write(Data((message + "\n").utf8))
}

struct Service {
    let mouth: URL
    let ears: URL
    let shared: Bool
    let style: String?
    let speed: Double?

    init(operation: String? = nil) throws {
        let env = ProcessInfo.processInfo.environment
        let file = Bundle.main.executableURL!.deletingLastPathComponent()
            .appendingPathComponent("roost-voicecore.json")
        var local = [String: String]()
        if FileManager.default.fileExists(atPath: file.path) {
            guard let values = try? JSONDecoder().decode([String: String].self, from: Data(contentsOf: file))
            else { throw VoiceFailure("Invalid roost-voicecore.json beside the helper") }
            local = values
        }
        func origin(_ key: String, _ port: Int) throws -> URL {
            let name = "ROOST_\(key.uppercased())"
            // Unused routes must not block the selected helper. Check and
            // verify deliberately exercise both endpoints.
            let unused = key == "mouth" ? operation == "dictate" : operation == "read" || operation == "voices"
            let raw = (unused ? nil : env[name] ?? local[key]) ?? "ws://127.0.0.1:\(port)"
            guard let url = URL(string: raw), ["ws", "wss"].contains(url.scheme),
                  url.host?.isEmpty == false, url.user == nil, url.password == nil,
                  url.fragment == nil, url.query == nil, url.path.isEmpty || url.path == "/"
            else { throw VoiceFailure("\(name) needs a ws:// or wss:// origin without a path") }
            return url
        }
        mouth = try origin("mouth", 8088)
        ears = try origin("ears", 8090)
        shared = env["ROOST_VOICECORE"] == "shared"
        style = env["ROOST_VOICE_STYLE"] ?? local["style"]
        if operation != "dictate", let raw = env["ROOST_VOICE_SPEED"] ?? local["speed"] {
            guard let value = Double(raw), value.isFinite, value > 0 else {
                throw VoiceFailure("ROOST_VOICE_SPEED must be a positive number")
            }
            speed = value
        } else { speed = nil }
    }

    var recognition: URL {
        ears.appendingPathComponent(shared ? "v1/stream" : "v1/private/stream")
    }

    func voices() async throws -> [String] {
        let url = mouth.appendingPathComponent("v1/audio/voices")
        guard var parts = URLComponents(url: url, resolvingAgainstBaseURL: false) else {
            throw VoiceFailure("Invalid mouth address")
        }
        parts.scheme = mouth.scheme == "wss" ? "https" : "http"
        let session = Transport.session()
        defer { session.invalidateAndCancel() }
        let (bytes, response) = try await session.bytes(from: parts.url!)
        guard (response as? HTTPURLResponse)?.statusCode == 200 else {
            throw VoiceFailure("VoiceCore mouth did not return a voice list")
        }
        var data = Data()
        for try await byte in bytes {
            guard data.count < 256 * 1024 else { throw VoiceFailure("Voice list too large") }
            data.append(byte)
        }
        struct List: Decodable { let voices: [String] }
        let names = try JSONDecoder().decode(List.self, from: data).voices
        let safe = names.filter { !$0.isEmpty && $0.utf8.count < 128 && !$0.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains) }
        guard !safe.isEmpty else { throw VoiceFailure("No voices available") }
        return safe
    }
}

private final class Transport: NSObject, URLSessionTaskDelegate {
    static func session() -> URLSession {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 12
        config.timeoutIntervalForResource = 1800
        config.urlCache = nil
        config.httpCookieStorage = nil
        config.urlCredentialStorage = nil
        return URLSession(configuration: config, delegate: Transport(), delegateQueue: nil)
    }

    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}

struct Control: Decodable {
    let type: String
    let id: Int?
    let sample_rate: Int?
    let channels: Int?
    let format: String?
    let bytes: Int?
    let text: String?
    let model: String?
    let isPrivate: Bool?
    enum CodingKeys: String, CodingKey {
        case type, id, sample_rate, channels, format, bytes, text, model
        case isPrivate = "private"
    }
}

final class Link {
    private let session = Transport.session()
    let socket: URLSessionWebSocketTask

    init(_ url: URL) {
        socket = session.webSocketTask(with: url)
        socket.maximumMessageSize = 4 * 1024 * 1024
        socket.resume()
    }

    func close() {
        socket.cancel(with: .normalClosure, reason: nil)
        session.invalidateAndCancel()
    }

    func deadline(_ seconds: Int) -> DispatchWorkItem {
        let timer = DispatchWorkItem { [weak self] in self?.socket.cancel() }
        DispatchQueue.global().asyncAfter(deadline: .now() + .seconds(seconds), execute: timer)
        return timer
    }

    func send<T: Encodable>(_ value: T) async throws {
        let data = try JSONEncoder().encode(value)
        try await socket.send(.string(String(decoding: data, as: UTF8.self)))
    }

    func control(_ frame: URLSessionWebSocketTask.Message) throws -> Control {
        guard case .string(let text) = frame, text.utf8.count <= 128 * 1024,
              let event = try? JSONDecoder().decode(Control.self, from: Data(text.utf8)) else {
            throw VoiceFailure("Invalid VoiceCore control frame")
        }
        return event
    }
}
