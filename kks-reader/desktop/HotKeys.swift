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
    var save: (([Shortcut]) -> Bool)?
    private var strokes:[Shortcut] = []
    private var settle:Task<Void,Never>?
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

    func present() {
        settle?.cancel()
        strokes = []
        prompt.stringValue = "Press up to four keys · Esc cancels"
        center()
        NSApp.activate()
        makeKeyAndOrderFront(nil)
    }

    override func resignKey() { settle?.cancel(); super.resignKey(); orderOut(nil) }
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard event.type == .keyDown else { return false }
        keyDown(with: event)
        return true
    }
    override func keyDown(with event: NSEvent) {
        guard !event.isARepeat else { return }
        if event.keyCode == kVK_Escape { orderOut(nil); return }
        guard let chord = Shortcut.chord(event, second: !strokes.isEmpty) else {
            prompt.stringValue = "Include ⌃, ⌥ or ⌘, or use a function key"
            return
        }
        accept(chord)
    }
    func accept(_ key: Shortcut) {
        settle?.cancel()
        if key.code == UInt32(kVK_Escape) && key.modifiers == 0 { orderOut(nil); return }
        strokes.append(key)
        prompt.stringValue = strokes.map(\.label).joined(separator:"  ›  ") + "   …"
        if strokes.count == 4 { finishRecording(); return }
        settle = Task { [weak self] in
            do { try await Task.sleep(for:.milliseconds(1400)) } catch { return }
            self?.finishRecording()
        }
    }
    private func finishRecording() {
        guard isVisible, !strokes.isEmpty else { return }
        let accepted = save?(strokes)
        strokes = []
        if accepted == true { orderOut(nil) }
        else { prompt.stringValue = "Unavailable. Try another shortcut." }
    }
}


enum Binding: UInt32, CaseIterable {
    // IDs 1–4 match preferences from the first workspace release.
    case dictate = 1, keep, workspace, read, drafts, copyLast, copyOriginal
    case history, reader, notes, addSelection, useClipboard, lastDraft
    case screenshot, recording, play, stop, back, forward, follow, copyReader, pin
    case streaming, remember, addNote, rolling, timeline, macAudio, readClipboard, switchReading, pauseTake, toggleTake, dictateRaw

