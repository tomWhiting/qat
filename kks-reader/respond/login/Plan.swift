import AppKit
import CryptoKit
import Darwin
import Foundation

private final class NoRedirect: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void
    ) {
        completionHandler(nil)
    }
}

struct Token: Decodable {
    let access_token: String
    let refresh_token: String?
    let id_token: String?
    let token_type: String
    let expires_in: Int
    let scope: String?
}

struct Grant: Codable {
    let client, subject, access, refresh, identity, scope: String
    let expires: Int

    init(_ token: Token, client: String, subject: String, previous: Grant? = nil) throws {
        let scope = try require(token.scope ?? previous?.scope)
        guard scope.split(separator: " ").contains("chatgpt.tokens.use.direct"),
            token.token_type.lowercased() == "bearer", !token.access_token.isEmpty,
            (1...31536000).contains(token.expires_in)
        else { throw LoginError.scope }
        self.client = client
        self.subject = subject
        self.access = token.access_token
        self.scope = scope
        refresh = try require(token.refresh_token ?? previous?.refresh)
        identity = try require(token.id_token ?? previous?.identity)
        expires = Int(Date().timeIntervalSince1970) + token.expires_in
    }
}

@main
struct Plan {
    static let auth = "https://auth.openai.com"
    static let resource = "https://api.openai.com/v1"
    #if TOUCHSTONE
    static let name = "Longhand"
    static let folder = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
    #else
    static let name = "KKS Dictate"
    static let folder = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(
        "Library/Application Support/KKS Dictate/ChatGPT")
    #endif
    static let file = folder.appendingPathComponent("session.json")
    static let catalog = folder.appendingPathComponent("models.json")
    static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.httpCookieStorage = nil
        config.urlCache = nil
        config.urlCredentialStorage = nil
        config.timeoutIntervalForResource = 20
        return URLSession(configuration: config, delegate: NoRedirect(), delegateQueue: nil)
    }()

    static func form(_ fields: [String: String]) throws -> String {
        let allowed = CharacterSet(charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~")
        return try fields.map { name, value in
            name + "=" + (try require(value.addingPercentEncoding(withAllowedCharacters: allowed)))
        }.joined(separator: "&")
    }

    private static func fetch(_ url: String, body: [String: String]? = nil, access: String? = nil) async throws -> Data
    {
        var request = URLRequest(url: try require(URL(string: url)))
        if let body {
            request.httpMethod = "POST"
            request.httpBody = Data(try form(body).utf8)
            request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        }
        if let access { request.setValue("Bearer " + access, forHTTPHeaderField: "Authorization") }
        let (data, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse else { throw LoginError.transport }
        guard http.statusCode == 200 else {
            if [400, 401, 403].contains(http.statusCode) { throw LoginError.scope }
            throw LoginError.transport
        }
        return data
    }

    private static func exchange(_ values: [String: String]) async throws -> Token {
        var body = values
        body["resource"] = resource
        let data = try await fetch(auth + "/api/accounts/oauth/token", body: body)
        return try JSONDecoder().decode(Token.self, from: data)
    }

    static func lock(_ name: String) throws -> Int32 {
        let fd = open(folder.appendingPathComponent(name).path, O_RDWR | O_CREAT | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard fd >= 0 else { throw LoginError.storage }
        guard flock(fd, LOCK_EX | (name == "login.lock" ? LOCK_NB : 0)) == 0 else {
            close(fd)
            throw LoginError.storage
        }
        return fd
    }

    static func saved() throws -> Grant? {
        guard FileManager.default.fileExists(atPath: file.path) else { return nil }
        return try JSONDecoder().decode(Grant.self, from: Data(contentsOf: file))
    }

    private static func refresh() async throws -> Grant {
        let fd = try lock("refresh.lock")
        defer { close(fd) }
        let old = try require(saved())
        if old.expires > Int(Date().timeIntervalSince1970) + 150 { return old }
        let token = try await exchange([
            "client_id": old.client, "grant_type": "refresh_token", "refresh_token": old.refresh,
        ])
        let next = try Grant(token, client: old.client, subject: old.subject, previous: old)
        try JSONEncoder().encode(next).write(to: file, options: .atomic)
        return next
    }

    private static func login() async throws -> Grant {
        let fd = try lock("login.lock")
        defer { close(fd) }
        let hostFile = folder.appendingPathComponent("host")
        let host: String
        if FileManager.default.fileExists(atPath: hostFile.path) {
            host = try String(contentsOf: hostFile, encoding: .utf8)
        } else {
            host = "urn:uuid:" + UUID().uuidString.lowercased()
            try Data(host.utf8).write(to: hostFile, options: .atomic)
        }
        let previous = try saved()
        let listener = try Callback()
        let state = try randomValue(), nonce = try randomValue(), verifier = try randomValue()
        var params = [
            "client_id": previous?.client ?? "dynamic_agent_client", "ext_agent_host_id": host,
            "response_type": "code", "redirect_uri": listener.redirect, "state": state, "nonce": nonce,
            "scope": "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct",
            "resource": resource, "code_challenge_method": "S256",
            "code_challenge": Data(SHA256.hash(data: Data(verifier.utf8))).url64,
        ]
        if previous == nil { params["agent_name_hint"] = name }
        let link = try require(URL(string: auth + "/api/accounts/authorize?" + form(params)))
        guard await MainActor.run(body: { NSWorkspace.shared.open(link) }) else { throw LoginError.transport }
        let result = try listener.wait(state: state)
        if result["error"] != nil { throw LoginError.cancelled }
        let client = try require(result["client_id"] ?? previous?.client)
        guard !client.isEmpty, client != "dynamic_agent_client", previous == nil || previous?.client == client
        else { throw LoginError.invalid }
        let guardFD = try lock("refresh.lock")
        defer { close(guardFD) }
        let token = try await exchange([
            "client_id": client, "grant_type": "authorization_code",
            "code": try require(result["code"]), "code_verifier": verifier, "redirect_uri": listener.redirect,
        ])
        let keys = try await fetch(auth + "/.well-known/jwks.json")
        let subject = try Identity.verify(require(token.id_token), keys: keys, client: client, nonce: nonce)
        if let previous, previous.subject != subject { throw LoginError.invalid }
        let next = try Grant(token, client: client, subject: subject)
        try JSONEncoder().encode(next).write(to: file, options: .atomic)
        return next
    }

    private static func models(_ grant: Grant) async throws {
        struct Catalog: Decodable {
            struct Model: Codable { let slug, display_name, visibility: String }
            let models: [Model]
        }
        let data = try await fetch(resource + "/models", access: grant.access)
        let models = try JSONDecoder().decode(Catalog.self, from: data).models.filter {
            $0.visibility == "list" && !$0.slug.isEmpty
        }
        guard !models.isEmpty else { throw LoginError.model }
        try JSONEncoder().encode(models).write(to: catalog, options: .atomic)
    }

    static func main() async {
        #if TOUCHSTONE
        guard CommandLine.arguments.count == 3, CommandLine.arguments[2].hasPrefix("/") else { exit(64) }
        let arguments = [CommandLine.arguments[1]]
        #else
        let arguments = Array(CommandLine.arguments.dropFirst())
        #endif
        umask(0o077)
        do {
            try FileManager.default.createDirectory(
                at: folder, withIntermediateDirectories: true,
                attributes: [.posixPermissions: 0o700])
            switch arguments {
            case ["--login"]: try await models(login())
            case ["--models"]: try await models(refresh())
            case ["--refresh"]: _ = try await refresh()
            default: exit(64)
            }
        } catch {
            let message =
                switch error as? LoginError {
                case .cancelled: "ChatGPT sign-in cancelled."
                case .expired: "Sign-in timed out. Try Continue with ChatGPT again."
                case .scope: "ChatGPT plan access was not granted. Check the selected workspace and permissions."
                case .storage: "Could not lock the sign-in folder. Check for another sign-in."
                case .model: "No models are available for this plan."
                case .invalid: "Could not verify the ChatGPT sign-in."
                default: "Could not connect to ChatGPT or save the session. Try again."
                }
            FileHandle.standardError.write(Data((message + "\n").utf8))
            exit(1)
        }
    }
}
