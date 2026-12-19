// Only the test child's menu and a unique pasteboard. No user app, keys or clipboard.
import AppKit

struct Failure: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

@main @MainActor
final class CopyTrial: NSObject, NSApplicationDelegate {
    static func main() {
        let app = NSApplication.shared
        let delegate = CopyTrial()
        app.setActivationPolicy(.accessory)
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        if CommandLine.arguments.count == 2 {
            let bar = NSMenu()
            let main = NSMenuItem(title: "Fixture", action: nil, keyEquivalent: "")
            main.submenu = NSMenu(title: "Fixture")
            bar.addItem(main)
            let edit = NSMenuItem(title: "Edit", action: nil, keyEquivalent: "")
            let menu = NSMenu(title: "Edit")
            menu.autoenablesItems = false
            let item = menu.addItem(withTitle: "Copy", action: #selector(exchange), keyEquivalent: "c")
            item.target = self
            menu.addItem(withTitle:"Paste",action:#selector(receive),keyEquivalent:"v").target = self
            edit.submenu = menu
            bar.addItem(edit)
            NSApp.mainMenu = bar
            DispatchQueue.main.asyncAfter(deadline: .now() + 10) { exit(1) }
            return
        }
        Task {
            do { try await probe(); exit(0) }
            catch { print(error.localizedDescription); exit(1) }
        }
    }

    static let checklist = "### Test\n\n- [ ] First item\n- [x] Second item\n\tMore"

    @objc private func receive() {
        let board = NSPasteboard(name:.init(CommandLine.arguments[1]))
        guard board.string(forType:.string) == Self.checklist, ClipboardPolicy.protectedCopy(board) else { exit(2) }
        DispatchQueue.main.asyncAfter(deadline:.now()+0.05) { exit(0) }
    }

    @objc private func exchange() {
        let board = NSPasteboard(name: .init(CommandLine.arguments[1]))
        board.clearContents()
        board.setString("Fresh 🪐 selection", forType: .string)
    }

    private func probe() async throws {
        guard AXIsProcessTrusted() else { throw Failure("No AX grant") }
        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }
        board.setString("Old words", forType: .string)
        let child = Process()
        child.executableURL = Bundle.main.executableURL!
        child.arguments = [board.name.rawValue]
        try child.run()
        defer { if child.isRunning { child.terminate() }; child.waitUntilExit() }
        var action: AXUIElement?
        for _ in 0..<80 where action == nil && child.isRunning {
            action = SelectionCopy.copyItem(child.processIdentifier)
            if action == nil { try await Task.sleep(for: .milliseconds(40)) }
        }
        guard let action, child.isRunning else { throw Failure("Copy unavailable") }
        let copy = SelectionCopy(board: board, name: "Fixture", stillCurrent: { child.isRunning }, press: {
            AXUIElementPerformAction(action, kAXPressAction as CFString) == .success
        })
        guard await copy.capture()?.0 == "Fresh 🪐 selection" else { throw Failure("No fresh selection") }
        print("AX Edit > Copy received the exact new selection on the private board")
        guard let paste = SelectionCopy.editItem(child.processIdentifier,title:"Paste",key:"V"),
              DraftPaste.perform(Self.checklist,board:board,current:{ child.isRunning },paste:{
                  AXUIElementPerformAction(paste,kAXPressAction as CFString) == .success
              }) else { throw Failure("Paste unavailable") }
        for _ in 0..<40 where child.isRunning { try await Task.sleep(for:.milliseconds(40)) }
        guard !child.isRunning, child.terminationStatus == 0 else { throw Failure("Checklist not received intact") }
        try await Task.sleep(for:.milliseconds(600))
        guard board.string(forType:.string) == "Fresh 🪐 selection" else { throw Failure("Clipboard not restored") }
        print("AX Edit > Paste received the multiline checklist and restored the private board")
    }
}