    var group: String {
        switch self {
        case .dictate, .dictateRaw, .pauseTake, .toggleTake, .keep, .drafts, .copyLast, .copyOriginal, .streaming, .rolling, .timeline, .macAudio: "Dictation"
        case .play, .stop, .back, .forward, .follow, .copyReader, .read, .reader, .pin, .readClipboard, .switchReading: "Reader"
        case .screenshot, .recording, .remember, .addSelection, .useClipboard, .lastDraft: "Capture"
        case .history, .workspace, .notes, .addNote: "Workspace"
        }
    }
    var name: String {
        switch self {
        case .dictate: "Dictate / Finish / Insert"
        case .dictateRaw: "Start without cleanup or additions"
        case .toggleTake: "Show / Hide Dictation"
        case .pauseTake: "Pause / Resume"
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
        case .toggleTake: Shortcut(code: UInt32(kVK_ANSI_D), modifiers: UInt32(controlKey | optionKey | shiftKey), label: "⌃⌥⇧D")
        case .pauseTake: Shortcut(code: UInt32(kVK_ANSI_P), modifiers: UInt32(controlKey | optionKey), label: "⌃⌥P")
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
    private var tails = [Binding:[Shortcut]]()
    private var pending:[Shortcut] = []
    var hint: ((String?) -> Void)?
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
        return ([first] + (tails[key] ?? [])).map(\.label).joined(separator:"  ›  ")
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
                let rest = defaults.data(forKey:key.preference + ".tail").flatMap {
                    try? PropertyListDecoder().decode([Shortcut].self,from:$0)
                } ?? (second.map { [$0] } ?? [])
                _ = bind(value,to:key,tail:rest,save:false)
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

    private func active(_ key: Binding) -> Bool { (key != .keep && key != .pauseTake && key != .toggleTake) || taking }

    // Only the prefixes and single shortcuts stay registered. A plain
    // follow-up letter is captured just during the chord's short lifetime.
    func releasePressed() {
        pressed.removeAll()
        reset()
    }

    func reset() {
        timeout?.cancel()
        timeout = nil
        if !pending.isEmpty { hint?(nil) }
        pending = []
        let needed = Set(chords.compactMap { active($0.key) ? $0.value : nil })
        for (key, entry) in refs where !needed.contains(key) {
            UnregisterEventHotKey(entry.ref)
            pressed.remove(entry.id)
            refs[key] = nil
        }
    }

    func press(_ stroke: Shortcut) {
        if recording?(stroke) == true { reset(); return }
        if !pending.isEmpty && stroke == Binding.keep.standard { reset(); return }
        let prefix = pending + [stroke]
        let matches = chords.keys.filter { key in
            active(key) && chords[key] == prefix.first && (tails[key] ?? []).starts(with:prefix.dropFirst())
        }.sorted { $0.rawValue < $1.rawValue }
        let fallback = matches.first { tails[$0,default:[]].count + 1 == prefix.count }
        let next = matches.filter { $0 != fallback }
        if next.isEmpty {
            let retry = !pending.isEmpty && fallback == nil
            reset()
            if let fallback { action?(fallback) }
            else if retry { press(stroke) }
            return
        }
        // Only the next strokes are global while a prefix is pending.
        reset()
        var labels:[String] = []
        for key in next {
            guard let tail = tails[key], register(tail[prefix.count-1]) else {
                reset()
                problem?("Next key unavailable")
                return
            }
            let label = tail[prefix.count-1].label + "  " + (tail.count == prefix.count ? key.name : "…")
            if !labels.contains(label) { labels.append(label) }
        }
        if let cancel = Binding.keep.standard { _ = register(cancel) }
        pending = prefix
        if let fallback { labels.append("Wait  " + fallback.name) }
        hint?(prefix.map(\.label).joined(separator:" › ") + "\n" + labels.prefix(6).joined(separator:"\n"))
        timeout = Task { [weak self] in
            do { try await Task.sleep(for:.milliseconds(1400)) } catch { return }
            guard let self, self.pending == prefix else { return }
            self.reset()
            if let fallback, self.active(fallback) { self.action?(fallback) }
        }
    }

    func bind(_ value: Shortcut?, to key: Binding, second: Shortcut? = nil, tail:[Shortcut] = [], save: Bool = true) -> Bool {
        guard handler != nil else { return false }
        reset()
        let rest = second.map { [$0] } ?? tail
        if let value {
            guard rest.count <= 3, !rest.contains(where:{ $0 == Binding.keep.standard }),
                  !chords.contains(where: { id, first in
                    id != key && first == value && tails[id,default:[]] == rest
                  }), register(value) else { return false }
        }
        chords[key] = value
        tails[key] = value == nil ? nil : rest
        reset()
        if save {
            let encoder = PropertyListEncoder()
            defaults.set(value.flatMap { try? encoder.encode($0) },forKey:key.preference)
            defaults.set(tails[key].flatMap { try? encoder.encode($0) },forKey:key.preference + ".tail")
            defaults.removeObject(forKey:key.preference + ".second")
            defaults.set(value == nil,forKey:key.preference + ".off")
        }
        return true
    }

    func interceptEscape(_ active: Bool) {
        taking = active
        reset()
        if active, let first = chords[.keep], !register(first) { problem?("Draft shortcut unavailable") }
        if active, let first = chords[.toggleTake], !register(first) { problem?("Dictation panel shortcut unavailable") }
        if active, let first = chords[.pauseTake], !register(first) { problem?("Pause shortcut unavailable") }
    }

    func close() {
        reset()
        refs.values.forEach { UnregisterEventHotKey($0.ref) }
        refs.removeAll()
        if let handler { RemoveEventHandler(handler) }
        handler = nil
    }
}
