import AppKit
import Carbon
import OSLog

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

    private var single = false
    func present(single:Bool = false) {
        self.single = single
        settle?.cancel()
        strokes = []
        prompt.stringValue = single ? "Press one shortcut · Esc cancels" : "Press up to four keys · Esc cancels"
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
        if single || strokes.count == 4 { finishRecording(); return }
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
    // Append only. Raw values address saved shortcuts.
    case startOnly, pauseOnly, resumeOnly, insertOnly, cancelInsert, insertNow, disableEdits
    case plainDraft, cleanDraft, fieldAtStop, showTake, hideTake
    case startMic, stopMic, startMac, stopMac
    case playOnly, pauseReader, resumeReader, showReader, hideReader, showWorkspace, hideWorkspace

    case gesture

    static let starts: [Binding] = [.directField, .fieldAtStop, .plainDraft, .cleanDraft]
    var startProfile: ShortcutProfile? {
        guard Self.starts.contains(self) else { return nil }
        let field = self == .directField || self == .fieldAtStop
        let steps = self == .cleanDraft ? [PresetStep(key:TakeRule.clean.key,timing:.chunks,placement:.rewrite)] : []
        // Fixed identities allow built-in choices to share the preset picker.
        let id = UUID(uuid:(0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,UInt8(rawValue)))
        return ShortcutProfile(id:id,name:name,kind:field ? .field : .draft,steps:steps,streamField:self == .directField)
    }

    enum Context: String, CaseIterable {
        case idle = "Idle", connecting = "Connecting", speaking = "Recording"
        case pausing = "Pausing", paused = "Paused", finishing = "Finishing"
        case review = "Review", held = "Review paused", instruction = "Instruction"
        case mic = "Background mic", mac = "Mac playback"
    }

    // The same scopes drive conflict detection, registration and dispatch.
    var contexts: [Context] {
        switch self {
        case .gesture: [.idle,.speaking,.paused,.finishing,.review,.held]
        case .startOnly,.directField,.fieldAtStop,.plainDraft,.cleanDraft,.dictateRaw,.startMic,.startMac: [.idle]
        case .stopMic: [.mic]
        case .stopMac: [.mac]
        case .rolling: [.idle,.mic]
        case .macAudio: [.idle,.mac]
        case .finish: [.connecting,.speaking,.paused]
        case .finishInsert: [.speaking,.paused]
        case .pauseOnly: [.speaking,.finishing,.review]
        case .resumeOnly: [.paused,.held]
        case .pauseTake: [.speaking,.paused,.finishing,.review,.held]
        case .insertOnly,.cancelInsert: [.finishing,.review,.held]
        case .insertNow: [.review,.held]
        case .keep,.toggleTake,.showTake,.hideTake,.disableEdits:
            [.connecting,.speaking,.pausing,.paused,.finishing,.review,.held,.instruction]
        default: Context.allCases
        }
    }

    var group: String {
        switch self {
        case .playOnly,.pauseReader,.resumeReader,.showReader,.hideReader: "Reader"
        case .showWorkspace,.hideWorkspace: "Workspace"
        case .startMic,.stopMic,.startMac,.stopMac: "Capture"
        case .gesture,.startOnly,.pauseOnly,.resumeOnly,.insertOnly,.cancelInsert,.insertNow,.disableEdits,
             .plainDraft,.cleanDraft,.fieldAtStop,.showTake,.hideTake: "Dictation"
        case .dictate, .directField, .finish, .finishInsert, .dictateRaw, .pauseTake, .toggleTake, .keep, .drafts, .copyLast, .copyOriginal, .streaming, .rolling, .timeline, .macAudio: "Dictation"
        case .play, .stop, .back, .forward, .follow, .copyReader, .read, .reader, .pin, .readClipboard, .switchReading: "Reader"
        case .screenshot, .recording, .remember, .addSelection, .useClipboard, .lastDraft: "Capture"
        case .history, .workspace, .notes, .addNote: "Workspace"
        }
    }
    var name: String {
        switch self {
        case .gesture: "Start / Pause / Resume · double-tap to stop and insert"
        case .dictate: "Dictate / Finish / Insert"
        case .startOnly: "Start dictation"
        case .directField: "Stream to field · no AI"
        case .fieldAtStop: "Insert in field at stop · no AI"
        case .plainDraft: "Floating draft · no AI"
        case .cleanDraft: "Clean as I speak · floating draft"
        case .finish: "Stop dictation"
        case .finishInsert: "Stop and insert when ready"
        case .pauseOnly: "Pause dictation"
        case .resumeOnly: "Resume dictation"
        case .insertOnly: "Insert draft when ready"
        case .cancelInsert: "Cancel pending insertion"
        case .insertNow: "Stop edits and insert current draft"
        case .disableEdits: "Turn off AI edits for this take"
        case .showTake: "Show dictation"
        case .hideTake: "Hide dictation"
        case .startMic: "Start background microphone"
        case .stopMic: "Stop background microphone"
        case .startMac: "Start Mac playback transcription"
        case .stopMac: "Stop Mac playback transcription"
        case .playOnly: "Play reading"
        case .pauseReader: "Pause reading"
        case .resumeReader: "Resume reading"
        case .showReader: "Show Reader"
        case .hideReader: "Hide Reader"
        case .showWorkspace: "Show workspace"
        case .hideWorkspace: "Hide workspace"
        case .dictateRaw: "Start without cleanup or additions"
        case .toggleTake: "Show / Hide Dictation"
        case .pauseTake: "Pause / Resume · Dictation or Reader"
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
    // No key labels, preset names, selection, clipboard or transcript contents.
    private let log = Logger(subsystem:"au.ablative.kks.dictate",category:"Shortcuts")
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
    var dictationChoices:[ShortcutProfile] { Binding.starts.compactMap(\.startProfile) + profiles.filter { !$0.kind.reading } }
    var preferred:ShortcutProfile? { dictationChoices.first { $0.id == defaultPreset } }

    @Published private(set) var quickFinish = true
    var launch: ((ShortcutProfile) -> Void)?
    private(set) var context = Binding.Context.idle
    private var listening:Bool { context == .speaking }
    private var taking:Bool { context != .idle }
    private var startingKeys = [Shortcut]()

    func setQuickFinish(_ value:Bool) {
        quickFinish = value
        defaults.set(value,forKey:"shortcut.quickFinish")
        reset()
    }
    private var playing = false
    func playback(_ enabled:Bool) {
        guard enabled != playing else { return }
        playing = enabled
        guard !taking else { return }
        // Playback can start or finish between two strokes of an unrelated
        // shortcut. Only the shared Pause binding changes availability.
        if pending.isEmpty || pending.first == chords[.pauseTake] { reset() }
        else { prune() }
        if active(.pauseTake), let first = chords[.pauseTake], !register(first) {
            problem?("Reader pause shortcut unavailable")
        }
    }

    func enter(_ next:Binding.Context) {
        guard next != context else { return }
        context = next
        if !taking { startingKeys = [] }
        reset()
        registerActive()
    }

    private func registerActive() {
        if listening, chords[.finish] == nil, chords[.finishInsert] == nil, let first = startingKeys.first,
           !register(first) { problem?("Finish shortcut unavailable") }
        for key in chords.keys where active(key) {
            if let first = chords[key], !register(first) { problem?(key.name + " shortcut unavailable") }
        }
        for profile in profiles where profile.kind.reading || !taking {
            guard let first = profile.strokes.first else { continue }
            if !register(first) {
                problem?(profile.title + " shortcut unavailable")
            } else if unavailable.contains(profile.id),
                      conflicts(profile.strokes,for:.preset(profile.id)).isEmpty {
                unavailable.remove(profile.id)
            }
        }
    }

    @discardableResult
    func saveProfile(_ value:ShortcutProfile, remove:Bool = false) -> Bool {
        reset()
        let strokes = value.strokes
        let old = profiles.first(where:{ $0.id == value.id })
        let rebinding = old?.strokes != strokes || old?.kind.reading != value.kind.reading
        if !remove, rebinding, let first = strokes.first {
            guard strokes.count <= 4, !strokes.dropFirst().contains(where:{ $0 == Binding.keep.standard }),
                  conflicts(strokes,for:.preset(value.id),reading:value.kind.reading).isEmpty,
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
            return Route(keys:sequence(key),label:key.name) { [weak self] in
                if let self, !taking, [.directField,.dictateRaw,.dictate].contains(key) {
                    startingKeys = sequence(key)
                }
                self?.log.notice("Dispatch \(String(describing:key),privacy:.public)")
                self?.action?(key)
                if self?.taking == false { self?.startingKeys = [] }
            }
        }
        for profile in profiles where !profile.strokes.isEmpty && !unavailable.contains(profile.id) {
            if !profile.kind.reading && taking { continue }
            list.append(Route(keys:profile.strokes,label:profile.title) { [weak self] in
                if !profile.kind.reading { self?.startingKeys = profile.strokes }
                self?.log.notice("Dispatch preset, reading=\(profile.kind.reading,privacy:.public)")
                self?.launch?(profile)
                if self?.taking == false { self?.startingKeys = [] }
            })
        }
        if listening, chords[.finish] == nil, chords[.finishInsert] == nil, !startingKeys.isEmpty, startingKeys != trigger, !quick(startingKeys),
           !list.contains(where:{ $0.keys == startingKeys }) {
            list.append(Route(keys:startingKeys,label:"Finish") { [weak self] in self?.action?(.finish) })
        }
        if (listening || context == .paused), let key = chords[.gesture] {
            list.append(Route(keys:[key,key],label:"Stop and insert") { [weak self] in self?.action?(.finishInsert) })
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
    var recording: ((Shortcut) -> Bool)?
    var problem: ((String) -> Void)?
    @Published private var chords = [Binding: Shortcut]()
    private var pressed = [UInt32:Task<Void,Never>]()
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

    private func savedTail(_ key:Binding) -> [Shortcut] {
        let decoder = PropertyListDecoder()
        if let data = defaults.data(forKey:key.preference + ".tail"),
           let tail = try? decoder.decode([Shortcut].self,from:data) { return tail }
        if let data = defaults.data(forKey:key.preference + ".second"),
           let second = try? decoder.decode(Shortcut.self,from:data) { return [second] }
        return []
    }

    func configured(_ key:Binding) -> String? {
        if let label = display(key) { return label }
        guard let first = desired(key) else { return nil }
        return ([first] + savedTail(key)).map(\.label).joined(separator:"  ›  ")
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
                keys.receive(key.id,down:down)
            }
            return noErr
        }, events.count, &events, Unmanaged.passUnretained(self).toOpaque(), &handler)
        guard status == noErr else {
            log.error("Event handler failed status=\(status,privacy:.public)")
            return false
        }
        for key in Binding.allCases {
            if let value = desired(key) {
                let rest = savedTail(key)
                if !bind(value,to:key,tail:rest,save:false) {
                    log.error("Could not load \(String(describing:key),privacy:.public)")
                }
            }
        }
        defaultPreset = defaults.string(forKey:"shortcut.defaultPreset").flatMap(UUID.init(uuidString:))
        quickFinish = defaults.object(forKey:"shortcut.quickFinish") as? Bool ?? true
        if let data = defaults.data(forKey:"shortcut.profiles"),
           let saved = try? PropertyListDecoder().decode([ShortcutProfile].self,from:data) {
            profiles = saved
            for profile in saved {
                if let first = profile.strokes.first,
                   !conflicts(profile.strokes,for:.preset(profile.id)).isEmpty || !register(first) {
                    unavailable.insert(profile.id)
                }
            }
        }
        return assigned(.dictate)
    }

    private func register(_ stroke: Shortcut) -> Bool {
        if refs[stroke] != nil { return true }
        guard CGKeyCode(exactly:stroke.code) != nil else { return false }
        var ref: EventHotKeyRef?
        nextID &+= 1
        let status = RegisterEventHotKey(stroke.code, stroke.modifiers,
              EventHotKeyID(signature: 0x4B4B5344, id: nextID),
              GetEventDispatcherTarget(), 0, &ref)
        guard status == noErr, let ref else {
            log.error("Registration failed id=\(self.nextID,privacy:.public) status=\(status,privacy:.public)")
            return false
        }
        refs[stroke] = (nextID, ref)
        return true
    }

    private func active(_ key: Binding) -> Bool {
        if key == .pauseTake, playing, !taking, let first = chords[key] {
            // A saved idle shortcut still owns its prefix while the Reader plays.
            return !chords.contains { $0.key != key && $0.value == first && $0.key.contexts.contains(.idle) }
                && !profiles.contains { $0.strokes.first == first }
        }
        return key.contexts.contains(context)
    }

    private func receive(_ id:UInt32, down:Bool) {
        guard down else { pressed.removeValue(forKey:id)?.cancel(); return }
        guard let stroke = refs.first(where:{ $0.value.id == id })?.key else { return }
        guard pressed[id] == nil else {
            log.debug("Suppressed held shortcut id=\(id,privacy:.public)")
            return
        }
        log.notice("Press id=\(id,privacy:.public) context=\(self.context.rawValue,privacy:.public) depth=\(self.pending.count,privacy:.public)")
        // Carbon can miss the release. Only check this registered key while
        // it is latched. An elapsed timeout alone cannot prove a release.
        pressed[id] = Task { [weak self] in
            repeat {
                do { try await Task.sleep(for:.milliseconds(200)) } catch { return }
                guard !Task.isCancelled, self != nil else { return }
            } while CGEventSource.keyState(.combinedSessionState,key:CGKeyCode(stroke.code))
            self?.pressed[id] = nil
            self?.log.notice("Recovered missing release id=\(id,privacy:.public)")
        }
        press(stroke)
    }

    func releasePressed() {
        pressed.values.forEach { $0.cancel() }
        pressed.removeAll()
        reset()
    }

    func reactivate() {
        releasePressed()
        registerActive()
    }

    func reset() {
        timeout?.cancel()
        timeout = nil
        if !pending.isEmpty { hint?(nil) }
        pending = []
        prune()
    }

    // Only the prefixes and single shortcuts stay registered. A plain
    // follow-up letter is captured just during the chord's short lifetime.
    private func prune() {
        var retained = Set(chords.compactMap { active($0.key) ? $0.value : nil } + profiles.compactMap {
            ($0.kind.reading || !taking) ? $0.strokes.first : nil
        })
        if !pending.isEmpty {
            for route in routes() where route.keys.count > pending.count && route.keys.starts(with:pending) {
                retained.insert(route.keys[pending.count])
            }
            if let cancel = Binding.keep.standard { retained.insert(cancel) }
        }
        if listening, chords[.finish] == nil, chords[.finishInsert] == nil, let first = startingKeys.first {
            retained.insert(first)
        }
        for (key, entry) in refs where !retained.contains(key) {
            UnregisterEventHotKey(entry.ref)
            pressed.removeValue(forKey:entry.id)?.cancel()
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
            else { log.notice("No action in \(self.context.rawValue,privacy:.public)") }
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
        let tapping = prefix.count == 1 && prefix[0] == chords[.gesture] && (listening || context == .paused)
        if !tapping { hint?(prefix.map(\.label).joined(separator:" › ") + "\n" + labels.prefix(8).joined(separator:"\n")) }
        let delay = tapping ? 340 : (prefix.count == 1 && triggersQuickFinish(prefix[0]) ? 480 : 1400)
        timeout = Task { [weak self] in
            do { try await Task.sleep(for:.milliseconds(delay)) } catch { return }
            guard let self, self.pending == prefix else { return }
            self.log.notice("Chord timeout depth=\(prefix.count,privacy:.public) fallback=\(fallback != nil,privacy:.public)")
            self.reset()
            fallback?.run()
        }
    }

    enum Slot: Equatable {
        case action(Binding)
        case preset(UUID)
    }

    func conflicts(_ strokes:[Shortcut], for target:Slot, reading:Bool? = nil) -> [Slot] {
        guard !strokes.isEmpty else { return [] }
        let scope: [Binding.Context]
        switch target {
        case .action(let key): scope = key.contexts
        case .preset(let id):
            let reads = reading ?? profiles.first { $0.id == id }?.kind.reading ?? true
            scope = reads ? Binding.Context.allCases : [.idle]
        }
        func overlaps(_ other:[Shortcut], _ slot:Slot) -> Bool {
            // The one-button gesture needs its first stroke immediately when idle
            // and owns its double tap while recording and paused.
            if target == .action(.gesture) || slot == .action(.gesture) { return other.first == strokes.first }
            return other == strokes
        }
        var owners = [Slot]()
        for key in Binding.allCases where .action(key) != target && overlaps(sequence(key),.action(key)) {
            if scope.contains(where:key.contexts.contains) { owners.append(.action(key)) }
        }
        for p in profiles where .preset(p.id) != target && overlaps(p.strokes,.preset(p.id)) {
            if p.kind.reading || scope.contains(.idle) { owners.append(.preset(p.id)) }
        }
        return owners
    }

    func title(_ slot:Slot) -> String? {
        switch slot {
        case .action(let key): key.name
        case .preset(let id): profiles.first { $0.id == id }?.title
        }
    }

    // Recheck ownership after confirmation. Register before releasing anything,
    // and keep the existing prefix registered until both rows have changed.
    func assign(_ strokes:[Shortcut], to target:Slot, moving sources:[Slot] = []) -> Bool {
        guard handler != nil, let first = strokes.first, strokes.count <= 4,
              target != .action(.gesture) || strokes.count == 1,
              !strokes.dropFirst().contains(where:{ $0 == Binding.keep.standard }),
              title(target) != nil, conflicts(strokes,for:target) == sources else { return false }
        reset()
        guard register(first) else { return false }
        func put(_ values:[Shortcut], in slot:Slot) {
            switch slot {
            case .action(let key):
                storeBinding(values.first,Array(values.dropFirst()),for:key,save:true)
            case .preset(let id):
                guard let i = profiles.firstIndex(where:{ $0.id == id }) else { return }
                profiles[i].strokes = values
                unavailable.remove(id)
                defaults.set(try? PropertyListEncoder().encode(profiles),forKey:"shortcut.profiles")
            }
        }
        for source in sources { put([],in:source) }
        put(strokes,in:target)
        reset()
        return true
    }

    func bind(_ value: Shortcut?, to key: Binding, second: Shortcut? = nil, tail:[Shortcut] = [], save: Bool = true) -> Bool {
        guard handler != nil else { return false }
        reset()
        let rest = second.map { [$0] } ?? tail
        if let value {
            guard key != .gesture || rest.isEmpty, rest.count <= 3, !rest.contains(where:{ $0 == Binding.keep.standard }),
                  conflicts([value] + rest,for:.action(key)).isEmpty, register(value) else { return false }
        }
        storeBinding(value,rest,for:key,save:save)
        reset()
        return true
    }

    private func storeBinding(_ value:Shortcut?, _ rest:[Shortcut], for key:Binding, save:Bool) {
        tails[key] = value == nil ? nil : rest
        chords[key] = value
        if save {
            let encoder = PropertyListEncoder()
            defaults.set(value.flatMap { try? encoder.encode($0) },forKey:key.preference)
            defaults.set(tails[key].flatMap { try? encoder.encode($0) },forKey:key.preference + ".tail")
            defaults.removeObject(forKey:key.preference + ".second")
            defaults.set(value == nil,forKey:key.preference + ".off")
        }
    }

    func close() {
        releasePressed()
        refs.values.forEach { UnregisterEventHotKey($0.ref) }
        refs.removeAll()
        if let handler { RemoveEventHandler(handler) }
        handler = nil
    }
}
