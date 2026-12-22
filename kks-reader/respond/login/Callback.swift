import Darwin
import Foundation

// A short-lived listener bound only to IPv4 loopback. Ignore unrelated
// requests (including favicon fetches) without consuming the login.
final class Callback {
    let fd: Int32
    let redirect: String
    init() throws {
        let listener = socket(AF_INET, SOCK_STREAM, 0)
        guard listener >= 0 else { throw LoginError.transport }
        var address = sockaddr_in()
        address.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        address.sin_family = sa_family_t(AF_INET)
        address.sin_addr.s_addr = INADDR_LOOPBACK.bigEndian
        var length = socklen_t(address.sin_len)
        let bound = withUnsafeMutablePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                bind(listener, $0, length) == 0 && listen(listener, 4) == 0 && getsockname(listener, $0, &length) == 0
            }
        }
        guard bound else {
            close(listener)
            throw LoginError.transport
        }
        fd = listener
        redirect = "http://127.0.0.1:\(UInt16(bigEndian: address.sin_port))/auth/callback"
    }
    deinit { close(fd) }

    static func fields(_ path: String, state: String) -> [String: String]? {
        guard path.hasPrefix("/auth/callback?"), let url = URLComponents(string: path),
            url.fragment == nil, let query = url.queryItems
        else { return nil }
        var fields = [String: String]()
        for item in query {
            guard fields[item.name] == nil, let value = item.value else { return nil }
            fields[item.name] = value
        }
        return fields["state"] == state ? fields : nil
    }

    func wait(state: String) throws -> [String: String] {
        let deadline = ContinuousClock.now + .seconds(300)
        var listener = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
        while ContinuousClock.now < deadline {
            guard poll(&listener, 1, 1000) > 0 else { continue }
            let peer = accept(fd, nil, nil)
            guard peer >= 0 else { continue }
            defer { close(peer) }
            _ = fcntl(peer, F_SETNOSIGPIPE, 1)
            var input = pollfd(fd: peer, events: Int16(POLLIN), revents: 0)
            var line = Data()
            var buffer = [UInt8](repeating: 0, count: 4096)
            let end = ContinuousClock.now + .seconds(3)
            while !line.contains(10), line.count < 16384, ContinuousClock.now < end, poll(&input, 1, 1000) > 0 {
                let size = read(peer, &buffer, buffer.count)
                if size <= 0 { break }
                line.append(contentsOf: buffer.prefix(size))
            }
            let first = String(decoding: line.prefix(while: { $0 != 10 }), as: UTF8.self).split(separator: " ")
            let result = first.count == 3 && first[0] == "GET" ? Self.fields(String(first[1]), state: state) : nil
            let status = result == nil ? "400 Bad Request" : "200 OK"
            let message =
                result == nil
                ? "Invalid callback." : "Return to \(Plan.name) to finish signing in. You can close this tab."
            let reply =
                "HTTP/1.1 \(status)\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n"
                + message
            _ = reply.withCString { write(peer, $0, reply.utf8.count) }
            if let result { return result }
        }
        throw LoginError.expired
    }
}
