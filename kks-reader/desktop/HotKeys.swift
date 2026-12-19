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
    case directField, finish, finishInsert

    var group: String {
        switch self {
        case .dictate, .directField, .finish, .finishInsert, .dictateRaw, .pauseTake, .toggleTake, .keep, .drafts, .copyLast, .copyOriginal, .streaming, .rolling, .timeline, .macAudio: "Dictation"
        case .play, .stop, .back, .forward, .follow, .copyReader, .read, .reader, .pin, .readClipboard, .switchReading: "Reader"
        case .screenshot, .recording, .remember, .addSelection, .useClipboard, .lastDraft: "Capture"
        case .history, .workspace, .notes, .addNote: "Workspace"
        }
    }
    var name: String {
        switch self {
        case .dictate: "Dictate / Finish / Insert"
        case .directField: "Dictate directly into field · no AI edits"
        case .finish: "Finish · while dictating"
        case .finishInsert: "Finish & insert when ready · while dictating"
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

struct ShortcutProfile: Codable, Identifiable, Equatable {
    enum Kind: String, Codable, CaseIterable {
        case draft = "Floating dictation", field = "Direct to field", selection = "Read selection", clipboard = "Read clipboard"
        var reading:Bool { self == .selection || self == .clipboard }
    }
    var id = UUID()
    var name = ""
    var kind = Kind.draft
    var arrangement = ""
    // nil preserves a legacy link to defaults or a saved arrangement.
    // An explicit empty list means no transformations.
    var steps: [PresetStep]?
    var streamField: Bool?
    var model = ""
    var mode = "direct"
    var strokes = [Shortcut]()
    var title:String { name.isEmpty ? kind.rawValue : name }
}

@MainActor
final class HotKeys: ObservableObject {
    private struct Route {
        let keys: [Shortcut]
        let label: String
        let run: () -> Void
    }
    @Published private(set) var profiles = [ShortcutProfile]()
    @Published private(set) var unavailable = Set<UUID>()
    @Published private(set) var defaultPreset:UUID?
    func setDefault(_ id:UUID?) {
        defaultPreset = id
        defaults.set(id?.uuidString,forKey:"shortcut.defaultPreset")
    }
    var preferred:ShortcutProfile? { profiles.first { $0.id == defaultPreset && !$0.kind.reading } }

    @Published private(set) var quickFinish = true
    var launch: ((ShortcutProfile) -> Void)?
    private var listening = false
    private var startingKeys = [Shortcut]()

    func setQuickFinish(_ value:Bool) {
        quickFinish = value
        defaults.set(value,forKey:"shortcut.quickFinish")
        reset()
    }
    func listeningForFinish(_ value:Bool) {
        guard value != listening else { return }
        listening = value
        reset()
        if value {
            for key in [Binding.finish, .finishInsert] {
                if let first = chords[key], !register(first) { problem?("Finish shortcut unavailable") }
            }
        }
    }

    @discardableResult
    func saveProfile(_ value:ShortcutProfile, remove:Bool = false) -> Bool {
        reset()
        let strokes = value.strokes
        let rebinding = profiles.first(where:{ $0.id == value.id })?.strokes != strokes
        if !remove, rebinding, let first = strokes.first {
            guard strokes.count <= 4, !strokes.dropFirst().contains(where:{ $0 == Binding.keep.standard }),
                  !profiles.contains(where:{ $0.id != value.id && $0.strokes == strokes }),
                  !chords.keys.contains(where:{ sequence($0) == strokes }),
                  register(first) else { return false }
        }
        if remove { profiles.removeAll { $0.id == value.id } }
        else if let i = profiles.firstIndex(where:{ $0.id == value.id }) { profiles[i] = value }
        else { profiles.append(value) }
        if remove || rebinding { unavailable.remove(value.id) }
        if remove && defaultPreset == value.id { setDefault(nil) }
        defaults.set(try? PropertyListEncoder().encode(profiles),forKey:"shortcut.profiles")
        reset()
        return true
    }
    private func sequence(_ key:Binding) -> [Shortcut] {
        guard let first = chords[key] else { return [] }
        return [first] + (tails[key] ?? [])
    }

    // Resolve in the current capture context. Never steal a separately assigned single stroke.
    private func routes() -> [Route] {
        let trigger = sequence(.dictate)
        func quick(_ keys:[Shortcut]) -> Bool {
            keys.count == 2 && keys[0] == keys[1] && triggersQuickFinish(keys[0])
        }
        var list = Binding.allCases.compactMap { key -> Route? in
            guard active(key), chords[key] != nil, !(key == .dictate && quick(trigger)) else { return nil }
            if taking && (key == .directField || key == .dictateRaw) { return nil }
            return Route(keys:sequence(key),label:key.name) { [weak self] in
                if let self, !taking, [.directField,.dictateRaw,.dictate].contains(key) {
                    startingKeys = sequence(key)
                }
                self?.action?(key)
                if self?.taking == false { self?.startingKeys = [] }
            }
        }
        for profile in profiles where !profile.strokes.isEmpty && !unavailable.contains(profile.id) {
            if !profile.kind.reading && taking { continue }
            list.append(Route(keys:profile.strokes,label:profile.title) { [weak self] in
                if !profile.kind.reading { self?.startingKeys = profile.strokes }
                self?.launch?(profile)
                if self?.taking == false { self?.startingKeys = [] }
            })
        }
        if listening, !startingKeys.isEmpty, startingKeys != trigger, !quick(startingKeys),
           !list.contains(where:{ $0.keys == startingKeys }) {
            list.append(Route(keys:startingKeys,label:"Finish") { [weak self] in self?.action?(.finish) })
        }
        let triggers = startingKeys == trigger ? [trigger] : [trigger,startingKeys]
        for trigger in triggers where quick(trigger) {
            list.append(Route(keys:[trigger[0]],label:"Finish") { [weak self] in self?.action?(.finish) })
            list.append(Route(keys:trigger,label:"Finish & insert") { [weak self] in self?.action?(.finishInsert) })
        }
        return list
    }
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
        defaultPreset = defaults.string(forKey:"shortcut.defaultPreset").flatMap(UUID.init(uuidString:))
        quickFinish = defaults.object(forKey:"shortcut.quickFinish") as? Bool ?? true
        if let data = defaults.data(forKey:"shortcut.profiles"),
           let saved = try? PropertyListDecoder().decode([ShortcutProfile].self,from:data) {
            profiles = saved
            for profile in saved {
                if let first = profile.strokes.first,
                   chords.keys.contains(where:{ sequence($0) == profile.strokes }) || !register(first) {
                    unavailable.insert(profile.id)
                }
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

    private func active(_ key: Binding) -> Bool {
        if key == .finish || key == .finishInsert { return listening }
        return (key != .keep && key != .pauseTake && key != .toggleTake) || taking
    }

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
        let needed = Set(chords.compactMap { active($0.key) ? $0.value : nil } + profiles.compactMap { $0.strokes.first })
        for (key, entry) in refs where !needed.contains(key) {
            UnregisterEventHotKey(entry.ref)
            pressed.remove(entry.id)
            refs[key] = nil
        }
    }

    private func triggersQuickFinish(_ stroke:Shortcut) -> Bool {
        guard listening, quickFinish, chords[.finish] == nil, chords[.finishInsert] == nil else { return false }
        return (sequence(.dictate) == [stroke,stroke] || startingKeys == [stroke,stroke])
            && !chords.keys.contains(where:{ sequence($0) == [stroke] })
            && !profiles.contains(where:{ $0.strokes == [stroke] })
    }

    func press(_ stroke: Shortcut) {
        if recording?(stroke) == true { reset(); return }
        if !pending.isEmpty && stroke == Binding.keep.standard { reset(); return }
        let prefix = pending + [stroke]
        let matches = routes().filter { $0.keys.starts(with:prefix) }
        let fallback = matches.first { $0.keys.count == prefix.count }
        let next = matches.filter { $0.keys.count > prefix.count }
        if next.isEmpty {
            let retry = !pending.isEmpty && fallback == nil
            reset()
            if let fallback { fallback.run() }
            else if retry { press(stroke) }
            return
        }
        // Only the next strokes are global while a prefix is pending.
        reset()
        var labels:[String] = []
        for key in next {
            let stroke = key.keys[prefix.count]
            guard register(stroke) else {
                reset()
                problem?("Next key unavailable")
                return
            }
            let label = stroke.label + "  " + (key.keys.count == prefix.count+1 ? key.label : "…")
            if !labels.contains(label) { labels.append(label) }
        }
        if let cancel = Binding.keep.standard { _ = register(cancel) }
        pending = prefix
        if let fallback { labels.append("Wait  " + fallback.label) }
        hint?(prefix.map(\.label).joined(separator:" › ") + "\n" + labels.prefix(8).joined(separator:"\n"))
        let delay = prefix.count == 1 && triggersQuickFinish(prefix[0]) ? 480 : 1400
        timeout = Task { [weak self] in
            do { try await Task.sleep(for:.milliseconds(delay)) } catch { return }
            guard let self, self.pending == prefix else { return }
            self.reset()
            fallback?.run()
        }
    }

    func bind(_ value: Shortcut?, to key: Binding, second: Shortcut? = nil, tail:[Shortcut] = [], save: Bool = true) -> Bool {
        guard handler != nil else { return false }
        reset()
        let rest = second.map { [$0] } ?? tail
        if let value {
            guard rest.count <= 3, !rest.contains(where:{ $0 == Binding.keep.standard }),
                  !profiles.contains(where:{ $0.strokes == [value] + rest }),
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
        if !active { startingKeys = [] }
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
