// Synthetic Claude transport. This executable calls itself, never a provider.
// From kks-reader:
// swiftc -swift-version 6 -parse-as-library -warnings-as-errors -module-cache-path target/measure/agent-modules desktop/{TakeAgent,TransformationSettings,EventPipe}.swift ../research/dictation-agent.swift -o target/measure/dictation-agent
// env CLAUDE_CONFIG_DIR=/fixture KKS_REWRITE_MODEL=fixture KKS_REWRITE_CMD="$PWD/target/measure/dictation-agent" target/measure/dictation-agent
import Foundation
import Darwin

@main
struct AgentTrial {
    static let request = "Edit only passage two.\nHistory: preserve colour.\nAttachment: " + String(repeating: "🪐", count: 30000)
    static let system = "Use **Markdown**.\nNever echo the source."

    static func fixture() throws {
        let args = CommandLine.arguments
        func arg(_ key: String) -> String? {
            args.firstIndex(of: key).map { args[$0 + 1] }
        }
        let mode = arg("--system-prompt")!
        let resume = arg("--resume")
        let id = resume ?? arg("--session-id")!
        precondition(UUID(uuidString: id) != nil && (resume == nil) != (arg("--session-id") == nil))
        precondition(arg("--model") == "fixture" && arg("--tools") == "")
        precondition(arg("--setting-sources") == "" && args.contains("--safe-mode"))
        precondition(args.contains("--strict-mcp-config") && args.contains("--disable-slash-commands"))
        precondition(args.contains("--include-partial-messages") && !args.contains("--no-session-persistence"))
        precondition(arg("--settings") == #"{"disableAllHooks":true}"#)
        precondition(arg("--system-prompt-snapshot") == "off")
        precondition(ProcessInfo.processInfo.environment["CLAUDE_CONFIG_DIR"] == "/fixture")
        func emit(_ object: [String: Any]) throws {
            var bytes = try JSONSerialization.data(withJSONObject: object)
            bytes.append(10)
            try FileHandle.standardOutput.write(contentsOf: bytes)
        }
        if mode == "expired", resume != nil {
            try FileHandle.standardError.write(contentsOf: Data("No conversation found with session ID: \(id)".utf8))
            exit(1)
        }
        if mode == "expired-event", resume != nil {
            try emit(["type":"result","subtype":"error_during_execution","is_error":true,
                      "errors":["No conversation found with session ID: \(id)"]])
            exit(1)
        }
        if mode == "cancel" { sleep(8); exit(1) }
        // Exceed pipe capacity on both streams before accepting stdin.
        try emit(["type":"system", "message":"Starting", "filler":String(repeating:"z", count:150000)])
        try FileHandle.standardError.write(contentsOf: Data(repeating:65, count:130000))
        let bytes = FileHandle.standardInput.readDataToEndOfFile()
        precondition(bytes == Data(request.utf8))
        if mode == system { precondition(resume == nil) }
        if mode == "new prompt" { precondition(resume != nil) }
        if mode == "bad JSON" { print("{"); return }
        if mode == "oversize line" { print(String(repeating:"z",count:2097153)); return }
        let start = "**Colour**"
        let rest = " 🪐"
        func send(_ text: String) throws {
            try emit(["type":"stream_event", "event":["type":"content_block_delta", "delta":["type":"text_delta", "text":text]]])
        }
        if mode != "result only" {
            try send(start)
            if mode == "oversize" { try send(String(repeating: "a",count:262144)) }
            try send(rest)
        }
        if mode == "assistant limit" { try emit(["type":"assistant","message":["stop_reason":"max_tokens"]]) }
        try emit(["type":"stream_event","event":["type":"message_delta","delta":["stop_reason":mode == "truncated" ? "max_tokens" : "end_turn"]]])
        if mode == "incomplete" { return }
        try emit(["type":"result", "is_error":mode == "error", "subtype":"success",
                  "result": start + rest, "session_id":mode == "wrong id" ? UUID().uuidString : id])
        if mode == "bad exit" { exit(1) }
    }

    @MainActor
    static func main() async throws {
        if CommandLine.arguments.contains("-p") { try fixture(); return }
        guard let path = ProcessInfo.processInfo.environment["KKS_REWRITE_CMD"],
              path == Bundle.main.executableURL?.path, path.hasSuffix("/dictation-agent"),
              ProcessInfo.processInfo.environment["CLAUDE_CONFIG_DIR"] == "/fixture" else { exit(2) }
        alarm(25)
        let agent = TakeAgent()
        var seen = [String]()
        func perform(_ prompt: String, _ id: UUID? = nil) async -> TakeAgent.Reply {
            await withCheckedContinuation { reply in
                agent.run(session: id, system: prompt, request: request, onText: { seen.append($0) },
                          completion: { reply.resume(returning: $0) })
            }
        }
        let (session, text) = try await perform(system).get()
        precondition(text == "**Colour** 🪐" && seen.first == "**Colour**")
        let resumed = try await perform("new prompt", session).get()
        precondition(resumed.0 == session && resumed.1 == text)
        let fresh = try await perform("expired", session).get()
        precondition(fresh.0 != session && fresh.1 == text)
        let recovered = try await perform("expired-event", session).get()
        precondition(recovered.0 != session && recovered.1 == text)
        for failure in ["incomplete", "truncated", "assistant limit", "wrong id", "error", "bad exit", "bad JSON",
                        "oversize", "oversize line", String(repeating:"x", count:32769)] {
            guard case .failure = await perform(failure) else { fatalError("bad reply accepted") }
        }
        agent.run(session: session, system: "cancel", request: request,
                  onText: { _ in fatalError("stale text") }, completion: { _ in fatalError("stale result") })
        try await Task.sleep(for: .milliseconds(50))
        agent.cancel()
        let finalOnly = try await perform("result only").get()
        precondition(finalOnly.1 == text)
        print("Passed streaming, large pipes, session resume, changed system, both expired session paths, ten refusals, cancellation and result-only output.")
    }
}
