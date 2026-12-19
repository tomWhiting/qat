import AppKit
import Carbon

/// Fall back to the host application's plain Edit > Copy action. Never
/// inject a shortcut into a terminal. The old clipboard isn't a selection.
@MainActor
struct SelectionCopy {
    let board: NSPasteboard
    let name: String
    let stillCurrent: () -> Bool
    let press: () -> Bool

    static func foreground() -> SelectionCopy? {
        guard AXIsProcessTrusted(), !IsSecureEventInputEnabled(),
              let app = NSWorkspace.shared.frontmostApplication,
              app.processIdentifier != getpid(),
              !ClipboardPolicy.excludedApp(app),
              let focus = Target.focus() else { return nil }
        let pid = app.processIdentifier
        var owner: pid_t = 0
        guard AXUIElementGetPid(focus, &owner) == .success, owner == pid,
              Target.read(focus, kAXRoleAttribute) != nil,
              Target.read(focus, kAXSubroleAttribute) as? String != kAXSecureTextFieldSubrole,
              let action = copyItem(pid) else { return nil }
        return SelectionCopy(board: .general, name: app.localizedName ?? "Selection", stillCurrent: {
            guard !IsSecureEventInputEnabled(),
                  NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
                  let now = Target.focus(), CFEqual(now, focus),
                  Target.read(now, kAXSubroleAttribute) as? String != kAXSecureTextFieldSubrole
            else { return false }
            return true
        }, press: {
            AXUIElementPerformAction(action, kAXPressAction as CFString) == .success
        })
    }

    static func copyItem(_ pid: pid_t) -> AXUIElement? {
        editItem(pid, title:"Copy", key:"C")
    }

    static func editItem(_ pid: pid_t, title:String, key:String) -> AXUIElement? {
        let app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, 0.15)
        guard let value = Target.read(app, kAXMenuBarAttribute),
              CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
        func children(_ element: AXUIElement) -> [AXUIElement] {
            Target.read(element, kAXChildrenAttribute) as? [AXUIElement] ?? []
        }
        let bar = unsafeDowncast(value, to: AXUIElement.self)
        guard let edit = children(bar).first(where: { Target.read($0, kAXTitleAttribute) as? String == "Edit" }),
              let menu = children(edit).first else { return nil }
        return children(menu).prefix(64).first { entry in
            Target.read(entry, kAXTitleAttribute) as? String == title &&
            (Target.read(entry, kAXMenuItemCmdCharAttribute) as? String)?.uppercased() == key &&
            Target.read(entry, kAXEnabledAttribute) as? Bool == true
        }
    }

    func capture() async -> (String, String)? {
        let previous = board.changeCount
        guard !Task.isCancelled, stillCurrent(), press() else { return nil }
        let deadline = ContinuousClock.now.advanced(by: .milliseconds(550))
        while !Task.isCancelled, ContinuousClock.now < deadline {
            let version = board.changeCount
            if version != previous {
                guard stillCurrent(), !ClipboardPolicy.protectedCopy(board) else { return nil }
                if let text = board.string(forType: .string) {
                    guard version == board.changeCount, stillCurrent(), text.utf8.count <= 1_048_576,
                          !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
                    return (text, name)
                }
            }
            do { try await Task.sleep(for: .milliseconds(16)) } catch { return nil }
        }
        return nil
    }
}
