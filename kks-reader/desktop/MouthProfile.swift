import Foundation

// Only an operator who supplied declarations for this exact port sees a switch.
// A published style alone is insufficient to load a replacement model.
struct MouthProfile: Identifiable, Sendable {
    let id:String
    let port:UInt16
    private let body:Data

    static func configured(_ address:String) throws -> [Self] {
        guard let port = UInt16(address), port > 0,
              let raw = ProcessInfo.processInfo.environment["KKS_MOUTH_PROFILES_\(port)"] else { return [] }
        guard let entries = try JSONSerialization.jsonObject(with:Data(raw.utf8)) as? [[String:Any]] else {
            throw WorkspaceError("Expected a list of Mouth profiles.")
        }
        var ids = Set<String>()
        return try entries.map { entry in
            guard let voice = entry["voice"] as? [String:Any], let id = voice["name"] as? String,
                  !id.isEmpty, ids.insert(id).inserted, let styles = entry["styles"] as? [String],
                  let admission = voice["admission"] as? [String:Any],
                  let style = admission["voice"] as? String, styles.contains(style) else {
                throw WorkspaceError("Check Mouth model names and default styles.")
            }
            let body = try JSONSerialization.data(withJSONObject:["voice":voice,"styles":styles])
            guard body.count <= 65536 else { throw WorkspaceError("Mouth declaration exceeds 64 KiB.") }
            return Self(id:id,port:port,body:body)
        }
    }

    private struct Status:Decodable {
        let live, runtime:String
        let loading, refused, outcome:String?
    }
    private func request(start:Bool) async throws -> Status {
        let url = URL(string:"http://127.0.0.1:\(port)/v1/models")!
        var request = URLRequest(url:url,cachePolicy:.reloadIgnoringLocalCacheData,timeoutInterval:4)
        if let token = ProcessInfo.processInfo.environment["KKS_MOUTH_TOKEN"], !token.isEmpty {
            guard token.utf8.allSatisfy({ (33...126).contains($0) }) else { throw WorkspaceError("Invalid speech key") }
            request.setValue("Bearer " + token,forHTTPHeaderField:"Authorization")
        }
        if start {
            request.httpMethod = "POST"
            request.httpBody = body
            request.setValue("application/json",forHTTPHeaderField:"Content-Type")
            request.setValue(String(body.count),forHTTPHeaderField:"Content-Length")
        }
        return try await JSONDecoder().decode(Status.self,from:VoiceModels.local(request))
    }

    func activate() async throws {
        let deadline = ContinuousClock.now.advanced(by:.seconds(60))
        var status = try await request(start:true)
        while status.loading != nil {
            guard ContinuousClock.now < deadline else {
                throw WorkspaceError("Mouth is still loading. Last live model · " + status.live)
            }
            try await Task.sleep(for:.milliseconds(750))
            status = try await request(start:false)
        }
        guard status.outcome == "live",status.live == id,!status.runtime.isEmpty else {
            throw WorkspaceError(status.refused ?? "Mouth switch unconfirmed. Live · " + status.live)
        }
    }
}
