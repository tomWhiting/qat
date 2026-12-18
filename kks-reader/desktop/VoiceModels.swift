import Foundation

struct VoiceModels: Decodable, Sendable {
    let words: [String]
    let live: String
    let loading: String?
    let refused: String?
    let runtime: String?

    static func port(remote: Bool) -> UInt16? {
        let env = ProcessInfo.processInfo.environment
        let name = remote ? "KKS_VOICE_TUNNEL_PORT" : "KKS_VOICE_PORT"
        return UInt16(env[name] ?? (remote ? "47443" : "47444"))
    }

    static func request(remote: Bool, select: String? = nil) async throws -> Self {
        guard let port = port(remote: remote), port > 0,
              let url = URL(string: "http://127.0.0.1:\(port)/v1/models") else {
            throw WorkspaceError("Invalid Voicecore port")
        }
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 4)
        if let select {
            request.httpMethod = "POST"
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONEncoder().encode(["words": select])
        }
        let configuration = URLSessionConfiguration.ephemeral
        configuration.httpCookieStorage = nil
        configuration.urlCredentialStorage = nil
        let session = URLSession(configuration: configuration, delegate: LocalRoute(), delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        let (bytes, response) = try await session.bytes(for: request)
        var data = Data()
        for try await byte in bytes {
            guard data.count < 262144 else { throw WorkspaceError("Model list too large") }
            data.append(byte)
        }
        switch (response as? HTTPURLResponse)?.statusCode {
        case 200, 202: return try JSONDecoder().decode(Self.self, from: data)
        case 501: throw WorkspaceError("This listener uses a fixed model.")
        default:
            let reason = try? JSONDecoder().decode([String: String].self, from: data)
            throw WorkspaceError(reason?["refused"] ?? "Model request refused")
        }
    }
}

private final class LocalRoute: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}
