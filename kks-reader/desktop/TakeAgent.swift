import Darwin
import Foundation

// One active turn per agent. The owner journals accepted revisions separately.
// Send a self-contained request (scope, instructions, references and relevant
// history) so an expired Claude session can be replaced without losing the edit.
@MainActor
final class TakeAgent {
    typealias Reply = Result<(UUID, String), Error>
    private var turn: Turn?

    func run(session: UUID?, system: String, request: String, model: String? = nil,
             onText: @escaping @MainActor (String) -> Void,
             completion: @escaping @MainActor (Reply) -> Void) {
        cancel()
        guard !system.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              !system.utf8.contains(0), system.utf8.count <= 32768,
              !request.isEmpty, request.utf8.count <= 1024 * 1024 else {
            completion(.failure(Problem("Check the prompt (32 KiB) and input (1 MiB).")))
            return
        }
        let current = Turn(id: session ?? UUID(), onText: onText) { [weak self] result in
            guard let self else { return }
            self.turn = nil
            if session != nil, case let .failure(error as Problem) = result, error == .expired {
                // Retry only an explicit missing-session refusal before any
                // answer. Do not repeat a failed or partially delivered turn.
                self.run(session: nil, system: system, request: request, model: model,
                         onText: onText, completion: completion)
            } else { completion(result) }
        }
        turn = current
        current.start(resume: session != nil, system: system, request: request, model: model)
    }

    func cancel() {
        turn?.stop()
        turn = nil
    }
}

private struct Problem: LocalizedError, Equatable {
    let errorDescription: String?
    init(_ description: String) { errorDescription = description }
    static let expired = Problem("Claude no longer has this session.")
}

private struct AgentEvent: Decodable, Sendable {
    struct Stream: Decodable {
        struct Delta: Decodable { let text, stop_reason: String? }
        let type: String
        let delta, content_block: Delta?
    }
    let type: String
    let event: Stream?
    let subtype, session_id, stop_reason, result: String?
    let is_error: Bool?
    let errors: [String]?

    // Claude also emits system notifications with unrelated message and
    // result payloads. Decode only the fields defined for this line's kind.
    enum Key: String, CodingKey { case type, event, message, subtype, session_id, stop_reason, result, is_error, errors }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        type = try c.decode(String.self, forKey: .type)
        event = type == "stream_event" ? try c.decode(Stream.self, forKey: .event) : nil
        if type == "assistant" {
            let message = try c.nestedContainer(keyedBy: Key.self, forKey: .message)
            stop_reason = try message.decodeIfPresent(String.self, forKey: .stop_reason)
        } else { stop_reason = try c.decodeIfPresent(String.self, forKey: .stop_reason) }
        let final = type == "result"
        subtype = final ? try c.decodeIfPresent(String.self, forKey: .subtype) : nil
        session_id = final ? try c.decodeIfPresent(String.self, forKey: .session_id) : nil
        result = final ? try c.decodeIfPresent(String.self, forKey: .result) : nil
        is_error = final ? try c.decodeIfPresent(Bool.self, forKey: .is_error) : nil
        errors = final ? try c.decodeIfPresent([String].self, forKey: .errors) : nil
    }
}

@MainActor
private final class Turn {
    private let id: UUID
    private let onText: @MainActor (String) -> Void
    private let completion: @MainActor (TakeAgent.Reply) -> Void
    private let process = Process()
    private var timeout: Task<Void, Never>?
    private var refresh: Task<Void, Never>?
    private var stopped = false
    private var sent: Bool?
    private var exit: Int32?
    private var diagnostic: String?
    private var partial = ""
    private var result: AgentEvent?
    private var incomplete = false
    private static let limit = 256 * 1024

    init(id: UUID, onText: @escaping @MainActor (String) -> Void,
         completion: @escaping @MainActor (TakeAgent.Reply) -> Void) {
        self.id = id
        self.onText = onText
        self.completion = completion
    }

