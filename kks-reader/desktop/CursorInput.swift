import AppKit
import Carbon

/// A terminal has no editable AX range. A later revision cannot safely
/// delete earlier input, so commit only repeated whole words until Stop.
struct StableWords {
    private var last = ""
    private var sent = ""
    private var nextWords = [String]()
    private(set) var waiting = false
    private(set) var revised = false
    private(set) var detached = false
    var hasText: Bool { !sent.isEmpty }

    mutating func advance(_ text: String, final: Bool) -> String? {
        guard !detached else { return nil }
        // A transcript must never become Return, Tab, Escape or a control sequence.
        let clean = text.components(separatedBy: .controlCharacters.union(.newlines)).joined(separator: " ")
        if !clean.utf8.starts(with: sent.utf8) && !realign(in: clean) {
            waiting = true
            if final { detached = true; return nil }
            last = clean
            return ""
        }
        waiting = false
        var end = clean.endIndex
        if !final {
            end = clean.startIndex
            var cursor = clean.startIndex
            for previous in last {
                guard cursor < clean.endIndex, previous.utf8.elementsEqual(clean[cursor].utf8) else { break }
                if previous.isWhitespace { end = cursor }
                clean.formIndex(after: &cursor)
            }
            if cursor < clean.endIndex, clean[cursor].isWhitespace,
               clean[..<cursor].utf8.count == last.utf8.count { end = cursor }
        }
        last = clean
        // Save the first unsent words from the last draft with a known
        // boundary. An intervening unaligned draft must not overwrite them.
        if clean[..<end].utf8.count >= sent.utf8.count {
            nextWords = clean[end...].split(maxSplits: 3, whereSeparator: \.isWhitespace)
                .prefix(3).map(Self.key)
        }
        guard clean[..<end].utf8.count > sent.utf8.count else { return "" }
        let tail = String(decoding: clean[..<end].utf8.dropFirst(sent.utf8.count), as: UTF8.self)
        sent = String(clean[..<end])
        return tail
    }

    private static func key(_ s: Substring) -> String {
        String(s).lowercased().replacingOccurrences(of: "’", with: "'")
            .trimmingCharacters(in: .punctuationCharacters)
    }

    // 'sent' is the position in the recogniser's text, not a claim that
    // the terminal can be read back. Follow a corrected word only when
    // the surrounding words still pin down the cut. Never erase a byte.
    private mutating func realign(in text: String) -> Bool {
        let old = sent.split(whereSeparator: \.isWhitespace)
        guard !old.isEmpty else { return false }
        let words = text.split(whereSeparator: \.isWhitespace)
        guard !words.isEmpty else { return false }
        let key = Self.key
        var prefix = 0
        while prefix < min(old.count, words.count), key(old[prefix]) == key(words[prefix]) {
            prefix += 1
        }
        var end = old.count
        if prefix != old.count {
            // A single corrected word between a stable start and an
            // unchanged ending, as in "the space and" → "the speech and".
            if prefix >= 2, old.count <= words.count, prefix + 1 < old.count,
               old[(prefix+1)...].map(key) == words[(prefix+1)..<old.count].map(key) {
                end = old.count
            } else {
                // A revision at the last typed word can erase the entire
                // left anchor. Find the beginning of the unsent phrase instead.
                // Do not jump to a later repetition across new speech.
                guard prefix > 0 else { return false }
                let lo = max(1, old.count - 3), hi = min(words.count, old.count + 3)
                guard lo <= hi else { return false }
                let left = old.suffix(3).map(key)
                let matches = (lo...hi).filter { cut in
                    cut >= 3 && old.count >= 4 && words[(cut-3)..<cut].map(key) == left
                }
                if matches.count == 1, let cut = matches.first, prefix <= old.count - 3 {
                    end = cut
                } else {
                    guard !nextWords.isEmpty, old.count - prefix <= 3 else { return false }
                    // Prefer a phrase, falling back to one distinctive word.
                    // Never consume a newly spoken repeat of the same anchor.
                    let tail = words[prefix...].map(key)
                    var anchor: Int?
                    for n in (1...nextWords.count).reversed() {
                        if n == 1 && nextWords[0].count < 2 { continue }
                        let matches = tail.indices.filter { tail[$0...].starts(with: nextWords.prefix(n)) }
                        if matches.count > 1 { return false }
                        if let first = matches.first {
                            anchor = prefix + first
                            break
                        }
                    }
                    guard let cut = anchor, cut > prefix, cut - prefix <= 3, (lo...hi).contains(cut)
                    else { return false }
                    end = cut
                }
            }
        }
        revised = true
        sent = String(text[..<words[end-1].endIndex])
        return true
    }
}

