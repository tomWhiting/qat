import AppKit
import Carbon

struct Shortcut: Codable, Hashable {
    static func == (l: Self, r: Self) -> Bool { l.code == r.code && l.modifiers == r.modifiers }
    func hash(into h: inout Hasher) { h.combine(code); h.combine(modifiers) }
    let code: UInt32
    let modifiers: UInt32
    let label: String
    static let standard = Shortcut(code: UInt32(kVK_ANSI_D),
        modifiers: UInt32(controlKey | optionKey), label: "⌃⌥D")

    static func chord(_ event: NSEvent, second: Bool = false) -> Shortcut? {
        let flags = event.modifierFlags
        let functions = [kVK_F1, kVK_F2, kVK_F3, kVK_F4, kVK_F5, kVK_F6,
                         kVK_F7, kVK_F8, kVK_F9, kVK_F10, kVK_F11, kVK_F12,
                         kVK_F13, kVK_F14, kVK_F15, kVK_F16, kVK_F17, kVK_F18, kVK_F19, kVK_F20]
        let key: String
        if let index = functions.firstIndex(of: Int(event.keyCode)) {
            key = "F\(index + 1)"
        } else if let special = [kVK_Return: "↩", kVK_Tab: "⇥", kVK_Delete: "⌫",
                                 kVK_LeftArrow: "←", kVK_RightArrow: "→", kVK_UpArrow: "↑",
                                 kVK_DownArrow: "↓", kVK_ForwardDelete: "⌦"][Int(event.keyCode)] {
            guard second || !flags.intersection([.control, .option, .command]).isEmpty else { return nil }
            key = special
        } else {
            guard second || !flags.intersection([.control, .option, .command]).isEmpty,
                  let value = event.characters(byApplyingModifiers: []), value.count == 1,
                  let scalar = value.unicodeScalars.first, scalar.value >= 32,
                  scalar.value < 0xf700 else { return nil }
            key = value == " " ? "Space" : value.uppercased()
        }
        var mask: UInt32 = 0
        var label = ""
        let choices: [(NSEvent.ModifierFlags, Int, String)] = [
            (.control, controlKey, "⌃"), (.option, optionKey, "⌥"),
            (.shift, shiftKey, "⇧"), (.command, cmdKey, "⌘")
        ]
        for (flag, bit, symbol) in choices where flags.contains(flag) {
            mask |= UInt32(bit)
            label += symbol
        }
        return Shortcut(code: UInt32(event.keyCode), modifiers: mask, label: label + key)
    }
}

/// Only receives keys typed into this panel. No global keyboard monitor.
@MainActor
final class ShortcutPanel: NSPanel {
    private let prompt = NSTextField(labelWithString: "Press a shortcut or Esc to cancel")
    var save: ((Shortcut, Shortcut?) -> Bool)?
    private var first: Shortcut?
    private var pair = false
    override var canBecomeKey: Bool { true }

    init() {
        super.init(contentRect: NSRect(x: 0, y: 0, width: 308, height: 60),
                   styleMask: [.titled, .closable], backing: .buffered, defer: false)
        isReleasedWhenClosed = false
        title = "Dictation shortcut"
        level = .floating
        prompt.frame = NSRect(x: 6, y: 20, width: 296, height: 20)
        prompt.alignment = .center
        contentView?.addSubview(prompt)
    }

    func present(pair: Bool) {
        self.pair = pair
        first = nil
        prompt.stringValue = pair ? "Press the first shortcut · Esc cancels" : "Press a shortcut · Esc cancels"
        center()
        NSApp.activate()
        makeKeyAndOrderFront(nil)
    }

    override func resignKey() { super.resignKey(); orderOut(nil) }
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard event.type == .keyDown else { return false }
        keyDown(with: event)
        return true
    }
    override func keyDown(with event: NSEvent) {
        guard !event.isARepeat else { return }
        if event.keyCode == kVK_Escape { orderOut(nil); return }
        guard let chord = Shortcut.chord(event, second: first != nil) else {
            prompt.stringValue = "Include ⌃, ⌥ or ⌘, or use a function key"
            return
        }
        accept(chord)
    }
    func accept(_ key: Shortcut) {
        if pair && first == nil {
            first = key
            prompt.stringValue = "\(key.label)    ›    Press the second key"
            return
        }
        let accepted = save?(first ?? key, first == nil ? nil : key)
        first = nil
        if accepted == true { orderOut(nil) }
        else { prompt.stringValue = "Unavailable. Try another shortcut." }
    }
}


enum Binding: UInt32, CaseIterable {
    // IDs 1–4 match preferences from the first workspace release.
    case dictate = 1, keep, workspace, read, drafts, copyLast, copyOriginal
    case history, reader, notes, addSelection, useClipboard, lastDraft
    case screenshot, recording, play, stop, back, forward, follow, copyReader, pin
    case streaming, remember, addNote, rolling, timeline, macAudio, readClipboard, switchReading

