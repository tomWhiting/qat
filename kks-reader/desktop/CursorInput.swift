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

    // A draft waiting behind a Paste is fresh evidence for word stability,
    // but its proposed suffix has not reached the terminal yet.
    mutating func observe(_ preview: StableWords) { last = preview.last }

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
    private let board: NSPasteboard
    private var words = StableWords()
    private var inFlight = false
    private var pending: (text: String, words: StableWords, keys: UInt32)?
    var revised: Bool { (pending?.words ?? words).revised }
    var waiting: Bool { (pending?.words ?? words).waiting }
    var onFailure: ((String) -> Void)?
    var isCurrentTake: () -> Bool = { true }
    private(set) var problem: String?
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
        guard !IsSecureEventInputEnabled(),
              Target.read(element, kAXSubroleAttribute) as? String != kAXSecureTextFieldSubrole,
              let role = Target.read(element, kAXRoleAttribute) as? String else { return false }
        // Custom text surfaces can expose only a group or the host window.
        return [kAXTextAreaRole, kAXTextFieldRole, kAXComboBoxRole, "AXSearchField",
                "AXWebArea", kAXGroupRole, kAXWindowRole, "AXTerminal"].contains(role)
    }

    init?(onlyIn owner: pid_t? = nil, board: NSPasteboard = .general) {
        guard AXIsProcessTrusted(), let app = NSWorkspace.shared.frontmostApplication,
              app.processIdentifier != getpid(),
              owner == nil || owner == app.processIdentifier,
              let focus = Target.focus(), Self.allowed(focus) else { return nil }
        var id: pid_t = 0
        guard AXUIElementGetPid(focus, &id) == .success, id == app.processIdentifier,
              let window = Self.focusedWindow(id) else { return nil }
        self.window = window
        self.board = board
        element = focus
        pid = id
        name = app.localizedName ?? "Cursor"
        clicks = Self.clickCounts()
    }

    // Bind at the key press. Do not refocus, or fall through to keystrokes
    // after a failed field write. A terminal may expose no caret at all.
    static func destination(report: @escaping @MainActor (String) -> Void = { _ in }) -> (@MainActor (String) -> Bool)? {
        guard AXIsProcessTrusted() else {
            report("Field access needed. Enable KKS Dictate in System Settings → Privacy & Security → Accessibility.")
            return nil
        }
        guard !IsSecureEventInputEnabled() else { report("Secure input is active. Draft kept."); return nil }
        guard let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier,
              pid != ProcessInfo.processInfo.processIdentifier else {
            report("Click in the destination app, then press Insert again.")
            return nil
        }
        let clicks = clickCounts()
        let keys = CGEventSource.counterForEventType(.combinedSessionState, eventType: .keyDown)
        let write: @MainActor (String) -> Bool
        if let target = Target.capture(onlyIn: pid), target.writable {
            write = { text in
                guard target.insert(text) else { report("Field changed or refused insertion. Draft kept."); return false }
                return true
            }
        } else if let cursor = CursorInput(onlyIn: pid) {
            write = { cursor.paste($0, keys:keys, report:report) }
        } else {
            report("No writable cursor detected. Click in the destination and press Insert again.")
            return nil
        }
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
        guard !detached, isCurrentTake(), NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
              clicks == Self.clickCounts(), let current = Target.focus(), CFEqual(current, element),
              let w = Self.focusedWindow(pid), CFEqual(w, window), Self.allowed(current) else {
            cancel()
            return false
        }
        return true
    }

    func cancel() {
        detached = true
        pending = nil
    }

    // The Stop/Pause shortcut changes the key counter. Discard a queued
    // provisional suffix and let the final supply it from the last paste.
    func awaitFinal() {
        pending = nil
    }

    // A custom editor can interpret the physical key and discard all
    // Unicode carried on that key. Always use the host's own Paste action.
    private func paste(_ text: String, keys: UInt32, report: (String) -> Void,
                       settled: @escaping @MainActor () -> Void = {}) -> Bool {
        func current() -> Bool {
            stillHere() && keys == CGEventSource.counterForEventType(.combinedSessionState, eventType:.keyDown)
        }
        return DraftPaste.perform(text, board:board, report:report, current:current, paste:{
            let version = board.changeCount
            guard let item = SelectionCopy.editItem(pid,title:"Paste",key:"V"),
                  current(), board.changeCount == version else { return false }
            return AXUIElementPerformAction(item,kAXPressAction as CFString) == .success
        }, settled:settled)
    }

    func update(_ text: String, final: Bool) -> Bool {
        var next = words
        guard stillHere(), let added = next.advance(text, final:final) else {
            cancel()
            return false
        }
        pending = nil
        if added.isEmpty { words = next; return true }
        let keys = CGEventSource.counterForEventType(.combinedSessionState, eventType:.keyDown)
        pending = (added, next, keys)
        // Keep only the latest candidate. A final may supersede an
        // unpasted draft, including a correction of those same words.
        if inFlight { words.observe(next); return true }
        return deliver()
    }

    private func deliver() -> Bool {
        guard let batch = pending else { return true }
        pending = nil
        inFlight = true
        let accepted = paste(batch.text, keys:batch.keys, report:{ problem = $0 }) { [self] in
            inFlight = false
            if pending != nil, isCurrentTake(), !deliver() {
                onFailure?(problem ?? "Paste stopped. Check Recent dictations.")
            }
        }
        guard accepted else { inFlight = false; cancel(); return false }
        words = batch.words
        return true
    }
}

/// Ask the host to paste plain text as one operation so terminal paste
/// protection can handle line breaks. Never simulate Return or send escapes.
@MainActor
enum DraftPaste {
    private static var restores = [NSPasteboard.Name: () -> Void]()

    static func restoreOnQuit() {
        for restore in restores.values { restore() }
        restores.removeAll()
    }

    static func perform(_ text:String, board:NSPasteboard, report:(String) -> Void = { _ in },
                        current:() -> Bool, paste:() -> Bool,
                        settled: @escaping @MainActor () -> Void = {}) -> Bool {
        func reject(_ reason:String) -> Bool { report(reason); return false }
        guard current() else { return reject("Destination changed. Draft kept.") }
        guard !text.isEmpty, text.utf8.count <= 1_048_576,
              !text.unicodeScalars.contains(where: {
                  ($0.value < 32 && ![9,10,13].contains($0.value)) || (127...159).contains($0.value)
              }) else { return reject("Paste needs plain text under 1 MiB without terminal controls.") }
        guard restores[board.name] == nil else { return reject("Previous paste still in progress. Draft kept.") }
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
        restores[board.name] = restore
        Task { @MainActor in
            try? await Task.sleep(for:.milliseconds(500))
            guard let finish = restores.removeValue(forKey:board.name) else { return }
            finish()
            settled()
        }
        return true
    }
}