@MainActor
final class CursorInput {
    private let pid: pid_t
    private let element: AXUIElement
    private let window: AXUIElement
    private let clicks: [UInt32]
    private var words = StableWords()
    var revised: Bool { words.revised }
    var waiting: Bool { words.waiting }
    let name: String
    private(set) var detached = false

    private static func clickCounts() -> [UInt32] {
        [CGEventType.leftMouseDown, .rightMouseDown, .otherMouseDown].map {
            CGEventSource.counterForEventType(.combinedSessionState, eventType: $0)
        }
    }

    private static func focusedWindow(_ pid: pid_t) -> AXUIElement? {
        let app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, 0.12)
        guard let w = Target.read(app, kAXFocusedWindowAttribute),
              CFGetTypeID(w) == AXUIElementGetTypeID() else { return nil }
        return unsafeDowncast(w, to: AXUIElement.self)
    }

    private static func allowed(_ element: AXUIElement) -> Bool {
        guard !IsSecureEventInputEnabled(), CGPreflightPostEventAccess(),
              Target.read(element, kAXSubroleAttribute) as? String != kAXSecureTextFieldSubrole,
              let role = Target.read(element, kAXRoleAttribute) as? String else { return false }
        // Custom text surfaces can expose only a group or the host window.
        return [kAXTextAreaRole, kAXTextFieldRole, kAXComboBoxRole, "AXSearchField",
                "AXWebArea", kAXGroupRole, kAXWindowRole, "AXTerminal"].contains(role)
    }

    init?(onlyIn owner: pid_t? = nil) {
        guard AXIsProcessTrusted(), let app = NSWorkspace.shared.frontmostApplication,
              owner == nil || owner == app.processIdentifier,
              let focus = Target.focus(), Self.allowed(focus) else { return nil }
        var id: pid_t = 0
        guard AXUIElementGetPid(focus, &id) == .success, id == app.processIdentifier,
              let window = Self.focusedWindow(id) else { return nil }
        self.window = window
        element = focus
        pid = id
        name = app.localizedName ?? "Cursor"
        clicks = Self.clickCounts()
    }

    static func insertAtCursor(_ text: String) -> Bool {
        destination()?(text) == true
    }

    // Bind at the key press. Do not refocus, or fall through to keystrokes
    // after a failed field write. A terminal may expose no caret at all.
    static func destination(report: @escaping @MainActor (String) -> Void = { _ in }) -> (@MainActor (String) -> Bool)? {
        guard !IsSecureEventInputEnabled(),
              let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier,
              pid != ProcessInfo.processInfo.processIdentifier else { return nil }
        let clicks = clickCounts()
        let keys = CGEventSource.counterForEventType(.combinedSessionState, eventType: .keyDown)
        let write: @MainActor (String) -> Bool
        if let target = Target.capture(onlyIn: pid), target.writable {
            write = { text in
                guard target.insert(text) else { report("Field changed or refused insertion. Draft kept."); return false }
                return true
            }
        } else if let cursor = CursorInput(onlyIn: pid) {
            write = { text in
                // Only explicit draft/history insertion may invoke Paste.
                // Keep live keystrokes free of Return, Tab and escape codes.
                guard DraftPaste.requiresPaste(text) else {
                    guard cursor.update(text, final:true) else {
                        report("Typing stopped. Check the field before retrying.")
                        return false
                    }
                    return true
                }
                let board = NSPasteboard.general
                return DraftPaste.perform(text, board:board, report:report, current: {
                    cursor.stillHere() && keys == CGEventSource.counterForEventType(.combinedSessionState, eventType:.keyDown)
                }, paste: {
                    let version = board.changeCount
                    guard let item = SelectionCopy.editItem(pid,title:"Paste",key:"V"), cursor.stillHere(),
                          keys == CGEventSource.counterForEventType(.combinedSessionState, eventType:.keyDown),
                          board.changeCount == version else { return false }
                    return AXUIElementPerformAction(item,kAXPressAction as CFString) == .success
                })
            }
        } else { return nil }
        return { text in
            guard !text.isEmpty else { report("This view has no text. Choose Transcript or Original."); return false }
            guard !IsSecureEventInputEnabled() else { report("Secure input is active. Draft kept."); return false }
            guard clicks == clickCounts(),
                  keys == CGEventSource.counterForEventType(.combinedSessionState, eventType:.keyDown) else {
                report("Keyboard or pointer input changed. Press Dictate at the intended cursor.")
                return false
            }
            return write(text)
        }
    }

    func stillHere() -> Bool {
        guard !detached, NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
              clicks == Self.clickCounts(), let current = Target.focus(), CFEqual(current, element),
              let w = Self.focusedWindow(pid), CFEqual(w, window), Self.allowed(current) else {
            detached = true
            return false
        }
        return true
    }

    func update(_ text: String, final: Bool) -> Bool {
        guard stillHere(), let added = words.advance(text, final: final) else { return false }
        if added.isEmpty { return true }
        guard added.utf16.count <= 8192 else { detached = true; return false }
        // Quartz carries at most 20 UTF-16 units per event. Split only
        // between graphemes. Post to the original process, never globally.
        var part = [UInt16]()
        func send() -> Bool {
            guard stillHere(),
                  let down = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: true),
                  let up = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: false) else { return false }
            for event in [down, up] {
                event.flags = []
                event.keyboardSetUnicodeString(stringLength: part.count, unicodeString: part)
                event.postToPid(pid)
            }
            part.removeAll(keepingCapacity: true)
            return true
        }
        for character in added {
            let units = character.utf16
            guard units.count <= 20 else { detached = true; return false }
            if part.count + units.count > 20 && !send() { detached = true; return false }
            part.append(contentsOf: units)
        }
        return send()
    }
}

