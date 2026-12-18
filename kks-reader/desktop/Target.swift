import AppKit
import ApplicationServices

/// The focused element is the address. Screen coordinates are only for the chip.
@MainActor
struct Target: FieldEditor {
    private static let system = AXUIElementCreateSystemWide()
    private let field: AXUIElement
    private let pid: pid_t
    private let range: CFRange
    private let count: Int?
    private let selection: String?
    let name: String
    let writable: Bool

    /// Selection is a read-only operation. Browsers and document viewers
    /// need not offer a writable text field. Never synthesize Copy.
    static func selection() -> (String, String)? {
        guard AXIsProcessTrusted(), let app = NSWorkspace.shared.frontmostApplication,
              let element = focus() else { return nil }
        var pid: pid_t = 0
        guard AXUIElementGetPid(element, &pid) == .success, pid == app.processIdentifier,
              read(element, kAXSubroleAttribute) as? String != kAXSecureTextFieldSubrole,
              let text = selectedText(in: element), text.utf8.count <= 1_048_576,
              NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
              let now = focus(), CFEqual(now, element) else { return nil }
        return (text, app.localizedName ?? "Selection")
    }

    // Some hosts expose a range and the parameterised string, but omit
    // AXSelectedText. Never scrape the whole screen to guess a selection.
    private static func selectedText(in element: AXUIElement) -> String? {
        if let text = read(element, kAXSelectedTextAttribute) as? String,
           !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return text }
        guard var span = range(of: element), span.length > 0, span.length <= 1_048_576,
              span.location <= Int.max - span.length,
              let value = AXValueCreate(.cfRange, &span) else { return nil }
        var result: CFTypeRef?
        guard AXUIElementCopyParameterizedAttributeValue(element, kAXStringForRangeParameterizedAttribute as CFString,
                                                        value, &result) == .success,
              let text = result as? String, text.utf16.count == span.length,
              let current = range(of: element), current.location == span.location,
              current.length == span.length else { return nil }
        return text
    }

    static func read(_ element: AXUIElement, _ attribute: String) -> CFTypeRef? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, attribute as CFString, &value) == .success else {
            return nil
        }
        return value
    }

    static func focus() -> AXUIElement? {
        guard AXIsProcessTrusted(),
              let object = read(system, kAXFocusedUIElementAttribute),
              CFGetTypeID(object) == AXUIElementGetTypeID() else { return nil }
        return unsafeDowncast(object, to: AXUIElement.self)
    }

    private static func range(of field: AXUIElement) -> CFRange? {
        var result = CFRange()
        guard let value = read(field, kAXSelectedTextRangeAttribute),
              CFGetTypeID(value) == AXValueGetTypeID(),
              AXValueGetValue(unsafeDowncast(value, to: AXValue.self), .cfRange, &result),
              result.location >= 0, result.length >= 0 else { return nil }
        return result
    }

    private static func safe(_ field: AXUIElement) -> Bool {
        let role = read(field, kAXRoleAttribute) as? String
        let subrole = read(field, kAXSubroleAttribute) as? String
        return subrole != kAXSecureTextFieldSubrole &&
            [kAXTextAreaRole, kAXTextFieldRole, kAXComboBoxRole, "AXSearchField"].contains(role)
    }

    static func capture(onlyIn owner: pid_t? = nil) -> Target? {
        guard AXIsProcessTrusted() else { return nil }
        AXUIElementSetMessagingTimeout(system, 0.12)
        var pid: pid_t = 0
        var writable = DarwinBoolean(false)
        guard let field = focus(),
              AXUIElementGetPid(field, &pid) == .success,
              owner == nil || owner == pid, safe(field),
              let app = NSWorkspace.shared.frontmostApplication, app.processIdentifier == pid,
              let range = range(of: field), range.length <= 32768 else { return nil }
        let canWrite = AXUIElementIsAttributeSettable(field, kAXSelectedTextAttribute as CFString,
                                                     &writable) == .success && writable.boolValue
        let selected = canWrite && range.length > 0 ? read(field, kAXSelectedTextAttribute) as? String : nil
        return Target(field: field, pid: pid, range: range,
                      count: read(field, kAXNumberOfCharactersAttribute) as? Int,
                      selection: selected, name: app.localizedName ?? "Field",
                      writable: canWrite && (range.length == 0 || selected?.utf16.count == range.length))
    }

    private func focusedRange() -> CFRange? {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
              let current = Self.focus(), CFEqual(current, field) else { return nil }
        return Self.range(of: field)
    }

    func tracking(geometry: Bool, expected: NSRange? = nil) -> (unchanged: Bool, bounds: NSRect?)? {
        guard let r = focusedRange() else { return nil }
        let target = expected ?? NSRange(location: range.location, length: range.length)
        return (r.location == target.location && r.length == target.length,
                geometry ? caret(at: r.location) : nil)
    }

    func stream() -> FieldStream? {
        // Leave existing selections (including formatting) alone until commit.
        // Editors without range readback can still receive a final insertion.
        guard writable, range.length == 0, let count, count >= range.location,
              count <= Int.max - 524288 else { return nil }
        var settable = DarwinBoolean(false)
        var names: CFArray?
        guard AXUIElementIsAttributeSettable(field, kAXSelectedTextRangeAttribute as CFString,
                                             &settable) == .success, settable.boolValue,
              AXUIElementCopyParameterizedAttributeNames(field, &names) == .success,
              (names as? [String])?.contains(kAXStringForRangeParameterizedAttribute) == true
        else { return nil }
        return FieldStream(at: range.location, count: count)
    }

    var focusedSelection: NSRange? {
        guard let r = focusedRange() else { return nil }
        return NSRange(location: r.location, length: r.length)
    }

    var characterCount: Int? {
        Self.read(field, kAXNumberOfCharactersAttribute) as? Int
    }

    func readText(_ range: NSRange) -> String? {
        var r = CFRange(location: range.location, length: range.length)
        var result: CFTypeRef?
        guard Self.safe(field), let value = AXValueCreate(.cfRange, &r),
              AXUIElementCopyParameterizedAttributeValue(field, kAXStringForRangeParameterizedAttribute as CFString,
                                                        value, &result) == .success else { return nil }
        return result as? String
    }

    func select(_ range: NSRange, from expected: NSRange) -> Bool {
        var r = CFRange(location: range.location, length: range.length)
        guard writable, Self.safe(field), let value = AXValueCreate(.cfRange, &r),
              focusedSelection == expected else { return false }
        return AXUIElementSetAttributeValue(field, kAXSelectedTextRangeAttribute as CFString,
                                            value) == .success
    }

    func replaceSelection(_ expected: NSRange, with text: String) -> Bool {
        guard writable, Self.safe(field), focusedSelection == expected else { return false }
        return AXUIElementSetAttributeValue(field, kAXSelectedTextAttribute as CFString,
                                            text as CFString) == .success
    }

    func insert(_ text: String) -> Bool {
        guard writable, !text.isEmpty, Self.safe(field),
              count == Self.read(field, kAXNumberOfCharactersAttribute) as? Int,
              selection == nil || selection == Self.read(field, kAXSelectedTextAttribute) as? String,
              tracking(geometry: false)?.unchanged == true else { return false }
        // No simulated Return, global keystrokes, or second attempt after an
        // ambiguous AX failure. A draft is still available from the menu.
        return AXUIElementSetAttributeValue(field, kAXSelectedTextAttribute as CFString,
                                            text as CFString) == .success
    }

    func caret() -> NSRect? { caret(at: range.location) }

    func observe(_ changed: @escaping () -> Void) -> FieldChanges? {
        FieldChanges(pid: pid, field: field, changed: changed)
    }

    private func caret(at location: Int) -> NSRect? {
        if let exact = bounds(location, 0) { return exact }
        // Some editors only return geometry for a character. Approximate the
        // nearest edge for display only. It must never address an insertion.
        if var next = bounds(location, 1) {
            next.size.width = 0
            return next
        }
        if location > 0, var prior = bounds(location - 1, 1) {
            prior.origin.x = prior.maxX
            prior.size.width = 0
            return prior
        }
        return nil
    }

    private func bounds(_ location: Int, _ length: Int) -> NSRect? {
        var r = CFRange(location: location, length: length)
        var rect = CGRect.zero
        var result: CFTypeRef?
        guard let screen = NSScreen.screens.first,
              let parameter = AXValueCreate(.cfRange, &r),
              AXUIElementCopyParameterizedAttributeValue(field, kAXBoundsForRangeParameterizedAttribute as CFString,
                                                        parameter, &result) == .success,
              let result, CFGetTypeID(result) == AXValueGetTypeID(),
              AXValueGetValue(unsafeDowncast(result, to: AXValue.self), .cgRect, &rect),
              rect.height > 0, rect.height < 250, rect.width < 250, rect.minX.isFinite,
              rect.maxY.isFinite else { return nil }
        // Accessibility uses the primary display's upper left. AppKit uses
        // its lower left even when the front window is on another display.
        rect.origin.y = screen.frame.maxY - rect.maxY
        return NSScreen.screens.contains(where: { $0.frame.contains(rect.origin) }) ? rect : nil
    }
}

/// Receive selection changes on the main run loop. The owner retains this
/// object until stop() removes the source on that same run loop.
@MainActor
final class FieldChanges {
    private let observer: AXObserver
    private let changed: () -> Void

    init?(pid: pid_t, field: AXUIElement, changed: @escaping () -> Void) {
        var value: AXObserver?
        guard AXObserverCreate(pid, { _, _, _, context in
            guard let context else { return }
            MainActor.assumeIsolated {
                Unmanaged<FieldChanges>.fromOpaque(context).takeUnretainedValue().changed()
            }
        }, &value) == .success, let value else { return nil }
        observer = value
        self.changed = changed
        guard AXObserverAddNotification(observer, field, kAXSelectedTextChangedNotification as CFString,
                                        Unmanaged.passUnretained(self).toOpaque()) == .success else { return nil }
        CFRunLoopAddSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), .commonModes)
    }

    func stop() {
        CFRunLoopRemoveSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), .commonModes)
    }
}
