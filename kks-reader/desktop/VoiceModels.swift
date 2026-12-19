import Foundation

struct VoiceModels: Decodable, Sendable {
    struct Detail: Decodable, Sendable {
        let id: String
        let title, runtime: String?
        let catalogue_id: String?
        let primary_bytes: Int64?
    }
    struct Artifact: Decodable, Identifiable, Sendable {
        let id, title, family: String
        let artifact_bytes: Int64?
        let fetchable: Bool?
    }
    static func catalogue(remote:Bool) async throws -> [Artifact] {
        let data = try await fetch(remote:remote,path:"/v1/catalogue",select:nil,signal:nil)
        return try JSONDecoder().decode([Artifact].self,from:data)
    }
    func readers(for artifact:Artifact) -> [Detail] {
        (details ?? []).filter { $0.catalogue_id == artifact.id }
    }
    struct Signal: Decodable, Sendable {
        let name: String
        let kind: String?
        let enabled: Bool
    }
    struct Fixed: LocalizedError {
        var errorDescription: String? { "This listener uses a fixed model." }
    }
    struct Health: Decodable, Sendable {
        struct Slots: Decodable, Sendable { let active,capacity: Int }
        let reader: String?
        let sessions: Slots?
        var summary: String {
            let availability = reader ?? "Reader status unknown"
            guard let sessions else { return availability }
            return availability + " · " + String(sessions.active) + " of " + String(sessions.capacity) + " sessions in use"
        }
    }
    let outcome: String?
    let reader: String?
    let signals: [Signal]?
    let details: [Detail]?
    let words: [String]
    let live: String
    let loading: String?
    let refused: String?
    let refused_model: String?
    let runtime: String?

    static func port(remote: Bool) -> UInt16? {
        let env = ProcessInfo.processInfo.environment
        let name = remote ? "KKS_VOICE_TUNNEL_PORT" : "KKS_VOICE_PORT"
        return UInt16(env[name] ?? (remote ? "47443" : "47444"))
    }

    static func request(remote: Bool, select: String? = nil, signal:Signal? = nil) async throws -> Self {
        let data = try await fetch(remote:remote,path:"/v1/models",select:select,signal:signal)
        return try JSONDecoder().decode(Self.self, from:data)
    }

    static func health(remote:Bool) async throws -> Health {
        let data = try await fetch(remote:remote,path:"/health",select:nil,signal:nil)
        return try JSONDecoder().decode(Health.self,from:data)
    }

    struct Download: Decodable, Identifiable, Sendable {
        let id, title, state: String
        let received_bytes: Int64
        let total_bytes: Int64?
        let error: String?
        var running: Bool { state == "downloading" || state == "verifying" }
    }
    struct Downloads: Decodable, Sendable {
        let active: String?
        let items: [Download]
    }
    struct Metrics: Decodable, Sendable {
        struct Series: Decodable, Sendable {
            let count: Int
            let last, p50, p95, max: Double?
        }
        struct Reader: Decodable, Sendable {
            let outcomes: [String:Int]?
            let queue_ms, work_ms: Series?
        }
        let items: [String:Int]?
        let first_draft_ms, draft_gap_ms, window_delay_ms, word_inference_ms, commit_ms: Series?
        let readers: [String:Reader]?
    }
    static func downloads(remote: Bool) async throws -> Downloads {
        try await JSONDecoder().decode(Downloads.self, from:fetch(remote:remote,path:"/v1/downloads"))
    }
    static func install(remote: Bool, id: String) async throws -> Download {
        let item = try await JSONDecoder().decode(Download.self, from:fetch(remote:remote,path:"/v1/downloads",install:id))
        guard item.id == id else { throw WorkspaceError("Unexpected download ID") }
        return item
    }
    static func metrics(remote: Bool) async throws -> Metrics {
        try await JSONDecoder().decode(Metrics.self, from:fetch(remote:remote,path:"/v1/realtime/metrics"))
    }
    private static func fetch(remote:Bool,path:String,select:String? = nil,signal:Signal? = nil,install:String? = nil) async throws -> Data {
        guard let port = port(remote: remote), port > 0,
              let url = URL(string: "http://127.0.0.1:\(port)\(path)") else {
            throw WorkspaceError("Invalid Voicecore port")
        }
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 4)
        if path == "/v1/downloads" || path == "/v1/realtime/metrics" {
            let prefix = remote ? "KKS_VOICE_TUNNEL" : "KKS_VOICE"
            let env = ProcessInfo.processInfo.environment
            let downloadsKey = path == "/v1/downloads" ? env[prefix + "_DOWNLOAD_TOKEN"] : nil
            if let token = downloadsKey ?? env[prefix + "_TOKEN"], !token.isEmpty {
                guard token.utf8.allSatisfy({ (33...126).contains($0) }) else { throw WorkspaceError("Invalid listener key") }
                request.setValue("Bearer " + token, forHTTPHeaderField:"Authorization")
            }
        }
        if let install {
            request.httpMethod = "POST"
            request.setValue("application/json", forHTTPHeaderField:"Content-Type")
            request.httpBody = try JSONEncoder().encode(["id":install])
        } else if let signal {
            request.httpMethod = "POST"
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONSerialization.data(withJSONObject:["signal":signal.name,"enabled":!signal.enabled])
        } else if let select {
            request.httpMethod = "POST"
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONEncoder().encode(["words": select])
        }
        return try await local(request)
    }

    static func local(_ request: URLRequest) async throws -> Data {
        guard let url = request.url, url.host == "127.0.0.1", url.scheme == "http" else {
            throw WorkspaceError("Invalid listener address")
        }
        let path = url.path
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForResource = 8
        configuration.connectionProxyDictionary = [:]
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
        case 200 where request.httpMethod == "GET", 202 where request.httpMethod == "POST": return data
        case 404 where request.httpMethod == "GET": throw WorkspaceError("Unavailable on this listener.")
        case 401: throw WorkspaceError("Listener key missing or refused.")
        case 503 where path == "/health": return data
        case 501 where path == "/v1/models": throw Fixed()
        default:
            if let message = try? JSONDecoder().decode(String.self,from:data) { throw WorkspaceError(message) }
            let reason = (try? JSONSerialization.jsonObject(with:data)) as? [String:Any]
            throw WorkspaceError(reason?["refused"] as? String ?? reason?["error"] as? String ?? "Model request refused")
        }
    }
}

private final class LocalRoute: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}
