// From kks-reader/desktop, build with all .swift files except Dictate.swift,
// using -parse-as-library -swift-version 6. No UI, hooks,
// Voicecore calls, devices or clipboard. Only the throwaway test suite is used.
import Foundation

@main @MainActor
struct PreferenceTrial {
    static func main() {
        do { try exercise() }
        catch {
            print("Preference trial failed:", error.localizedDescription)
            exit(1)
        }
    }
    static func exercise() throws {
        let child = CommandLine.arguments.dropFirst().first.flatMap(UUID.init(uuidString:))
        let id = child ?? UUID()
        let name = "au.ablative.kks.preferences-test." + id.uuidString
        let scratch = UserDefaults(suiteName: name)!
        func launch() -> Preferences {
            let suite = UserDefaults(suiteName: name)!
            return Preferences(HotKeys(defaults: suite), defaults: suite)
        }
        if child != nil {
            let reopened = launch()
            guard reopened.remote, reopened.copyFallback, !reopened.tracking, !reopened.active,
                  !reopened.floating, !reopened.stream, reopened.mouse, reopened.small,
                  reopened.exclusions == "one, two", reopened.status.isEmpty else { exit(1) }
            return
        }
        defer { scratch.removePersistentDomain(forName: name) }
        let fresh = launch()
        precondition(!fresh.remote && !fresh.copyFallback && !fresh.tracking)
        fresh.remote = true
        fresh.copyFallback = true
        fresh.tracking = true
        fresh.floating = false
        fresh.stream = false
        fresh.mouse = true
        fresh.small = true
        fresh.exclusions = "one, two"
        fresh.active = true
        fresh.status = "fixture only"
        let reopened = launch()
        guard reopened.remote else {
            print("FAIL explicit Rocket Fish selection lost on restart")
            throw CocoaError(.fileReadUnknown)
        }
        // Exercise the persistence boundary in a fresh process, without
        // inheriting any in-memory settings from the writer.
        _ = scratch.synchronize()
        let process = Process()
        process.executableURL = Bundle.main.executableURL
        process.arguments = [id.uuidString]
        try process.run()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            print("FAIL child process did not restore preferences. The fixture needs cross-process defaults access.")
            throw CocoaError(.fileReadUnknown)
        }
        reopened.remote = false
        reopened.copyFallback = false
        let local = launch()
        precondition(!local.remote && !local.copyFallback)
        scratch.set("future or invalid provider", forKey: "transcriptionService")
        precondition(!launch().remote)
        print("Fresh, cross-process remote, local, unknown route, field, chip, exclusions and session-only state passed.")
    }
}