    var group: String {
        switch self {
        case .dictate, .keep, .drafts, .copyLast, .copyOriginal, .streaming, .rolling, .timeline, .macAudio: "Dictation"
        case .play, .stop, .back, .forward, .follow, .copyReader, .read, .reader, .pin, .readClipboard, .switchReading: "Reader"
        case .screenshot, .recording, .remember, .addSelection, .useClipboard, .lastDraft: "Capture"
        case .history, .workspace, .notes, .addNote: "Workspace"
        }
    }
    var name: String {
        switch self {
        case .dictate: "Dictate / Finish"
        case .keep: "Keep as draft"
        case .workspace: "Show / Hide workspace"
        case .read: "Read selection"
        case .readClipboard: "Read clipboard"
        case .switchReading: "Original / Spoken"
        case .drafts: "Recent dictations"
        case .copyLast: "Copy last dictation"
        case .copyOriginal: "Copy original words"
        case .history: "History"
        case .reader: "Show / Hide Reader"
        case .notes: "Notes & links"
        case .addSelection: "Add selection"
        case .useClipboard: "Use Clipboard"
        case .lastDraft: "Add last dictation"
        case .screenshot: "Take screenshot"
        case .recording: "Record screen region"
        case .play: "Play / Pause"
        case .stop: "Stop reading"
        case .back: "Back five seconds"
        case .forward: "Forward five seconds"
        case .follow: "Follow speech"
        case .copyReader: "Copy from Reader"
        case .pin: "Keep Reader item"
        case .streaming: "Stream into field"
        case .remember: "Remember new copies"
        case .addNote: "Save note"
        case .rolling: "Microphone in background · Start / Stop"
        case .timeline: "Voice timeline"
        case .macAudio: "Mac playback · Start / Stop"
        }
    }
    var preference: String { self == .dictate ? "shortcut" : "shortcut.\(rawValue)" }
    var standard: Shortcut? {
        switch self {
        case .dictate: .standard
        case .keep: Shortcut(code: UInt32(kVK_Escape), modifiers: 0, label: "Esc")
        case .reader: Shortcut(code: UInt32(kVK_ANSI_B), modifiers: UInt32(controlKey | optionKey), label: "⌃⌥B")
        case .workspace: Shortcut(code: UInt32(kVK_ANSI_W), modifiers: UInt32(controlKey | optionKey), label: "⌃⌥W")
        case .readClipboard: Shortcut(code: UInt32(kVK_ANSI_R), modifiers: UInt32(controlKey | optionKey | shiftKey), label: "⌃⌥⇧R")
        case .read: Shortcut(code: UInt32(kVK_ANSI_R), modifiers: UInt32(controlKey | optionKey), label: "⌃⌥R")
        default: nil
        }
    }
}

@MainActor
final class HotKeys {
    private var handler: EventHandlerRef?
    private var refs = [Shortcut: (id: UInt32, ref: EventHotKeyRef)]()
    private var nextID: UInt32 = 0
    private var seconds = [Binding: Shortcut]()
    private var pending: Shortcut?
    private var timeout: Task<Void, Never>?
    private var taking = false
    var recording: ((Shortcut) -> Bool)?
    var problem: ((String) -> Void)?
    private var chords = [Binding: Shortcut]()
    private var pressed = Set<UInt32>()
    private let defaults: UserDefaults
    var action: ((Binding) -> Void)?
    init(defaults: UserDefaults = .standard) { self.defaults = defaults }
    var chord: Shortcut {
        let first = chords[.dictate] ?? .standard
        return Shortcut(code: first.code, modifiers: first.modifiers, label: display(.dictate) ?? first.label)
    }
    func display(_ key: Binding) -> String? {
        guard let first = chords[key] else { return nil }
        return first.label + (seconds[key].map { "  ›  " + $0.label } ?? "")
    }
    func suffix(_ id: UInt32) -> String { Binding(rawValue: id).map(label) ?? "" }
    func label(_ key: Binding) -> String { display(key).map { "     " + $0 } ?? "" }
    func assigned(_ key: Binding) -> Bool { chords[key] != nil }
    func desired(_ key: Binding) -> Shortcut? {
        if defaults.bool(forKey: key.preference + ".off") { return nil }
        if let data = defaults.data(forKey: key.preference),
           let value = try? PropertyListDecoder().decode(Shortcut.self, from: data) { return value }
        return key.standard
    }