    func start(resume: Bool, system: String, request: String, model override: String?) {
        var env = ProcessInfo.processInfo.environment
        let bin = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".local/bin").path
        for key in ["KKS_MOUTH_TOKEN","KKS_VOICE_TOKEN","KKS_VOICE_TUNNEL_TOKEN"] { env.removeValue(forKey:key) }
        env["PATH"] = (env["PATH"] ?? "/usr/bin:/bin") + ":\(bin):/opt/homebrew/bin:/usr/local/bin"
        TransformationSettings.apply(to:&env, model:override)
        let program = env["KKS_REWRITE_CMD"] ?? "claude"
        let model = env["KKS_REWRITE_MODEL"] ?? "haiku"
        guard !program.isEmpty, !program.hasPrefix("-"), !program.contains("="),
              !model.utf8.contains(0), !model.hasPrefix("-") else {
            finish(.failure(Problem("Check the Claude command and model.")))
            return
        }
        process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        process.environment = env
        process.currentDirectoryURL = URL(fileURLWithPath: "/")
        process.arguments = [program, "-p", "--model", model, "--output-format", "stream-json",
            "--verbose", "--include-partial-messages", "--disable-slash-commands", "--tools", "",
            "--safe-mode", "--setting-sources", "", "--strict-mcp-config",
            "--settings", #"{"disableAllHooks":true}"#,
            "--system-prompt", system, "--system-prompt-snapshot", "off",
            resume ? "--resume" : "--session-id", id.uuidString.lowercased()]
        let input = Pipe(), output = Pipe(), errors = Pipe()
        process.standardInput = input
        process.standardOutput = output
        process.standardError = errors
        let writer = input.fileHandleForWriting
        _ = fcntl(writer.fileDescriptor, F_SETNOSIGPIPE, 1)
        do { try process.run() }
        catch { finish(.failure(Problem("Couldn’t start the rewrite command."))); return }
        timeout = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(120)) } catch { return }
            self?.finish(.failure(Problem("Claude timed out. The original is unchanged.")))
        }
        // Drain both output pipes independently of the input write. A large
        // attachment and verbose startup events can fill both pipes at once.
        let queue = DispatchQueue.global(qos: .userInitiated)
        queue.async { [weak self] in
            let ok: Bool
            do { try writer.write(contentsOf: Data(request.utf8)); ok = true }
            catch { ok = false }
            try? writer.close()
            DispatchQueue.main.async { self?.sent = ok; self?.settle() }
        }
        queue.async { [weak self] in
            var bytes = Data()
            while let chunk = try? errors.fileHandleForReading.read(upToCount: 8192), !chunk.isEmpty {
                bytes.append(chunk.prefix(4096 - bytes.count))
            }
            let message = String(decoding: bytes, as: UTF8.self)
            DispatchQueue.main.async { self?.diagnostic = message; self?.settle() }
        }
        queue.async { [weak self, process] in
            do {
                try EventPipe.read(output.fileHandleForReading, limit: 2 * 1024 * 1024) {
                    [weak self] (event: AgentEvent) in self?.accept(event)
                }
                process.waitUntilExit()
                DispatchQueue.main.async { self?.exit = process.terminationStatus; self?.settle() }
            } catch {
                DispatchQueue.main.async { self?.finish(.failure(Problem("Unreadable Claude reply."))) }
            }
        }
    }

    private func accept(_ line: AgentEvent) {
        guard !stopped else { return }
        if line.type == "result" {
            if result != nil { incomplete = true }
            result = line
        }
        if let reason = line.stop_reason ?? line.event?.delta?.stop_reason,
           reason != "end_turn" && reason != "stop_sequence" { incomplete = true }
        let piece: String? = switch line.event?.type {
        case "content_block_start": line.event?.content_block?.text
        case "content_block_delta": line.event?.delta?.text
        default: nil
        }
        guard let text = piece, !text.isEmpty else { return }
        guard partial.utf8.count + text.utf8.count <= Self.limit else {
            finish(.failure(Problem("Rewrite exceeds 256 KiB.")))
            return
        }
        let first = partial.isEmpty
        partial += text
        if first { onText(partial); return }
        // Coalesce token bursts before rendering Markdown on the main actor.
        if refresh == nil {
            refresh = Task { [weak self] in
                do { try await Task.sleep(for: .milliseconds(40)) } catch { return }
                guard let self, !self.stopped else { return }
                self.refresh = nil
                self.onText(self.partial)
            }
        }
    }

    private func settle() {
        guard !stopped, let sent, let diagnostic, let exit else { return }
        if partial.isEmpty, result?.subtype != "success",
           ([diagnostic, result?.result ?? ""] + (result?.errors ?? [])).contains(where: { message in
               let value = message.lowercased()
               return value.contains("no conversation found with session id") || value.contains("session not found")
           }) {
            finish(.failure(Problem.expired))
            return
        }
        guard exit == 0, sent, !incomplete, let result, result.subtype == "success",
              result.is_error != true, result.session_id.flatMap(UUID.init(uuidString:)) == id else {
            let message: String
            if exit == 127 { message = "Couldn’t find the Claude command." }
            else if diagnostic.contains("unknown option") && diagnostic.contains("--system-prompt-snapshot") {
                message = "Resume with custom prompts requires Claude Code 2.1.257 or later."
            } else { message = "Incomplete Claude reply. The original is unchanged." }
            finish(.failure(Problem(message)))
            return
        }
        let answer = result.result ?? partial
        guard answer.utf8.count <= Self.limit, answer.contains(where: { !$0.isWhitespace }) else {
            finish(.failure(Problem("Empty or oversized Claude reply.")))
            return
        }
        if refresh != nil { onText(partial) }
        finish(.success((id, answer)))
    }

    private func finish(_ result: TakeAgent.Reply) {
        guard !stopped else { return }
        stop()
        completion(result)
    }

    func stop() {
        stopped = true
        timeout?.cancel()
        refresh?.cancel()
        Self.terminate(process)
    }

    deinit {
        if !stopped { Self.terminate(process) }
    }

    private nonisolated static func terminate(_ process: Process) {
        if process.isRunning {
            process.terminate()
            DispatchQueue.global().asyncAfter(deadline: .now() + 1) { [process] in
                if process.isRunning { kill(process.processIdentifier, SIGKILL) }
            }
        }
    }
}