/// Ask the host to paste plain text as one operation so terminal paste
/// protection can handle line breaks. Never simulate Return or send escapes.
@MainActor
enum DraftPaste {
    static func requiresPaste(_ text: String) -> Bool {
        text.utf16.count > 8192 || text.contains { $0.isNewline || $0 == "\t" || $0.utf16.count > 20 }
    }

    static func perform(_ text:String, board:NSPasteboard, report:(String) -> Void = { _ in },
                        current:() -> Bool, paste:() -> Bool) -> Bool {
        func reject(_ reason:String) -> Bool { report(reason); return false }
        guard current() else { return reject("Destination changed. Draft kept.") }
        guard !text.isEmpty, text.utf8.count <= 1_048_576,
              !text.unicodeScalars.contains(where: {
                  ($0.value < 32 && ![9,10,13].contains($0.value)) || (127...159).contains($0.value)
              }) else { return reject("Paste needs plain text under 1 MiB without terminal controls.") }
        let initial = board.changeCount
        guard !ClipboardPolicy.protectedCopy(board) else { return reject("Clipboard is protected. Use Copy transcript to replace it yourself.") }
        let unavailable = "Cannot preserve the current clipboard. Use Copy transcript and paste manually."
        guard let items = board.pasteboardItems, items.count <= 16 else { return reject(unavailable) }
        var previous = [NSPasteboardItem]()
        var remaining = 4 * 1024 * 1024
        for item in items {
            let saved = NSPasteboardItem()
            guard !item.types.isEmpty, item.types.count <= 32 else { return reject(unavailable) }
            for type in item.types {
                guard let bytes = item.data(forType:type), bytes.count <= remaining,
                      saved.setData(bytes,forType:type) else { return reject(unavailable) }
                remaining -= bytes.count
            }
            previous.append(saved)
        }
        let payload = NSPasteboardItem()
        guard payload.setString(text,forType:.string),
              payload.setData(Data(),forType:.init("org.nspasteboard.TransientType")),
              current(), board.changeCount == initial else { return reject("Destination or clipboard changed. Draft kept.") }
        board.clearContents()
        let written = board.writeObjects([payload])
        let generation = board.changeCount
        func restore() {
            guard board.changeCount == generation else { return }
            board.clearContents()
            if !previous.isEmpty { board.writeObjects(previous) }
        }
        guard written, current(), board.changeCount == generation,
              board.string(forType:.string) == text, board.changeCount == generation else {
            restore()
            return reject("Destination or clipboard changed. Draft kept.")
        }
        guard paste() else {
            restore()
            return reject("Paste unavailable. Use Copy transcript and paste manually.")
        }
        // AXPress can return just before the application reads the pasteboard.
        Task { @MainActor in
            try? await Task.sleep(for:.milliseconds(500))
            restore()
        }
        return true
    }
}
