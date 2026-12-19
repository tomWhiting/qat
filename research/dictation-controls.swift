// No microphone or access to existing clipboard contents. The trial owns
// its defaults and its pasteboard. No events are sent to applications.
import AppKit
import Carbon

@main @MainActor
struct Trial {
    static func main() {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.accessory)
        var words = StableWords()
        precondition(words.advance("the new", final: false) == "")
        precondition(words.advance("the next", final: false) == "the")
        precondition(words.advance("the next day", final: false) == " next")
        precondition(words.advance("the next day\r\n🍊", final: true) == " day  🍊")
        precondition(words.advance("different", final: true) == nil)
        var corrected = StableWords()
        let earlier = "showing the the the space and"
        let newer = "showing the the the speech and where it is"
        precondition(corrected.advance(earlier, final: false) == "")
        precondition(corrected.advance(earlier + " when", final: false) == earlier)
        precondition(corrected.advance(newer, final: false) == "")
        precondition(corrected.advance(newer + " now", final: false) == " where it is")
        precondition(corrected.advance(newer + " now.", final: true) == " now.")
        let suite = "au.ablative.kks.control." + UUID().uuidString
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        for key in Binding.allCases { defaults.set(true, forKey: key.preference + ".off") }
        let keys = HotKeys(defaults: defaults)
        _ = keys.install()
        let one = Shortcut(code: UInt32(kVK_F16), modifiers: UInt32(cmdKey | controlKey), label: "⌃⌘F16")
        let two = Shortcut(code: UInt32(kVK_F17), modifiers: UInt32(cmdKey | controlKey), label: "⌃⌘F17")
        precondition(keys.bind(one, to: .copyLast))
        precondition(keys.bind(two, to: .keep))
        let leader = Shortcut(code: UInt32(kVK_F18), modifiers: UInt32(cmdKey | controlKey), label: "⌃⌘F18")
        let x = Shortcut(code: UInt32(kVK_ANSI_X), modifiers: 0, label: "X")
        let y = Shortcut(code: UInt32(kVK_ANSI_Y), modifiers: 0, label: "Y")
        precondition(keys.bind(leader, to: .reader, second: x))
        precondition(keys.bind(leader, to: .notes, second: y))
        precondition(keys.bind(leader, to: .drafts))
        precondition(!keys.bind(leader, to: .history, second: y))
        var actions = [Binding]()
        keys.action = { actions.append($0) }
        keys.press(leader)
        precondition(actions.isEmpty)
        keys.press(Binding.keep.standard!)
        keys.press(x)
        precondition(actions.isEmpty)
        keys.press(leader)
        keys.press(x)
        keys.press(leader)
        keys.press(y)
        precondition(actions == [.reader, .notes])
        precondition(!keys.bind(one, to: .keep) && keys.desired(.keep)?.code == two.code)
        precondition(keys.bind(leader,to:.history,tail:[x,y,x]))
        keys.press(leader)
        keys.press(x)
        keys.press(y)
        keys.press(x)
        precondition(actions.removeLast() == .history)
        keys.interceptEscape(true)
        keys.interceptEscape(false)
        keys.close()
        let loaded = HotKeys(defaults: defaults)
        _ = loaded.install()
        precondition(loaded.assigned(.copyLast) && loaded.assigned(.keep))
        precondition(loaded.display(.notes) == "⌃⌘F18  ›  Y")
        precondition(loaded.display(.history) == "⌃⌘F18  ›  X  ›  Y  ›  X")
        loaded.action = { actions.append($0) }
        loaded.press(leader)
        loaded.press(y)
        precondition(actions == [.reader, .notes, .notes])
        precondition(loaded.bind(nil, to: .copyLast) && loaded.desired(.copyLast) == nil)
        loaded.close()
        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }
        let widget = DraftPanel()
        var values = [Draft(text: "new text", original: "new text"), Draft(text: "previous 🪐 text", original: "old text")]
        widget.drafts = { values }
        widget.copy = { text in
            board.clearContents()
            return board.setString(text, forType: .string)
        }
        widget.show()
        func children(_ v: NSView) -> [NSView] { [v] + v.subviews.flatMap(children) }
        let controls = children(widget.panel.body)
        let list = controls.compactMap { $0 as? NSPopUpButton }.first!
        list.selectItem(at: 1)
        precondition(NSApp.sendAction(list.action!, to: list.target, from: list))
        values.insert(Draft(text: "latest", original: "latest"), at: 0)
        widget.refresh()
        let buttons = controls.compactMap { $0 as? ActionButton }
        let copy = buttons.first { $0.title == "Copy" }!
        copy.performClick(nil)
        precondition(board.string(forType: .string) == "previous 🪐 text")
        let view = controls.compactMap { $0 as? CopyingTextView }.first!
        view.setSelectedRange(NSRange(location: 9, length: 2))
        copy.performClick(nil)
        precondition(board.string(forType: .string) == "🪐")
        buttons.first { $0.title == "Copy original" }!.performClick(nil)
        precondition(board.string(forType: .string) == "old text")
        values.removeAll()
        widget.refresh()
        precondition(!copy.isEnabled && view.string.isEmpty)
        widget.panel.dismiss()
        print("Draft copying, shortcuts, chord cancellation, shared prefixes, persistence, space/speech correction and divergence passed.")
    }
}
