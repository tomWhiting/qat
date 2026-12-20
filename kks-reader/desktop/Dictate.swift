import AppKit
import AVFoundation

@main
@MainActor
final class Dictate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private enum Phase { case idle, authorizing, connecting, listening, finishing }
    private let status = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let chip = Chip()
    private var output: MacAudio?
    private var rolling = false
    private var muted = false
    private var microphone = ""
    private var chipVisibleForRetry = false
    private var capture: VoiceHistory?
    private var generation = UUID()
    private lazy var timeline: VoicePanel = {
        let view = VoicePanel()
        view.send = { [weak self] clip, read in self?.workspace.openVoice(clip, read: read) }
        view.copyText = { [weak self] words in _ = self?.copy(words) }
        return view
    }()

    @objc private func showTimeline() { timeline.show() }

    @objc private func macOutput() {
        if phase == .idle { begin(background: true, system: true) }
        else if output != nil { toggle() }
    }

    @objc private func background() {
        if phase == .idle { begin(background: true) }
        else if rolling && output == nil { toggle() }
    }
    private let keys = HotKeys()
    private lazy var preferences = Preferences(keys)
    private lazy var settingsWindow = SettingsWindow(preferences)
    private var activeWorkspace: Workspace?
    private var workspace: Workspace {
        if let activeWorkspace { return activeWorkspace }
        let value = Workspace()
        if let panel = editor?.panel { value.pairWithDraft(panel.window) }
        value.reader.playbackChanged = { [weak self] playing in self?.keys.playback(playing) }
        value.inspectClip = { [weak self] clip in
            if let copy = VoiceHistory(restoring: clip) {
                self?.timeline.add(copy)
                self?.timeline.show()
            }
        }
        value.editPrompts = { [weak self] in self?.settingsWindow.showPrompts() }
        value.act = { [weak self] reference,task in
            guard let self else { return }
            guard self.phase == .idle, self.editor == nil else {
                self.notice("Reader","Finish the open dictation first.")
                return
            }
            var draft = Take(source:"Reader action")
            draft.attach([reference])
            draft.passes = []
            self.openEditor(draft,floating:true)
            self.holdClock()
            self.editor?.panel?.beginAction(task)
        }
        value.respond = { [weak self] in self?.respond($0) }
        value.report = { [weak self] text in self?.notice("Workspace", text, alert: true) }
        value.draft = { [weak self] in self?.latestTake?.combined }
        value.trackingChanged = { [weak self] in self?.preferences.tracking = $0 }
        activeWorkspace = value
        return value
    }
    private lazy var recorder = ShortcutPanel()
    private lazy var shortcutHint = Chip()
    private var mouse: Bool { preferences.mouse }
    private var small: Bool { preferences.small }
    private var changes: FieldChanges?
    private var lastAudio = ContinuousClock.now
    private var phase = Phase.idle
    private var startLabel: String? { keys.display(.startOnly) ?? keys.display(.dictate) }
    private var remote: Bool { preferences.remote }
    private var copyUnsupported: Bool { preferences.copyFallback }
    private var copyOnFinish = false
    private var worker: Worker?
    private var field: Target?
    private var stream: FieldStream?
    private var cursor: CursorInput?
    private var directField = false
    private var skipRewrite = false
    private var fieldStreaming = true
    private var liveText: Bool { directField ? fieldStreaming : preferences.stream }
    private var cursorStreaming: Bool { directField ? fieldStreaming : (liveText && !UserDefaults.standard.bool(forKey: "terminalAtStop")) }
    private var floatingTake = false
    private var insertOnFinish = false
    private var text = ""
    private var takeDraft = TakeDraft()
    private var latestTake: Take? { store.takes.first { !$0.text.isEmpty || !$0.original.isEmpty } }
    private let store = TakeStore()
    private var editor: TakeEditor?
    private var insertionIssue: String?
    private lazy var insertionDestination: () -> (@MainActor (String) -> Bool)? = { [weak self] in
        CursorInput.destination { [weak self] reason in self?.insertionIssue = reason }
    }
    private var pendingInsert: (@MainActor (String) -> Bool)?
    private var recoveringAudio = false
    private var audio: TakeAudio?
    private var paused = false { didSet { syncShortcuts() } }
    private var pausing = false
    private var saveOnly = false
    private var asking = false
    private var askWhenPaused = false
    private var countdown: Task<Void, Never>?
    private var held = false { didSet { syncShortcuts() } }
    private var secondsLeft: TimeInterval = 0
    private var countdownLength: TimeInterval = 5
    private var countdownEnd: ContinuousClock.Instant?
    private var history: TakeHistory?
    private var retrying = Set<UUID>()
    private var audioMinutes: Int { UserDefaults.standard.object(forKey: "takeAudioMinutes") as? Int ?? 15 }
    private var rewrite: RewritePreview?
    private var hide: Task<Void, Never>?
    private var watch: Task<Void, Never>?
    private var deadline: Task<Void, Never>?
    private var meterDeadline: Task<Void, Never>?

    static func main() {
        let app = NSApplication.shared
        let delegate = Dictate()
        app.delegate = delegate
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        startStore()
        let menu = NSMenu()
        menu.delegate = self
        status.menu = menu
        chip.resize(small: small)
        preferences.remember = { [weak self] enabled in
            self?.workspace.contexts.setTracking(enabled)
            self?.preferences.tracking = enabled
        }
        preferences.subscribe = { [weak self] names in
            guard let self, self.phase == .listening, let worker = self.worker else {
                throw WorkspaceError("Saved for the next take.")
            }
            if let output = self.output { try output.subscribe(names) }
            else { try worker.subscribe(names) }
        }
        preferences.run = { [weak self] command in self?.configure(command) }
        keys.recording = { [weak self] stroke in
            guard let self, recorder.isVisible else { return false }
            recorder.accept(stroke)
            return true
        }
        keys.hint = { [weak self] value in
            guard let self else { return }
            guard let value else { shortcutHint.hide(); return }
            shortcutHint.notice("Shortcuts",value)
            shortcutHint.track(nil)
        }
        keys.problem = { [weak self] in self?.notice("Shortcut", $0, alert: true) }
        keys.launch = { [weak self] profile in self?.useProfile(profile) }
        keys.action = { [weak self] in self?.performShortcut($0) }
        _ = keys.install()
        let center = NSWorkspace.shared.notificationCenter
        center.addObserver(self, selector: #selector(switched), name: NSWorkspace.didActivateApplicationNotification, object: nil)
        center.addObserver(self, selector: #selector(sleeping), name: NSWorkspace.willSleepNotification, object: nil)
        center.addObserver(self, selector: #selector(sleeping), name: NSWorkspace.sessionDidResignActiveNotification, object: nil)
        center.addObserver(self, selector: #selector(waking), name: NSWorkspace.didWakeNotification, object: nil)
        center.addObserver(self, selector: #selector(waking), name: NSWorkspace.sessionDidBecomeActiveNotification, object: nil)
        refreshIcon()
        if startLabel == nil && (keys.desired(.dictate) != nil || keys.desired(.startOnly) != nil) {
            notice("Shortcut in use", "Start from the mic menu", alert: true)
        } else if let startLabel {
            notice("\(startLabel)   ·   KKS Dictate", "Ready to dictate")
        }
    }

    private func performShortcut(_ key: Binding) {
        switch key {
        case .gesture:
            if phase == .listening || paused { togglePause() }
            else if editor == nil { toggle() }
            else { performShortcut(.insertOnly) }
        case .dictate: toggle()
        case .startOnly:
            if phase == .idle && editor == nil { toggle() }
        case .directField, .fieldAtStop, .cleanDraft, .plainDraft:
            if let profile = key.startProfile { useProfile(profile) }
        case .pauseOnly:
            if phase == .listening || ((phase == .idle || phase == .finishing) && !pausing && !paused && !held) { togglePause() }
        case .resumeOnly:
            if phase == .idle && (paused || held) { togglePause() }
        case .insertOnly:
            if let editor, floatingTake, !paused, !pausing, !asking, !saveOnly,
               phase == .idle || phase == .finishing { requestInsertion(editor) }
        case .insertNow: insertDraftNow()
        case .cancelInsert:
            if pendingInsert != nil { holdClock() }
        case .disableEdits:
            guard let editor, !asking else { return }
            rewrite?.dismiss()
            rewrite = nil
            skipRewrite = true
            editor.disableTransformations()
        case .showTake, .hideTake:
            if let panel = editor?.panel, panel.visible != (key == .showTake) { toggleTakePanel() }
        case .startMic, .startMac: begin(background:true, system:key == .startMac)
        case .stopMic, .stopMac:
            if rolling && (output != nil) == (key == .stopMac) && phase == .listening { stop() }
        case .finish, .finishInsert:
            finishShortcut(insert:key == .finishInsert)
        case .dictateRaw: if self.phase == .idle && self.editor == nil { self.begin(plain:true) }
        case .rolling: background()
        case .macAudio: macOutput()
        case .timeline: showTimeline()
        case .keep: pause()
        case .toggleTake: toggleTakePanel()
        case .pauseTake:
            if editor != nil { togglePause() }
            else if let reader = activeWorkspace?.reader, reader.reading != nil { reader.control("pause") }
        case .drafts: showDrafts()
        case .copyLast: copyDraft()
        case .copyOriginal: copyOriginal()
        case .streaming:
            if phase == .idle { toggleLive(); notice("Stream into field", liveText ? "On" : "Off") }
        default: workspace.perform(key)
        }
    }

    private func syncShortcuts() {
        if rolling { keys.enter(output == nil ? .mic : .mac); return }
        if asking { keys.enter(.instruction); return }
        switch phase {
        case .idle:
            if editor == nil { keys.enter(.idle) }
            else if paused { keys.enter(.paused) }
            else { keys.enter(held ? .held : .review) }
        case .authorizing,.connecting: keys.enter(.connecting)
        case .listening: keys.enter(.speaking)
        case .finishing: keys.enter(pausing ? .pausing : .finishing)
        }
    }

    private func refreshIcon() {
        if preferences.active && phase == .idle {
            preferences.gate.stop()
            preferences.delivery = nil
            preferences.updatingChannels = false
            preferences.channelsMessage = ""
        }
        syncShortcuts()
        preferences.active = phase != .idle
        let icon = switch phase {
        case .idle: "mic"
        case .listening: "waveform"
        default: "ellipsis"
        }
        status.button?.image = NSImage(systemSymbolName: icon, accessibilityDescription: "KKS Dictate")
        status.button?.contentTintColor = phase == .listening ? .systemRed : nil
        status.button?.toolTip = "KKS Dictate" + (startLabel.map { "  " + $0 } ?? "")
    }

    private var lastAlert: String?

    private func notice(_ heading: String, _ detail: String, alert: Bool = false) {
        guard phase == .idle else { return }
        hide?.cancel()
        if field == nil { chip.follow(nil) }
        if alert { lastAlert = heading + " — " + detail }
        chip.resize(small: small)
        chip.notice(heading, detail, alert: alert)
        hide = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(alert ? 5 : 2)) } catch { return }
            self?.chip.hide()
        }
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        func add(_ title: String, _ action: Selector?, tag: Int = 0) {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            item.tag = tag
            menu.addItem(item)
        }
        let canQueue = floatingTake && editor != nil && !pausing && !asking && !saveOnly
        let command = switch phase {
        case .idle where paused: "Finish dictation"
        case .idle where editor == nil: keys.preferred.map { "Dictate · " + $0.title } ?? "Dictate"
        case .idle: editor?.isBusy == true ? "Insert when ready" : "Insert at cursor"
        case .authorizing, .connecting: "Cancel"
        case .listening: rolling ? (output == nil ? "Stop microphone transcription" : "Stop Mac playback transcription") : "Finish dictation"
        case .finishing: canQueue ? "Insert when ready" : "Finishing…"
        }
        let primary: Binding = if rolling { output == nil ? .stopMic : .stopMac }
            else if paused || phase == .listening || phase == .connecting || phase == .authorizing { .finish }
            else if editor == nil { .startOnly }
            else { .insertOnly }
        let binding: Binding = keys.assigned(primary) ? primary : (rolling ? (output == nil ? .rolling : .macAudio) : .dictate)
        add(command + keys.label(binding), phase == .finishing && !canQueue ? nil : #selector(toggle))
        if phase == .idle, canQueue, !paused, editor?.isBusy == true {
            add("Stop processing and insert current draft" + keys.label(.insertNow), #selector(insertDraftNow))
        }
        func shortcutItem(_ key: Binding, in list: NSMenu, label:String? = nil) {
            list.addItem(MenuAction((label ?? key.name) + keys.label(key)) { [weak self] in self?.performShortcut(key) })
        }
        if canQueue && (phase == .listening || paused) { shortcutItem(.finishInsert,in:menu) }
        if !asking, let editor, editor.isBusy || editor.passes.contains(where:{ $0.rule.when != .off }) || rewrite != nil {
            shortcutItem(.disableEdits,in:menu)
        }
        if phase == .listening {
            add((muted ? "Silent · " : "Listening · ") + microphone, nil)
            if cursor?.waiting == true { add("Waiting for a clear place to resume typing", nil) }
        }
        if phase == .idle && editor == nil {
            for key in [Binding.directField,.cleanDraft,.plainDraft] { shortcutItem(key,in:menu) }
            let presets = NSMenu()
            shortcutItem(.fieldAtStop,in:presets)
            for profile in keys.profiles {
                let suffix = profile.strokes.isEmpty ? "" : "     " + profile.strokes.map(\.label).joined(separator:" › ")
                presets.addItem(MenuAction(profile.title + suffix) { [weak self] in self?.useProfile(profile) })
            }
            presets.addItem(.separator())
            let defaults = NSMenu()
            func option(_ title:String, _ id:UUID?) {
                let item = MenuAction(title) { [weak self] in self?.keys.setDefault(id) }
                item.state = keys.preferred?.id == id ? .on : .off
                defaults.addItem(item)
            }
            option("Use Dictation settings",nil)
            for profile in keys.dictationChoices { option(profile.title,profile.id) }
            presets.addItem(withTitle:"Default for Start and Dictate",action:nil,keyEquivalent:"").submenu = defaults
            presets.addItem(MenuAction("Manage presets…") { [weak self] in self?.settingsWindow.showBindings(presets:true) })
            menu.addItem(withTitle:"Presets",action:nil,keyEquivalent:"").submenu = presets
            add("Transcribe microphone in background" + keys.label(.rolling), #selector(background))
            add("Transcribe Mac playback" + keys.label(.macAudio), #selector(macOutput))
        }
        if phase == .idle {
            menu.addItem(MenuAction("Keyboard shortcuts…") { [weak self] in self?.holdClock(); self?.settingsWindow.showBindings(presets:false) })
        }
        add("Voice timeline" + keys.label(.timeline), #selector(showTimeline))
        if let panel = editor?.panel {
            let action: Binding = panel.visible ? .hideTake : .showTake
            add(action.name + keys.label(keys.assigned(action) ? action : .toggleTake), #selector(toggleTakePanel))
        }
        if pendingInsert != nil {
            add("Cancel pending insertion" + keys.label(keys.assigned(.cancelInsert) ? .cancelInsert : .pauseTake), #selector(togglePause))
        } else if editor != nil && !asking && phase != .finishing {
            let action:Binding = paused || held ? .resumeOnly : .pauseOnly
            add((paused || held ? "Resume" : "Pause") + keys.label(keys.assigned(action) ? action : .pauseTake), #selector(togglePause))
        }
        if !rolling && !asking && (phase == .listening || phase == .finishing || editor != nil) {
            add("Keep as draft" + keys.label(.keep), #selector(pause))
        }
        addFieldStatus(to: menu)
        add("Floating draft", phase == .idle && keys.preferred == nil ? #selector(toggleFloating) : nil)
        menu.items.last?.state = preferences.floating ? .on : .off
        if !preferences.floating && keys.preferred == nil {
            add("Stream into field", phase == .idle ? #selector(toggleLive) : nil)
            menu.items.last?.state = liveText ? .on : .off
            add("Copy when insertion unavailable", phase == .idle ? #selector(toggleCopy) : nil)
            menu.items.last?.state = copyUnsupported ? .on : .off
        }
        menu.addItem(.separator())
        func readLabel(_ key: Binding) -> String {
            if !keys.assigned(key), keys.desired(key) != nil { return "  ·  Shortcut unavailable" }
            return keys.label(key)
        }
        workspace.menu(menu, workspaceKey: keys.label(.workspace), readKey: readLabel(.read),
                       clipboardKey: readLabel(.readClipboard), readerKey: readLabel(.reader))
        menu.addItem(.separator())
        add("Recent dictations" + keys.label(.drafts), #selector(showDrafts))
        add("Copy last dictation" + keys.label(.copyLast), latestTake == nil ? nil : #selector(copyDraft))
        if let last = latestTake, last.combined != last.original {
            add("Copy original words" + keys.label(.copyOriginal), #selector(copyOriginal))
        }
        if phase == .idle && editor == nil { add("Clear voice timeline", #selector(forget)) }
        menu.addItem(.separator())
        menu.addItem(.sectionHeader(title: "Transcription service"))
        add("This Mac", phase == .idle ? #selector(service(_:)) : nil)
        menu.items.last?.state = remote ? .off : .on
        add("Rocket Fish", phase == .idle ? #selector(service(_:)) : nil, tag: 1)
        menu.items.last?.state = remote ? .on : .off
        menu.addItem(.separator())
        if let lastAlert {
            let note = NSTextField(wrappingLabelWithString: lastAlert)
            note.font = .systemFont(ofSize: 12)
            note.textColor = .secondaryLabelColor
            note.preferredMaxLayoutWidth = 286
            note.frame = NSRect(x: 14, y: 5, width: 286, height: min(300, note.intrinsicContentSize.height + 5))
            let container = NSView(frame: NSRect(x: 0, y: 0, width: 314, height: note.frame.height + 10))
            container.addSubview(note)
            let recent = NSMenuItem()
            recent.view = container
            menu.addItem(recent)
        }
        add("Settings…", (phase == .idle || floatingTake || rolling) ? #selector(openSettings) : nil)
        add("Edit replacements…", #selector(vocabulary))
        menu.addItem(.separator())
        add("Quit KKS Dictate", #selector(quit))
    }


    @objc private func toggleCopy() { preferences.copyFallback.toggle() }
    @objc private func toggleFloating() { preferences.floating.toggle() }
    @objc private func toggleLive() { preferences.stream.toggle() }
    @objc private func service(_ sender: NSMenuItem) { preferences.remote = sender.tag == 1 }
    @objc private func openSettings() { holdClock(); settingsWindow.show() }

    private func configure(_ command: Preferences.Command) {
        guard phase == .idle else { return }
        switch command {
        case .recordProfile(let id): recordShortcut(.preset(id))
        case .record(let key): recordShortcut(.action(key))
        case .reset(let key): _ = set(key.standard, [], for: key)
        case .clear(let key): _ = set(nil, [], for: key)
        case .access: accessibility()
        case .reveal: reveal()
        case .vocabulary: vocabulary()
        case .widgets: workspace.editWidgets()
        case .reload: workspace.reloadWidgets()
        }
    }

    private func recordShortcut(_ target: HotKeys.Slot) {
        guard let title = keys.title(target) else { return }
        recorder.title = title
        recorder.save = { [weak self] strokes in
            guard let self, phase == .idle else { return false }
            let label = strokes.map(\.label).joined(separator:"  ›  ")
            let sources = keys.conflicts(strokes,for:target)
            if !sources.isEmpty {
                let owner = sources.compactMap { keys.title($0) }.joined(separator:", ")
                let alert = NSAlert()
                alert.messageText = "Move \(label) to \(title)?"
                alert.informativeText = "This will clear the overlapping shortcuts for \(owner) and replace any shortcut on \(title)."
                alert.addButton(withTitle:"Move shortcut")
                alert.addButton(withTitle:"Cancel").keyEquivalent = "\u{1b}"
                recorder.orderOut(nil)
                guard alert.runModal() == .alertFirstButtonReturn else { return true }
            }
            guard phase == .idle, keys.assign(strokes,to:target,moving:sources) else {
                preferences.message = "Couldn’t register \(label). Existing shortcuts kept."
                return false
            }
            refreshIcon()
            preferences.message = title + "\n" + label
            return true
        }
        recorder.present(single:target == .action(.gesture))
    }

    private func set(_ first: Shortcut?, _ tail: [Shortcut], for key: Binding) -> Bool {
        guard phase == .idle, keys.bind(first, to:key, tail:tail) else {
            preferences.message = "Shortcut in use"
            return false
        }
        refreshIcon()
        preferences.message = key.name + "\n" + (keys.display(key) ?? "Cleared")
        return true
    }

    private func addFieldStatus(to menu: NSMenu) {
        let trusted = AXIsProcessTrusted()
        let fieldMenu = NSMenu()
        let item = menu.addItem(withTitle: trusted ? "Field access granted" : "Field access needed",
                                action: nil, keyEquivalent: "")
        item.submenu = fieldMenu
        let check = fieldMenu.addItem(withTitle: "Check current field", action: #selector(checkField), keyEquivalent: "")
        check.target = self
        if !trusted {
            fieldMenu.addItem(withTitle: "Request access for this copy…", action: #selector(requestFieldAccess), keyEquivalent: "").target = self
            fieldMenu.addItem(withTitle: "Remove the old entry, then add this app", action: nil, keyEquivalent: "")
            fieldMenu.addItem(withTitle: "Show this build in Finder", action: #selector(reveal), keyEquivalent: "").target = self
            fieldMenu.addItem(withTitle: "Open Accessibility Settings…", action: #selector(accessibility), keyEquivalent: "").target = self
        }
    }

    @objc private func requestFieldAccess() {
        guard !AXIsProcessTrusted() else { checkField(); return }
        _ = AXIsProcessTrustedWithOptions(["AXTrustedCheckOptionPrompt": true] as CFDictionary)
    }

    @objc private func reveal() {
        NSWorkspace.shared.activateFileViewerSelecting([Bundle.main.bundleURL])
    }

    @objc private func checkField() {
        guard AXIsProcessTrusted() else {
            notice("Access missing", "Re-add this build in Settings", alert: true)
            return
        }
        guard let target = Target.capture(), target.writable else {
            if let input = CursorInput() {
                notice(input.name, cursorStreaming ? "Paste settled words" : "Paste at stop")
            } else { notice("Access granted", "No text cursor detected") }
            return
        }
        notice(target.name, liveText && target.stream() != nil ? "Live insertion" : "Insert at stop")
    }

    @objc private func accessibility() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
            NSWorkspace.shared.open(url)
        }
    }

    @objc private func vocabulary() {
        let env = ProcessInfo.processInfo.environment
        let home = FileManager.default.homeDirectoryForCurrentUser
        let base = env["XDG_CONFIG_HOME"].map { URL(fileURLWithPath: $0) } ?? home.appendingPathComponent(".config")
        let file = env["KKS_REPLACEMENTS"].map { URL(fileURLWithPath: $0) }
            ?? base.appendingPathComponent("kks-reader/replacements")
        do {
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            if !FileManager.default.fileExists(atPath: file.path) {
                try Data("# One correction per line. Changes apply next take.\n# voice core => Voicecore\n".utf8)
                    .write(to: file, options: .withoutOverwriting)
            }
            if let editor = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.TextEdit") {
                NSWorkspace.shared.open([file], withApplicationAt: editor,
                                        configuration: NSWorkspace.OpenConfiguration())
            } else { NSWorkspace.shared.open(file) }
        } catch { notice("Couldn’t open replacements", error.localizedDescription, alert: true) }
    }

    @objc private func copyDraft() { if let take = latestTake { copy(take.combined) } }
    @objc private func copyOriginal() { if let take = latestTake { copy(take.original) } }
    @objc private func forget() { rewrite?.dismiss(); timeline.forgetAll() }

    @discardableResult private func copy(_ words: String) -> Bool {
        guard !words.isEmpty else { return false }
        NSPasteboard.general.clearContents()
        let copied = NSPasteboard.general.setString(words, forType: .string)
        if phase == .idle {
            notice("KKS Dictate", copied ? "Copied" : "Couldn’t copy", alert: !copied)
        }
        return copied
    }

    @objc private func switched() {
        keys.reset()
        guard phase != .idle, !rolling else { return }
        loseField()
    }

    @objc private func waking() { keys.reactivate() }

    @objc private func sleeping() {
        keys.releasePressed()
        if phase != .idle { finish("Recording interrupted", insert: false) }
        if editor != nil { closeEditor() }
        history?.dismiss()
        chip.hide()
    }

    private func loseField() {
        cursor?.cancel()
        changes?.stop()
        changes = nil
        watch?.cancel()
        field = nil
        cursor = nil
        stream = nil
        insertOnFinish = false
        copyOnFinish = false
        chip.track(nil)
        updateChip()
    }

    private func trackField() {
        if let cursor {
            if !cursor.stillHere() { loseField() }
            return
        }
        guard let field, stream?.editing != true else { return }
        guard let current = field.tracking(geometry: !mouse, expected: stream?.caret) else {
            loseField()
            return
        }
        if !current.unchanged && (insertOnFinish || copyOnFinish) {
            insertOnFinish = false
            copyOnFinish = false
            stream = nil
            updateChip()
        }
        if !mouse { chip.track(current.bounds) }
    }

    private func updateChip() {
        if rolling && phase == .listening && !muted {
            chip.hide()
            return
        }
        let heading: String
        if cursor?.waiting == true { heading = "Typing paused" }
        else if !insertOnFinish { heading = copyOnFinish ? "Clipboard" : "Draft only" }
        else if stream == nil && (cursor == nil || !cursorStreaming) { heading = "Insert at stop" }
        else { heading = "" }
        switch phase {
        case .idle: return
        case .authorizing: chip.notice(output == nil ? "Microphone access" : "Mac audio access", "Waiting for permission…")
        case .connecting: chip.show("", "Connecting…")
        case .listening:
            if muted { chip.notice("Silent input", "Check mute or input device", alert: true); return }
            if floatingTake && (editor?.panel != nil || rewrite?.visible == true) {
                chip.show("", "")
                return
            }
            let meter = UserDefaults.standard.bool(forKey: "meterOnly") && heading.isEmpty
            chip.show(heading, meter ? "" : (text.isEmpty ? "Listening…" : text))
        case .finishing: chip.show("", pendingInsert == nil ? "Finalising speech…" : "Speech → insert")
        }
    }

    @objc private func toggle() {
        switch phase {
        case .idle:
            if let editor {
                if paused {
                    paused = false
                    held = false
                    if floatingTake { editor.finish() } else { closeEditor() }
                }
                else { requestInsertion(editor) }
            } else if let preset = keys.preferred { useProfile(preset) }
            else { begin() }
        case .authorizing, .connecting: finish(nil, insert: false)
        case .listening: stop()
        case .finishing:
            if let editor, floatingTake, !pausing, !asking, !saveOnly { requestInsertion(editor) }
        }
    }

    private func useProfile(_ profile:ShortcutProfile) {
        if profile.kind.reading {
            guard let mode = ReadingMode.allCases.first(where:{ $0.rawValue == profile.mode }) else {
                notice(profile.title,"Reading prompt unavailable. Update this shortcut.",alert:true)
                return
            }
            if profile.kind == .selection { workspace.selection(read:true,mode:mode) }
            else { workspace.readClipboard(mode:mode) }
            return
        }
        guard phase == .idle, editor == nil else { return }
        if profile.kind == .field { begin(plain:true,direct:true,profile:profile); return }
        guard let steps = profile.resolvedSteps() else {
            notice(profile.title,"Check the missing or empty transformation in Dictation settings.",alert:true)
            return
        }
        begin(profile:profile,steps:steps)
    }

    private func begin(background: Bool = false, system: Bool = false, resume: Bool = false,
                       plain:Bool = false, direct:Bool = false, profile:ShortcutProfile? = nil,
                       steps:[TakePass]? = nil) {
        guard phase == .idle, editor == nil || resume else { return }
        preferences.gate.stop()
        if !resume {
            directField = direct
            fieldStreaming = profile?.streamField ?? true
            skipRewrite = plain || direct
            floatingTake = !background && !system && !direct && (profile != nil || preferences.floating)
            if !background && !system {
                var take = newTake()
                if let steps { take.passes = steps }
                if let model = profile?.model.trimmingCharacters(in:.whitespacesAndNewlines), !model.isEmpty {
                    take.modelOverride = model
                }
                if skipRewrite { take.passes = []; take.rewrite.when = .off; take.append.when = .off }
                openEditor(take, floating:floatingTake)
            }
        }
        if !asking {
            countdown?.cancel()
            paused = false
            held = false
            editor?.beginSpeech()
        }
        output = system ? MacAudio() : nil
        lastAlert = nil
        rewrite?.dismiss()
        rewrite = nil
        let enabled = UserDefaults.standard.bool(forKey: "liveRewrite")
        if !background && !system && enabled && !floatingTake && !skipRewrite {
            rewrite = RewritePreview(enabled: enabled, atEnd: UserDefaults.standard.bool(forKey: "rewriteAtEnd"),
                                     insert: nil,
                                     finish: { [weak self] in
                                         if self?.phase == .listening { self?.stop() }
                                     }, copy: { [weak self] in self?.copy($0) ?? false })
        }
        rolling = background
        muted = false
        chipVisibleForRetry = false
        recoveringAudio = false
        let token = UUID()
        generation = token
        hide?.cancel()
        chip.resize(small: small)
        field = rolling || floatingTake ? nil : Target.capture()
        cursor = rolling || floatingTake || field?.writable == true ? nil : CursorInput()
        cursor?.isCurrentTake = { [weak self] in self?.generation == token }
        cursor?.onFailure = { [weak self] reason in
            guard let self, generation == token else { return }
            if phase == .idle { notice("Paste stopped", reason, alert:true) }
            else { loseField(); lastAlert = reason }
        }
        insertOnFinish = field?.writable == true || cursor != nil
        stream = liveText ? field?.stream() : nil
        copyOnFinish = !rolling && !floatingTake && !insertOnFinish && copyUnsupported
        text = ""
        takeDraft = TakeDraft()
        chip.track(mouse ? nil : field?.caret())
        phase = .authorizing
        refreshIcon()
        updateChip()
        if let output {
            Task { [weak self] in
                do {
                    try await output.prepare()
                    guard let self, self.output === output, self.phase == .authorizing else { return }
                    self.connect()
                } catch {
                    if self?.output === output { self?.finish(error.localizedDescription, insert: false) }
                }
            }
            return
        }
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized: connect()
        case .notDetermined:
            // Approval may take focus away. Never start later in another app.
            AVCaptureDevice.requestAccess(for: .audio) { granted in
                Task { @MainActor [weak self] in
                    guard let self, self.generation == token, self.phase == .authorizing else { return }
                    self.finish(nil, insert: false)
                    let ready = background ? "Choose Transcribe microphone in background again" : (self.startLabel.map { "Ready · press " + $0 } ?? "Ready · use mic menu")
                    self.notice("KKS Dictate", granted ? ready : "Microphone permission required",
                                alert: !granted)
                }
            }
        default:
            finish("Allow microphone access in Settings", insert: false)
        }
    }

    private func connect() {
        phase = .connecting
        refreshIcon()
        updateChip()
        let current = Worker()
        worker = current
        current.onReading = { [weak self] event in self?.receive(event) }
        current.onEnd = { [weak self] error in self?.finish(error, insert: false) }
        let configured = UserDefaults.standard.object(forKey: "voiceMinutes") as? Int ?? 15
        capture = VoiceHistory(minutes: rolling ? configured : 15, rolling: rolling, system: output != nil)
        if !asking, let editor, audioMinutes != 0 {
            let recovery = TakeAudio(directory: store.audio, id: editor.take.id, minutes: audioMinutes)
            recovery.failed = { [weak self, weak editor] error in
                guard let self, self.editor === editor else { return }
                self.reportProblem(error)
            }
            capture?.referenceAudio = { recovery.excerpt($0) }
            audio = recovery
        }
        do { try current.start(remote: remote, rolling: rolling, system: output != nil, recover: audio != nil) }
        catch { finish(error.localizedDescription, insert: false); return }
        timeout(25)
        guard field != nil || cursor != nil else { return }
        changes = field?.observe { [weak self] in self?.trackField() }
        // Scrolling or moving a window need not emit a selection change.
        let interval = Duration.milliseconds(changes == nil ? 160 : 250)
        watch = Task { [weak self] in
            while !Task.isCancelled {
                do { try await Task.sleep(for: interval) } catch { return }
                self?.trackField()
            }
        }
    }

    private func timeout(_ seconds: Int) {
        deadline?.cancel()
        deadline = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(seconds)) } catch { return }
            self?.finish("Voicecore timed out", insert: false)
        }
    }

    private func expectAudio() {
        lastAudio = .now
        meterDeadline = Task { [weak self] in
            while let self, !Task.isCancelled {
                let until = self.lastAudio.advanced(by: .seconds(5))
                if ContinuousClock.now >= until {
                    self.finish("Audio stream interrupted", insert: false)
                    return
                }
                do { try await Task.sleep(until: until, clock: .continuous) } catch { return }
            }
        }
    }

    private func receive(_ event: Reading) {
        guard let capture else { return }
        if event.kind == "gate" {
            if let point = try? JSONDecoder().decode(GateReading.self,from:Data(event.text.utf8)) {
                preferences.gate.status = event.original
                preferences.gate.accept(point,at:event.level)
                if !asking { editor?.activity(point.speech,at:event.level) }
            }
            return
        }
        if event.kind == "signal" && event.original == "words", preferences.gate.visible { preferences.gate.timing(event) }
        if event.kind == "pcm" && !rolling {
            do { try audio?.accept(event) }
            catch { reportProblem(error.localizedDescription); audio = nil }
            return
        }
        do { try capture.accept(event) }
        catch { finish("Voice timeline interrupted", insert: false); return }
        switch event.kind {
        case "channels", "deferred":
            preferences.delivered(event)
        case "device":
            microphone = event.text
            if let output, let worker {
                let token = generation
                let fail: @Sendable (String) -> Void = { [weak self] message in
                    Task { @MainActor in
                        if self?.generation == token { self?.finish(message, insert: false) }
                    }
                }
                Task {
                    do { try await output.start(worker.destination, failure: fail) }
                    catch { fail(error.localizedDescription) }
                }
            }
        case "limit" where phase == .listening:
            meterDeadline?.cancel()
            phase = .finishing
            refreshIcon()
            updateChip()
            timeout(recoveringAudio ? 135 : 70)
        case "listening" where phase == .connecting:
            if !asking { timeline.add(capture) }
            deadline?.cancel()
            phase = .listening
            if rolling { chip.stopTracking() }
            expectAudio()
            refreshIcon()
            status.button?.toolTip = (rolling ? "Background transcription · " : "Listening · ") + microphone
            updateChip()
        case "level" where phase == .listening:
            lastAudio = .now
            if rolling { timeline.changed(capture) }
            else { chip.level(event.level) }
        case "retry":
            if !event.text.isEmpty {
                recoveringAudio = true
                if phase == .finishing { timeout(135) }
            }
            if !rolling { takeDraft.retry() }
            if phase == .listening {
                chipVisibleForRetry = true
                chip.notice("Recovering", event.text.isEmpty ? "Buffering audio…" : event.text)
            }
            status.button?.toolTip = "Recovering transcript from buffered audio"
        case "muted" where phase == .listening:
            muted = event.level != 0
            status.button?.contentTintColor = muted ? .systemOrange : .systemRed
            if output == nil {
                if muted && rolling { chip.follow(nil) }
                updateChip()
            }
        case "signal" where !rolling && !asking && event.original == "activity":
            if let note = try? JSONDecoder().decode(ServiceActivity.self,from:Data(event.text.utf8)) {
                editor?.serviceActivity(note.data.speaking,at:event.level + note.end)
            }
        case "signal" where rolling && phase == .listening:
            if !muted && chipVisibleForRetry { chip.hide(); chipVisibleForRetry = false }
        case "alignment" where !rolling && !asking:
            editor?.align(event.text)
        case "segment":
            recoveringAudio = false
            takeDraft.settled()
            timeline.changed(capture, force: true)
        case "draft" where phase == .listening || phase == .finishing:
            if rolling { timeline.changed(capture, force: true); return }
            guard takeDraft.accept(event) else { return }
            text = event.text
            if asking { editor?.panel?.instructionRecording(true, words: text); return }
            editor?.update(text, original: event.original)
            rewrite?.update(text, final: false)
            if phase == .listening, insertOnFinish, cursorStreaming, let cursor {
                if !cursor.update(text, final: false) {
                    loseField()
                    lastAlert = cursor.problem ?? "Cursor changed. Check Recent dictations."
                }
            } else if insertOnFinish, let stream, let field {
                if stream.revise(text, in: field) {
                    trackField()
                } else {
                    insertOnFinish = false
                    self.stream = nil
                }
            }
            updateChip()
        case "final" where phase == .finishing:
            if rolling { finish(nil, insert: false); return }
            if event.text.contains(where: { !$0.isWhitespace }) {
                takeDraft.accept(event)
                text = event.text
                if !asking { editor?.update(text, original: event.original, settled: true) }
                rewrite?.update(text, final: true)
                finish(nil, insert: insertOnFinish)
            } else { finish("No speech recognised", insert: false) }
        case "error": finish(event.text, insert: false)
        default: break
        }
    }

    @objc private func pause() {
        if phase == .idle { closeEditor(); return }
        saveOnly = true
        pausing = false
        askWhenPaused = false
        rewrite?.dismiss()
        rewrite = nil
        // Esc keeps the dictation as a draft. Withdraw just this take's
        // provisional text if the address and every character still agree.
        cursor?.cancel()
        if insertOnFinish, let stream, stream.hasText, let field {
            _ = stream.revise("", in: field)
        }
        stream = nil
        insertOnFinish = false
        copyOnFinish = false
        switch phase {
        case .listening: stop()
        case .finishing: finish(nil, insert: false)
        case .connecting, .authorizing: finish(nil, insert: false)
        case .idle: break
        }
    }

    private func finishShortcut(insert:Bool) {
        guard !rolling, !asking else { return }
        if phase == .idle, paused {
            paused = false
            held = false
            if floatingTake, let editor {
                editor.finish()
                if insert { requestInsertion(editor) }
            } else { closeEditor() }
            return
        }
        if phase == .authorizing || phase == .connecting { pause(); return }
        guard phase == .listening else { return }
        stop()
        if insert, phase == .finishing, floatingTake, let editor {
            requestInsertion(editor)
        }
    }

    private func stop() {
        meterDeadline?.cancel()
        cursor?.awaitFinal()
        phase = .finishing
        refreshIcon()
        updateChip()
        timeout(recoveringAudio ? 135 : 70)
        if let output { output.stop(commit: true); return }
        do { try worker?.stop() }
        catch { finish("Voicecore disconnected", insert: false) }
    }

    private func finish(_ error: String?, insert: Bool) {
        guard phase != .idle else { return }
        if !insert || error != nil || saveOnly { cursor?.cancel() }
        let saved = takeDraft.saved(interrupted: error != nil)
        audio?.close()
        audio = nil
        takeDraft = TakeDraft()
        if let saved, error != nil {
            rewrite?.interrupted(saved.text)
        } else if saved == nil {
            rewrite?.dismiss()
            rewrite = nil
        }
        changes?.stop()
        changes = nil
        chip.stopTracking()
        watch?.cancel()
        deadline?.cancel()
        meterDeadline?.cancel()
        output?.stop(commit: false)
        output = nil
        worker?.close()
        worker = nil
        if let capture {
            capture.close()
            timeline.changed(capture, force: true)
        }
        capture = nil
        rolling = false
        phase = .idle
        refreshIcon()
        defer { field = nil; cursor = nil; stream = nil; text = ""; insertOnFinish = false; copyOnFinish = false }
        let ready = !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        if asking {
            asking = false
            editor?.panel?.instructionRecording(false, words: saved?.text)
            if let error { editor?.panel?.message(error) }
            chip.hide()
            syncShortcuts()
            saveOnly = false
            return
        }
        if let editor {
            if saved == nil, error == nil, editor.take.text.isEmpty, editor.take.versions.isEmpty {
                let id = editor.take.id
                closeEditor()
                store.remove(id)
                return
            }
            if let saved, error != nil {
                editor.update(saved.text, original: saved.original, settled: true)
            }
            let wait = pausing && error == nil && !saveOnly
            paused = wait
            pausing = false
            if saveOnly || wait || !floatingTake || error != nil { chip.hide() }
            else if editor.isBusy || editor.passes.contains(where:{ $0.rule.when != .off }) { showFinishing() }
            if saveOnly { editor.cancel() }
            editor.stopped(error, alternatives: saved?.alternatives ?? [], pause: wait, keepOnly: saveOnly)
            if saveOnly { closeEditor(); return }
            if wait {
                if !floatingTake && insert && ready {
                    let delivered: Bool
                    if let cursor { delivered = cursor.update(text, final:true) }
                    else if let field { delivered = stream?.revise(text, in:field) ?? field.insert(text) }
                    else { delivered = false }
                    if !delivered {
                        askWhenPaused = false
                        notice("Paused · draft kept", cursor?.problem ?? "Check the field and Recent dictations.",alert:true)
                        return
                    }
                }
                if askWhenPaused { askWhenPaused = false; startInstruction() }
                else { chip.notice("Paused", "Resume when ready") }
                return
            }
            askWhenPaused = false
            if !floatingTake { closeEditor() }
            else if error == nil { return }
        }
        if let error {
            notice(saved != nil ? "Draft kept · Recent dictations" : "KKS Dictate", error, alert: true)
        } else if ready && floatingTake && rewrite?.visible == true {
            chip.hide()
        } else if ready && copyOnFinish {
            copy(text)
        } else if ready {
            if insert, let cursor {
                if !cursor.update(text, final: true) {
                    notice("Paste stopped", cursor.problem ?? "Check the field and Recent dictations.", alert: true)
                } else if cursor.revised {
                    notice("Earlier words changed", "The corrected text is in Recent dictations.")
                } else { chip.hide() }
            } else if insert, let field, stream?.revise(text, in: field) ?? field.insert(text) {
                chip.hide()
            } else {
                notice("Draft kept", "Mic menu → Copy last dictation")
            }
        } else {
            chip.hide()
        }
    }

    @objc private func quit() { NSApp.terminate(nil) }

    // A normal Quit can immediately follow Keep or Remove. Let the last
    // atomic replacement finish without blocking the main actor.
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        generation = UUID()
        if phase != .idle { finish("Recording interrupted", insert: false) }
        closeEditor()
        let library = activeWorkspace?.contexts
        let timeout = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(5)) } catch { return }
            library?.cancelDrainNotification()
            self?.notice("History", "Still saving. Quit again when the write finishes.", alert: true)
            sender.reply(toApplicationShouldTerminate: false)
        }
        store.drain { saved in
            TakeAudio.drain {
                let complete: @MainActor (Bool) -> Void = { ok in
                    if !timeout.isCancelled {
                        timeout.cancel()
                        sender.reply(toApplicationShouldTerminate: saved && ok)
                    }
                }
                if let library, library.hasPendingWrites { library.whenDrained(complete) }
                else { complete(true) }
            }
        }
        return .terminateLater
    }

    func applicationWillTerminate(_ notification: Notification) {
        DraftPaste.restoreOnQuit()
        rewrite?.dismiss()
        keys.close()
        activeWorkspace?.close()
        output?.stop(commit: false)
        worker?.close()
    }
}

extension Dictate {
    private func startStore() {
        TakeAudio.prune(directory: store.audio)
        store.onExpire = { [weak self] id in
            if let self { TakeAudio.remove(directory: self.store.audio, id: id) }
        }
        store.problem = { [weak self] in self?.reportProblem($0) }
        store.changed = { [weak self] in self?.history?.refresh() }
        NotificationCenter.default.addObserver(self, selector: #selector(historySettings),
                                               name: .takeRetentionChanged, object: nil)
        store.load()
    }

    @objc private func historySettings() { store.expire() }

    private func reportProblem(_ problem: String) {
        lastAlert = problem
        editor?.panel?.message(problem)
        if phase == .idle { notice("Dictation", problem, alert: true) }
    }

    private func newTake() -> Take {
        var take = Take(source: remote ? "Rocket Fish" : "This Mac")
        if floatingTake {
            take.passes = TakePresets.sequence
            take.rewrite = TakePresets.preferred(append: false)
            take.append = TakePresets.preferred(append: true)
        }
        return take
    }

    private func respond(_ reference: TakeReference) {
        guard phase == .idle, editor == nil else {
            editor?.panel?.message("Finish this take before dictating a new response.")
            return
        }
        var value = Take(source: "Reader · " + (remote ? "Rocket Fish" : "This Mac"))
        value.attach([reference])
        openEditor(value, floating: true)
        begin(resume: true)
    }

    private func openEditor(_ take: Take, floating: Bool) {
        floatingTake = floating
        let current = TakeEditor(take, store: store)
        store.active = take.id
        editor = current
        guard floating else { return }
        let panel = TakePanel(current)
        current.panel = panel
        activeWorkspace?.pairWithDraft(panel.window)
        panel.openSettings = { [weak self] in self?.holdClock(); self?.settingsWindow.showAppearance() }
        panel.copy = { [weak self] in self?.copy($0) ?? false }
        panel.attachments.sources = { [weak self] in
            guard let self else { return [] }
            var choices = self.workspace.references()
            for old in self.store.takes where old.id != self.editor?.take.id {
                let name = old.date.formatted(date: .abbreviated, time: .shortened)
                let key = "dictation:" + old.id.uuidString
                if !old.original.isEmpty {
                    choices.append(TakeReference(title: "\(name) · Original", text: old.original, origin: key))
                }
                for version in old.versions.reversed() where !version.combined.isEmpty {
                    choices.append(TakeReference(title: "\(name) · \(version.title)", text: version.combined,
                                                 origin: key + ":" + version.id.uuidString))
                }
            }
            return choices
        }
        current.read = { [weak self] words, origin in self?.workspace.readVersion(words, origin: origin) }
        current.hold = { [weak self] in self?.holdClock() }
        current.dismiss = { [weak self] in self?.pause() }
        current.dictateInstruction = { [weak self] in self?.startInstruction() }
        current.ready = { [weak self, weak current] success in
            guard let self, let current, self.editor === current, self.phase == .idle, !self.paused else { return }
            if success && !self.saveOnly && !current.take.text.isEmpty {
                // An already-open control holds automatic delivery only. Edits,
                // dismissal and pause after the key press disarm the request.
                if let destination = self.pendingInsert {
                    self.insertReview(current, into: destination)
                    return
                }
                if current.reviewJoin || current.panel?.isInteracting == true { self.holdClock() }
                if let reason = self.insertionIssue, self.held {
                    self.insertionBlocked(current,reason)
                    return
                }
                self.beginClock()
                current.panel?.presentMarkdown()
            } else {
                self.pendingInsert = nil
                self.held = true
                self.chip.hide()
            }
        }
        panel.show()
        syncShortcuts()
    }

    private func closeEditor() {
        directField = false
        insertionIssue = nil
        skipRewrite = false
        pendingInsert = nil
        countdown?.cancel()
        countdown = nil
        countdownEnd = nil
        secondsLeft = 0
        held = false
        paused = false
        pausing = false
        saveOnly = false
        asking = false
        askWhenPaused = false
        chip.hide()
        editor?.close()
        editor = nil
        syncShortcuts()
        store.active = nil
        store.expire()
    }

    private func startInstruction() {
        guard editor?.panel != nil else { return }
        if asking {
            if phase == .listening { stop() }
            return
        }
        if phase == .listening {
            askWhenPaused = true
            pausing = true
            stop()
            return
        }
        guard phase == .idle else { return }
        holdClock()
        asking = true
        editor?.panel?.instructionRecording(true)
        begin(resume: true)
    }

    @objc private func toggleTakePanel() {
        editor?.panel?.toggleVisibility()
        updateChip()
    }

    @objc private func togglePause() {
        guard editor != nil, !asking else { return }
        if pendingInsert != nil || (phase == .finishing && !pausing) {
            holdClock()
        } else if phase == .listening {
            pausing = true
            stop()
        } else if phase == .idle {
            if paused { editor?.panel?.message(""); begin(resume: true) }
            else if held {
                guard editor?.needsReview != true else { return }
                held = false
                if editor?.isBusy != true {
                    if secondsLeft <= 0 { beginClock() } else { runClock() }
                }
            } else { holdClock() }
        }
    }

    private func beginClock() {
        countdownLength = Double(min(30,max(1, UserDefaults.standard.object(forKey: "takeSeconds") as? Int ?? 5)))
        secondsLeft = countdownLength
        if held { chip.countdown(1, paused: true) }
        else { runClock() }
    }
    private func holdClock() {
        guard phase == .idle || phase == .finishing, !paused else { return }
        pendingInsert = nil
        held = true
        if phase == .finishing || editor?.isBusy == true { chip.hide() }
        if let end = countdownEnd {
            let duration = ContinuousClock.now.duration(to: end).components
            secondsLeft = max(0, Double(duration.seconds) + Double(duration.attoseconds) * 1e-18)
        }
        countdown?.cancel()
        countdown = nil
        countdownEnd = nil
        if secondsLeft > 0 { chip.countdown(secondsLeft / countdownLength, paused: true) }
    }
    private func runClock() {
        countdown?.cancel()
        hide?.cancel()
        // Bind before the countdown. Never follow focus to another field.
        let auto = UserDefaults.standard.bool(forKey:"insertAtZero")
        insertionIssue = nil
        let destination = auto ? insertionDestination() : nil
        let end = ContinuousClock.now.advanced(by: .seconds(secondsLeft))
        countdownEnd = end
        chip.countdown(secondsLeft / countdownLength, paused: false)
        countdown = Task { [weak self] in
            while let self, !Task.isCancelled, !self.held, self.editor != nil {
                let duration = ContinuousClock.now.duration(to: end).components
                let left = Double(duration.seconds) + Double(duration.attoseconds) * 1e-18
                if left <= 0 {
                    guard let current = self.editor else { return }
                    if !auto { self.closeEditor() }
                    else if let destination, !current.isBusy, !current.needsReview, current.panel?.isInteracting == false {
                        self.insertReview(current,into:destination)
                    } else {
                        self.insertionBlocked(current,self.insertionIssue ?? "No unchanged destination. Draft kept.")
                    }
                    return
                }
                self.chip.countdown(left / self.countdownLength, paused: false)
                do { try await Task.sleep(for: .milliseconds(50)) } catch { return }
            }
        }
    }

    private func showFinishing() {
        hide?.cancel()
        if phase == .finishing {
            chip.show("", pendingInsert == nil ? "Finalising speech…" : "Speech → insert")
        } else {
            chip.show("", pendingInsert == nil ? "Finishing edits…" : "Edits → insert")
        }
        chip.track(nil)
    }

    @objc private func insertDraftNow() {
        guard phase == .idle, !paused, !asking, let editor, editor.panel != nil else { return }
        guard let destination = explicitDestination(editor) else { return }
        editor.stopProcessing()
        insertReview(editor,into:destination,explicit:true)
    }

    private func insertionBlocked(_ current:TakeEditor, _ reason:String) {
        holdClock()
        insertionIssue = reason
        current.panel?.message(reason)
        chip.hide()
        if phase == .idle { notice("Draft kept",reason,alert:true) }
        else { chip.notice("Draft kept",reason,alert:true) }
    }

    private func explicitDestination(_ current:TakeEditor) -> (@MainActor (String) -> Bool)? {
        insertionIssue = nil
        guard let destination = insertionDestination() else {
            insertionBlocked(current,insertionIssue ?? "Click in a writable field and press Insert again.")
            return nil
        }
        holdClock()
        return destination
    }

    private func requestInsertion(_ current: TakeEditor) {
        guard current.panel != nil else { return }
        // No earlier request survives a failed turn. Only a new explicit
        // keystroke may insert the reviewed, committed draft.
        if current.needsReview && (phase != .idle || current.isBusy) {
            insertionBlocked(current,"Wait for the current edit, then press Insert again.")
            return
        }
        guard let destination = explicitDestination(current) else { return }
        if phase == .finishing || current.isBusy {
            // One explicit request, never an instruction to use a future focus.
            // Keep this request only through the active bounded work. A
            // focus change, edit, failure, pause or dismissal still disarms it.
            pendingInsert = destination
            showFinishing()
            if phase == .idle { current.finish() }
        } else {
            insertReview(current, into: destination, explicit:true)
        }
    }

    private func insertReview(_ current: TakeEditor, into destination: @MainActor (String) -> Bool, explicit:Bool = false) {
        pendingInsert = nil
        guard let panel = current.panel, !current.isBusy, explicit || !current.needsReview else { return }
        holdClock()
        current.flushEdit()
        insertionIssue = nil
        guard destination(panel.insertion) else {
            insertionBlocked(current,insertionIssue ?? "Destination changed. Press Insert at the intended cursor.")
            return
        }
        closeEditor()
    }

    @objc private func showDrafts() {
        holdClock()
        if history == nil {
            let view = TakeHistory()
            view.takes = { [weak self] in self?.store.takes ?? [] }
            view.audio = { [weak self] id in
                guard let self else { return (false,false) }
                return (TakeAudio.available(directory: self.store.audio, id: id),
                        TakeAudio.isKept(directory: self.store.audio, id: id))
            }
            view.copy = { [weak self] in self?.copy($0) ?? false }
            view.action = { [weak self] take,version,action in self?.historyAction(take,version,action) }
            history = view
        }
        history?.show()
    }

    private func historyAction(_ old: Take, _ version: TakeVersion?, _ action: String) {
        let value = version?.combined ?? old.original
        let origin = "Dictation \(old.id) · \(version?.id.uuidString ?? "original")"
        if action == "read" { workspace.readVersion(value, origin: origin); return }
        if action == "insert" {
            insertionIssue = nil
            if insertionDestination()?(value) != true { reportProblem(insertionIssue ?? "Place the cursor in a writable destination first.") }
            return
        }
        guard phase == .idle, !retrying.contains(old.id) else { reportProblem("Finish the current recording or retry first."); return }
        if editor?.take.id == old.id && editor?.isBusy == true { reportProblem("Finish the edit first."); return }
        if editor != nil { closeEditor() }
        guard var take = store.takes.first(where: { $0.id == old.id }) else { return }
        switch action {
        case "delete", "deleteAudio":
            TakeAudio.remove(directory: store.audio, id: take.id)
            if action == "delete" { store.remove(take.id) }
            history?.refresh()
        case "keepAudio":
            let keep = !TakeAudio.isKept(directory: store.audio, id: take.id)
            if !TakeAudio.setKept(keep, directory: store.audio, id: take.id, minutes: audioMinutes) {
                reportProblem("Recording unavailable.")
            }
            history?.refresh()
        case "retry":
            retrying.insert(take.id)
            notice("Retrying", remote ? "Rocket Fish" : "This Mac")
            TakeAudio.retry(directory: store.audio, id: take.id, remote: remote) { [weak self] result in
                guard let self else { return }
                self.retrying.remove(old.id)
                guard var restored = self.store.takes.first(where: { $0.id == old.id }) else { return }
                switch result {
                case .success(let words):
                    restored.versions.append(TakeVersion(parent: nil, title: "Retranscribed", text: words,
                                                         appendix: "", instruction: "", references: []))
                    if restored.text.isEmpty { restored.text = words; restored.head = restored.versions.last?.id }
                    self.store.save(restored)
                    self.notice("Recovered", "New version in history")
                case .failure(let error): self.reportProblem(error.localizedDescription)
                }
            }
        case "transform":
            // The chosen revision stays untouched. Do not resume its model
            // session or silently forward any of its previous attachments.
            let source = value
            guard !source.isEmpty else { reportProblem("Choose a version with text."); return }
            var copy = Take(source:"Transformation · " + old.source)
            copy.original = source
            copy.text = source
            copy.interrupted = false
            copy.passes = []
            copy.snapshot("Source · " + origin)
            history?.dismiss()
            held = true
            openEditor(copy,floating:true)
            editor?.save()
            editor?.panel?.showOperations(document:true)
        case "open", "resume", "branch", "revert":
            take.select(version, reverting: action == "revert")
            if action == "branch" { take.snapshot("Branch · " + (version?.title ?? "Original"), force: true) }
            history?.dismiss()
            held = true
            openEditor(take, floating: true)
            if action == "resume" { begin(resume: true) }
            else {
                editor?.save()
                editor?.panel?.message("Press Dictate to insert · Esc to save")
            }
        default: break
        }
    }
}
