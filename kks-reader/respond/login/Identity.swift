import CryptoKit
import Foundation
import Security

enum LoginError: Error {
    case cancelled, invalid, expired, scope, transport, storage, model
}

func require<T>(_ value: T?) throws -> T {
    guard let value else { throw LoginError.invalid }
    return value
}

extension Data {
    var url64: String {
        base64EncodedString().replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }
    init(url64 text: String) throws {
        let raw = text.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        self = try require(Data(base64Encoded: raw + String(repeating: "=", count: (4 - raw.count % 4) % 4)))
    }
}

func randomValue() throws -> String {
    var bytes = [UInt8](repeating: 0, count: 32)
    guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess else { throw LoginError.invalid }
    return Data(bytes).url64
}

struct Identity: Decodable {
    let sub: String
    let iss: String
    let aud: [String]
    let exp: Double
    let nonce: String
    let azp: String?
    enum CodingKeys: String, CodingKey { case sub, iss, aud, exp, nonce, azp }
    init(from decoder: Decoder) throws {
        let keys = try decoder.container(keyedBy: CodingKeys.self)
        sub = try keys.decode(String.self, forKey: .sub)
        iss = try keys.decode(String.self, forKey: .iss)
        exp = try keys.decode(Double.self, forKey: .exp)
        nonce = try keys.decode(String.self, forKey: .nonce)
        azp = try keys.decodeIfPresent(String.self, forKey: .azp)
        if let single = try? keys.decode(String.self, forKey: .aud) {
            aud = [single]
        } else {
            aud = try keys.decode([String].self, forKey: .aud)
        }
    }

    struct KeySet: Decodable {
        struct Key: Decodable {
            let kid: String
            let kty: String
            let alg: String?
            let use: String?
            let n: String?
            let e: String?
        }
        let keys: [Key]
    }

    // Security imports an RSA public key as a PKCS #1 sequence of two positive integers.
    private static func der(_ tag: UInt8, _ bytes: Data) throws -> Data {
        let size = bytes.count
        guard size > 0 && size <= 8192 else { throw LoginError.invalid }
        var output = Data([tag])
        if size < 128 {
            output.append(UInt8(size))
        } else if size < 256 {
            output.append(contentsOf: [0x81, UInt8(size)])
        } else {
            output.append(contentsOf: [0x82, UInt8(size >> 8), UInt8(size & 255)])
        }
        return output + bytes
    }

    private static func integer(_ value: String?) throws -> Data {
        let bytes = try Data(url64: require(value))
        let high = try require(bytes.first)
        return try der(2, high >= 128 ? Data([0]) + bytes : bytes)
    }

    static func verify(_ jwt: String, keys: Data, client: String, nonce: String) throws -> String {
        struct Header: Decodable { let kid, alg: String }
        let pieces = jwt.split(separator: ".", omittingEmptySubsequences: false).map(String.init)
        guard pieces.count == 3 else { throw LoginError.invalid }
        let decoder = JSONDecoder()
        let header = try decoder.decode(Header.self, from: Data(url64: pieces[0]))
        let jwks = try decoder.decode(KeySet.self, from: keys)
        guard header.alg == "RS256",
            let entry = jwks.keys.first(where: {
                $0.kid == header.kid && $0.kty == "RSA" && ($0.alg ?? "RS256") == "RS256" && ($0.use ?? "sig") == "sig"
            })
        else { throw LoginError.invalid }
        let data = try der(0x30, integer(entry.n) + integer(entry.e))
        let attrs = [kSecAttrKeyType: kSecAttrKeyTypeRSA, kSecAttrKeyClass: kSecAttrKeyClassPublic] as CFDictionary
        let key = try require(SecKeyCreateWithData(data as CFData, attrs, nil))
        let signed = Data((pieces[0] + "." + pieces[1]).utf8)
        let signature = try Data(url64: pieces[2])
        guard SecKeyVerifySignature(key, .rsaSignatureMessagePKCS1v15SHA256, signed as CFData, signature as CFData, nil)
        else { throw LoginError.invalid }
        let id = try decoder.decode(Self.self, from: Data(url64: pieces[1]))
        guard id.iss == "https://auth.openai.com", id.exp > Date().timeIntervalSince1970,
            id.aud.contains(client), id.aud.count == 1 || id.azp == client, (id.azp ?? client) == client,
            !id.sub.isEmpty, id.nonce == nonce
        else { throw LoginError.invalid }
        return id.sub
    }
}
