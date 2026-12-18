// Feed only the desktop replay's generated JSON lines. The editor is an
// isolated NSTextView. No permission prompts, focused user field or microphone.
import AppKit
import QuartzCore

private func report(_ text: String) {
    FileHandle.standardError.write(Data((text + "\n").utf8))
}

@MainActor
final class Editor: FieldEditor {
    let view = NSTextView(frame: NSRect(x: 0, y: 0, width: 450, height: 80))
    let before = "First 🪐 "
    let after = " · after"
    var focused = true
    var accessibility = false
    var leaveSelected = false
    var writes = [String]()
    var reject = false
    var changeAfterSelection = false
    var start: Int { before.utf16.count }
    var focusedSelection: NSRange? {
        guard focused else { return nil }
        return accessibility ? view.accessibilitySelectedTextRange() : view.selectedRange()
    }
    var characterCount: Int? {
        accessibility ? view.accessibilityNumberOfCharacters() : view.string.utf16.count
    }

    init() {
        view.isRichText = false
        view.isAutomaticQuoteSubstitutionEnabled = false
        view.isAutomaticTextReplacementEnabled = false
        view.string = before + after
        view.setSelectedRange(NSRange(location: start, length: 0))
    }

    func take() -> FieldStream { FieldStream(at: start, count: view.string.utf16.count) }

    func readText(_ r: NSRange) -> String? {
        guard NSMaxRange(r) <= view.string.utf16.count else { return nil }
        if accessibility { return view.accessibilityString(for: r) }
        return (view.string as NSString).substring(with: r)
    }

    func select(_ r: NSRange, from expected: NSRange) -> Bool {
        guard focusedSelection == expected else { return false }
        if accessibility { view.setAccessibilitySelectedTextRange(r) }
        else { view.setSelectedRange(r) }
        if changeAfterSelection { focused = false }
        return true
    }

    func replaceSelection(_ expected: NSRange, with text: String) -> Bool {
        guard !reject, focusedSelection == expected else { return false }
        let offset = view.selectedRange().location
        writes.append(text)
        if accessibility {
            view.setAccessibilitySelectedText(text)
            return true
        }
        view.insertText(text, replacementRange: view.selectedRange())
        if leaveSelected {
            view.setSelectedRange(NSRange(location: offset, length: text.utf16.count))
        }
        return true
    }

    func expect(_ value: String) {
        precondition(view.string.utf16.elementsEqual((before + value + after).utf16))
        precondition(view.selectedRange() == NSRange(location: start + value.utf16.count, length: 0))
    }
}

@main @MainActor
final class FieldTrial: NSObject, NSApplicationDelegate {
    let worker = Worker()
    var editor: Editor!
    var take: FieldStream!
    var times = [Double]()
    var listening: Double?
    var finished = false

    static func main() {
        let app = NSApplication.shared
        let owner = FieldTrial()
        app.delegate = owner
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(owner) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        controls()
        editor = Editor()
        editor.accessibility = true
        report("Direct AX text view length \(editor.characterCount ?? -1), selection \(String(describing: editor.focusedSelection)), external permission \(AXIsProcessTrusted())")
        take = editor.take()
        worker.onReading = { [weak self] in self?.accept($0) }
        worker.onEnd = { [weak self] reason in
            guard let self, self.finished else { fatalError(reason) }
            NSApp.stop(nil)
            NSApp.postEvent(NSEvent.otherEvent(with: .applicationDefined, location: .zero, modifierFlags: [],
                timestamp: 0, windowNumber: 0, context: nil, subtype: 0, data1: 0, data2: 0)!, atStart: false)
        }
        worker.receive(from: .standardInput)
        Task { @MainActor in
            try await Task.sleep(for: .seconds(25))
            fatalError("Replay deadline")
        }
    }

    private func accept(_ event: Reading) {
        let now = CACurrentMediaTime()
        if event.kind == "listening" { listening = now; return }
        if ["level", "model", "signal", "pcm", "device", "segment", "muted", "retry"].contains(event.kind) { return }
        guard let listening, !finished, ["draft","final"].contains(event.kind) else { fatalError(event.kind) }
        precondition(take.revise(event.text, in: editor))
        editor.expect(event.text)
        let ms = Int((now - listening) * 1000)
        report("\(event.kind) \(ms) ms \(event.text)")
        if event.kind == "draft" {
            times.append(now)
        } else {
            precondition(times.count >= 2 && now - times[0] > 1, "Buffered until stop")
            precondition(["garden", "umbrella", "station"].allSatisfy { event.text.lowercased().contains($0) })
            print("field writes", editor.writes, "first to final", Int((now - times[0]) * 1000), "ms")
            finished = true
        }
    }

    private func controls() {
        for selected in [true, false] {
            let f = Editor()
            f.leaveSelected = selected
            let t = f.take()
            for s in ["a", "a café", "a cafe\u{301} 👩🏾‍🚀", "a cafe\u{301} 👩🏾‍🚀!", "a", "a", ""] {
                precondition(t.revise(s, in: f))
                f.expect(s)
            }
            precondition(f.writes.count == 6 && f.writes[1] == " café" && f.writes[3] == "!")
        }
        for fault in 0..<5 {
            let f = Editor()
            let t = f.take()
            precondition(t.revise("red sky", in: f))
            switch fault {
            case 0: f.focused = false
            case 1: f.view.setSelectedRange(NSRange(location: 1, length: 0))
            case 2:
                f.view.string = f.before + "red spy" + f.after
                f.view.setSelectedRange(t.caret)
            case 3: f.reject = true
            default: f.changeAfterSelection = true
            }
            let existing = f.view.string
            precondition(!t.revise("red sun", in: f))
            f.focused = true
            f.reject = false
            f.view.setSelectedRange(t.caret)
            precondition(!t.revise("red sky today", in: f))
            precondition(f.view.string == existing && f.writes.count == 1)
        }
        report("Unicode, revision, duplicate, rollback, focus, cursor, equal-length edit, refusal and lost focus during replacement passed")
    }
}