    func install() -> Bool {
        var events = [kEventHotKeyPressed, kEventHotKeyReleased].map {
            EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32($0))
        }
        let status = InstallEventHandler(GetEventDispatcherTarget(), { _, event, owner in
            guard let event, let owner else { return OSStatus(eventNotHandledErr) }
            var key = EventHotKeyID()
            let result = GetEventParameter(event, EventParamName(kEventParamDirectObject),
                EventParamType(typeEventHotKeyID), nil, MemoryLayout<EventHotKeyID>.size, nil, &key)
            guard result == noErr, key.signature == 0x4B4B5344 else { return OSStatus(eventNotHandledErr) }
            let keys = Unmanaged<HotKeys>.fromOpaque(owner).takeUnretainedValue()
            let down = GetEventKind(event) == UInt32(kEventHotKeyPressed)
            MainActor.assumeIsolated {
                let id = key.id
                if !down { keys.pressed.remove(id) }
                else if let stroke = keys.refs.first(where: { $0.value.id == id })?.key,
                        keys.pressed.insert(id).inserted { keys.press(stroke) }
            }
            return noErr
        }, events.count, &events, Unmanaged.passUnretained(self).toOpaque(), &handler)
        guard status == noErr else { return false }
        for key in Binding.allCases {
            if let value = desired(key) {
                let second = defaults.data(forKey: key.preference + ".second").flatMap {
                    try? PropertyListDecoder().decode(Shortcut.self, from: $0)
                }
                _ = bind(value, to: key, second: second, save: false)
            }
        }
        return assigned(.dictate)
    }

    private func register(_ stroke: Shortcut) -> Bool {
        if refs[stroke] != nil { return true }
        var ref: EventHotKeyRef?
        nextID &+= 1
        guard RegisterEventHotKey(stroke.code, stroke.modifiers,
              EventHotKeyID(signature: 0x4B4B5344, id: nextID),
              GetEventDispatcherTarget(), 0, &ref) == noErr, let ref else { return false }
        refs[stroke] = (nextID, ref)
        return true
    }

    private func active(_ key: Binding) -> Bool { key != .keep || taking }

    // Only the prefixes and single shortcuts stay registered. A plain
    // second letter is captured just during the chord's short lifetime.
    func releasePressed() {
        pressed.removeAll()
        reset()
    }

    func reset() {
        timeout?.cancel()
        timeout = nil
        pending = nil
        let needed = Set(chords.compactMap { active($0.key) ? $0.value : nil })
        for (key, entry) in refs where !needed.contains(key) {
            UnregisterEventHotKey(entry.ref)
            pressed.remove(entry.id)
            refs[key] = nil
        }
    }

    func press(_ stroke: Shortcut) {
        if recording?(stroke) == true { reset(); return }
        if let first = pending {
            if stroke.code == UInt32(kVK_Escape), stroke.modifiers == 0 {
                reset()
                return
            }
            let key = seconds.first { active($0.key) && chords[$0.key] == first && $0.value == stroke }?.key
            reset()
            if let key { action?(key); return }
        }
        let matching = chords.keys.filter { active($0) && chords[$0] == stroke }
        guard let first = matching.first else { return }
        if seconds[first] == nil { action?(first); return }
        for key in matching {
            guard let follow = seconds[key], register(follow) else {
                reset()
                problem?("Second key unavailable")
                return
            }
        }
        if let cancel = Binding.keep.standard { _ = register(cancel) }
        pending = stroke
        timeout = Task { [weak self] in
            do { try await Task.sleep(for: .milliseconds(1400)) } catch { return }
            self?.reset()
        }
    }

    func bind(_ value: Shortcut?, to key: Binding, second: Shortcut? = nil, save: Bool = true) -> Bool {
        guard handler != nil else { return false }
        reset()
        if let value {
            guard !chords.contains(where: { id, first in
                id != key && first == value && (second == nil || seconds[id] == nil || seconds[id] == second)
            }), register(value) else { return false }
            if let second, !register(second) { reset(); return false }
        }
        chords[key] = value
        seconds[key] = value == nil ? nil : second
        reset()
        if save {
            let encoder = PropertyListEncoder()
            defaults.set(value.flatMap { try? encoder.encode($0) }, forKey: key.preference)
            defaults.set(seconds[key].flatMap { try? encoder.encode($0) }, forKey: key.preference + ".second")
            defaults.set(value == nil, forKey: key.preference + ".off")
        }
        return true
    }

    func interceptEscape(_ active: Bool) {
        taking = active
        reset()
        if active, let first = chords[.keep], !register(first) { problem?("Draft shortcut unavailable") }
    }

    func close() {
        timeout?.cancel()
        refs.values.forEach { UnregisterEventHotKey($0.ref) }
        refs.removeAll()
        if let handler { RemoveEventHandler(handler) }
        handler = nil
    }
}
