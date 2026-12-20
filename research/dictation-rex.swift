// Run --receive directly as the only process in a disposable Rex pane.
// Use --send from outside after targeting that pane. No shell or Return.
// The receiver compares bytes locally and prints only a result.
import AppKit

@main @MainActor
struct RexTrial {
    static let marker = "KKS-Paste-Fixture-42"
    static let sample = String(repeating:"blue sky ",count:25) + "."
    static let ending = " corrected 🪐"
    static let stopped = " final only."
    static let insert = " short café"
    static func receive() -> Never {
        var settings = termios()
        guard tcgetattr(STDIN_FILENO, &settings) == 0 else { exit(2) }
        cfmakeraw(&settings)
        guard tcsetattr(STDIN_FILENO, TCSANOW, &settings) == 0 else { exit(2) }
        func status(_ s:String) { FileHandle.standardOutput.write(Data(s.utf8)) }
        status("\u{1b}]0;\(marker)\u{7}\(marker)\r\n")
        let expected = Array((sample + ending + stopped + insert).utf8)
        let live = sample.utf8.count
        let final = live + ending.utf8.count
        let once = final + stopped.utf8.count
        var input = pollfd(fd:STDIN_FILENO,events:Int16(POLLIN),revents:0)
        for i in expected.indices {
            var b: UInt8 = 0
            guard poll(&input,1,i == 0 ? 45_000 : 5_000) == 1, read(STDIN_FILENO,&b,1) == 1,
                  b == expected[i] else {
                status("FAIL at byte \(i)\r\n"); exit(1)
            }
            if [live,final,once].contains(i+1) { status("Received \(i+1) bytes\r\n") }
        }
        guard poll(&input,1,700) == 0 else { status("FAIL excess\r\n"); exit(1) }
        status("PASS exact \(expected.count) bytes including final, at-stop and short insert\r\n")
        exit(0)
    }

    static func fixture() -> pid_t? {
        guard let app = NSWorkspace.shared.frontmostApplication,
              app.bundleIdentifier == "com.superlogical.rex" else { print("Rex lost focus"); return nil }
        guard let focus = Target.focus(),
              Target.read(focus,kAXRoleAttribute) as? String == kAXTextAreaRole else { print("No text area"); return nil }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        guard let item = Target.read(root,kAXFocusedWindowAttribute),
              CFGetTypeID(item) == AXUIElementGetTypeID() else { return nil }
        let title = Target.read(unsafeDowncast(item,to:AXUIElement.self),kAXTitleAttribute) as? String ?? ""
        let titled = title.contains(marker)
        let marked = (Target.read(focus,kAXValueAttribute) as? String)?.contains(marker) == true
        if !titled || !marked { print("Fixture title \(titled), marker \(marked)") }
        return titled && marked ? app.processIdentifier : nil
    }

    static func main() async throws {
        if CommandLine.arguments.last == "--receive" { receive() }
        NSApplication.shared.setActivationPolicy(.accessory)
        defer { DraftPaste.restoreOnQuit() }
        guard CommandLine.arguments.last == "--send", let pid = fixture(),
              let cursor = CursorInput(onlyIn:pid) else { print("No fixture"); exit(1) }
        cursor.isCurrentTake = { fixture() == pid }
        cursor.onFailure = { print($0) }
        let board = NSPasteboard.general
        guard !ClipboardPolicy.protectedCopy(board) else { print("Protected copy"); exit(1) }
        let types = Set(board.types ?? [])
        let previous = board.data(forType:.string)
        let staged = cursor.update(sample, final:false)
            && cursor.update(sample + " provisional", final:false)
            && cursor.update(sample + " provisional guess", final:false)
        cursor.awaitFinal()
        let ok = staged && cursor.update(sample + ending, final:true)
        try await Task.sleep(for:.milliseconds(1200))
        guard ok, !cursor.detached, fixture() == pid,
              let finalOnly = CursorInput(onlyIn:pid) else { print(cursor.problem ?? "No final"); exit(1) }
        finalOnly.isCurrentTake = { fixture() == pid }
        guard finalOnly.update(stopped,final:true) else { print(finalOnly.problem ?? "No at-stop paste"); exit(1) }
        try await Task.sleep(for:.milliseconds(650))
        guard fixture() == pid,
              let send = CursorInput.destination(report:{print($0)}),
              fixture() == pid, send(insert) else { print(cursor.problem ?? "No insertion"); exit(1) }
        try await Task.sleep(for:.milliseconds(650))
        let restored = !ClipboardPolicy.protectedCopy(board) && Set(board.types ?? []) == types && board.data(forType:.string) == previous
        print("Clipboard types and string unchanged: \(restored)")
    }
}
