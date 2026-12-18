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
        value.inspectClip = { [weak self] clip in
            if let copy = VoiceHistory(restoring: clip) {
                self?.timeline.add(copy)
                self?.timeline.show()
            }
        }
        value.report = { [weak self] text in self?.notice("Workspace", text, alert: true) }
        value.draft = { [weak self] in self?.drafts.first(where: { !$0.expired })?.text }
        value.trackingChanged = { [weak self] in self?.preferences.tracking = $0 }
        activeWorkspace = value
        return value
    }
    private lazy var recorder = ShortcutPanel()
    private var mouse: Bool { preferences.mouse }
    private var small: Bool { preferences.small }
    private var changes: FieldChanges?
    private var lastAudio = ContinuousClock.now
    private var phase = Phase.idle
    private var shortcut = false
    private var remote: Bool { preferences.remote }
    private var copyUnsupported: Bool { preferences.copyFallback }
    private var copyOnFinish = false
    private var worker: Worker?
    private var field: Target?
    private var stream: FieldStream?
    private var cursor: CursorInput?
    private var liveText: Bool { preferences.stream }
    private var cursorStreaming: Bool { liveText && !UserDefaults.standard.bool(forKey: "terminalAtStop") }
    private var insertOnFinish = false
    private var text = ""
    private var original = ""
    private var drafts = [Draft]()
    private var draftPanel: DraftPanel?
    @objc private func showDrafts() {
        if draftPanel == nil {
            let widget = DraftPanel()
            widget.drafts = { [weak self] in self?.drafts ?? [] }
            widget.copy = { [weak self] in self?.copy($0) ?? false }
            draftPanel = widget
        }
        draftPanel?.show()
    }
    private var hide: Task<Void, Never>?
    private var expiry: Task<Void, Never>?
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
        let menu = NSMenu()
        menu.delegate = self
        status.menu = menu
        chip.resize(small: small)
        preferences.remember = { [weak self] enabled in
            self?.workspace.contexts.setTracking(enabled)
            self?.preferences.tracking = enabled
        }
        preferences.run = { [weak self] command in self?.configure(command) }
        keys.recording = { [weak self] stroke in
            guard let self, recorder.isVisible else { return false }
            recorder.accept(stroke)
            return true
        }
        keys.problem = { [weak self] in self?.notice("Shortcut", $0, alert: true) }
        keys.action = { [weak self] key in
            guard let self else { return }
            switch key {
            case .dictate: toggle()
            case .rolling: background()
            case .macAudio: macOutput()
            case .timeline: showTimeline()
            case .keep: pause()
            case .drafts: showDrafts()
            case .copyLast: copyDraft()
            case .copyOriginal: copyOriginal()
            case .streaming:
                if phase == .idle { toggleLive(); notice("Stream into field", liveText ? "On" : "Off") }
            default: workspace.perform(key)
            }
        }
        shortcut = keys.install()
        let center = NSWorkspace.shared.notificationCenter
        center.addObserver(self, selector: #selector(switched), name: NSWorkspace.didActivateApplicationNotification, object: nil)
        center.addObserver(self, selector: #selector(sleeping), name: NSWorkspace.willSleepNotification, object: nil)
        center.addObserver(self, selector: #selector(sleeping), name: NSWorkspace.sessionDidResignActiveNotification, object: nil)
        refreshIcon()
        if !shortcut && keys.desired(.dictate) != nil {
            notice("Shortcut in use", "Start from the mic menu", alert: true)
        } else if shortcut {
            notice("\(keys.chord.label)   ·   KKS Dictate", "Ready to dictate")
        }
    }

    private func refreshIcon() {
        preferences.active = phase != .idle
        let icon = switch phase {
        case .idle: "mic"
        case .listening: "waveform"
        default: "ellipsis"
        }
        status.button?.image = NSImage(systemSymbolName: icon, accessibilityDescription: "KKS Dictate")
        status.button?.contentTintColor = phase == .listening ? .systemRed : nil
        status.button?.toolTip = "KKS Dictate" + (shortcut ? "  \(keys.chord.label)" : "")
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

    private func prune() {
        drafts.removeAll(where: { $0.expired })
        draftPanel?.refresh()
        expiry?.cancel()
        guard let oldest = drafts.last else { return }
        expiry = Task { [weak self] in
            do { try await Task.sleep(until: oldest.expires, clock: .continuous) } catch { return }
            self?.prune()
        }
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        prune()
        menu.removeAllItems()
        func add(_ title: String, _ action: Selector?, tag: Int = 0) {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            item.tag = tag
            menu.addItem(item)
        }
        let command = switch phase {
        case .idle: "Dictate"
        case .authorizing, .connecting: "Cancel"
        case .listening: rolling ? (output == nil ? "Stop microphone transcription" : "Stop Mac playback transcription") : "Finish dictation"
        case .finishing: "Finishing…"
        }
        let binding: Binding = rolling ? (output == nil ? .rolling : .macAudio) : .dictate
        add(command + keys.label(binding), phase == .finishing ? nil : #selector(toggle))
        if phase == .listening {
            add((muted ? "Silent · " : "Listening · ") + microphone, nil)
            if cursor?.waiting == true { add("Waiting for a clear place to resume typing", nil) }
        }
        if phase == .idle {
            add("Transcribe microphone in background" + keys.label(.rolling), #selector(background))
            add("Transcribe Mac playback" + keys.label(.macAudio), #selector(macOutput))
        }
        add("Voice timeline" + keys.label(.timeline), #selector(showTimeline))
        if !rolling && (phase == .listening || phase == .finishing) {
            add("Keep as draft" + keys.label(.keep), #selector(pause))
        }
        addFieldStatus(to: menu)
        add("Stream into field", phase == .idle ? #selector(toggleLive) : nil)
        menu.items.last?.state = liveText ? .on : .off
        add("Copy when insertion unavailable", phase == .idle ? #selector(toggleCopy) : nil)
        menu.items.last?.state = copyUnsupported ? .on : .off
        menu.addItem(.separator())
        func readLabel(_ key: Binding) -> String {
            if !keys.assigned(key), keys.desired(key) != nil { return "  ·  Shortcut unavailable" }
            return keys.label(key)
        }
        workspace.menu(menu, workspaceKey: keys.label(.workspace), readKey: readLabel(.read),
                       clipboardKey: readLabel(.readClipboard), readerKey: readLabel(.reader))
        menu.addItem(.separator())
        add("Recent dictations" + keys.label(.drafts), #selector(showDrafts))
        add("Copy last dictation" + keys.label(.copyLast), drafts.isEmpty ? nil : #selector(copyDraft))
        if let last = drafts.first, last.text != last.original {
            add("Copy original words" + keys.label(.copyOriginal), #selector(copyOriginal))
        }
        if drafts.count > 1 {
            let recent = NSMenu()
            for draft in drafts {
                let time = draft.date.formatted(date: .omitted, time: .standard)
                let label = draft.text.prefix(44).replacingOccurrences(of: "\n", with: " ")
                let item = NSMenuItem(title: "\(time)   \(label)", action: #selector(copyRecent(_:)), keyEquivalent: "")
                item.target = self
                item.representedObject = draft.id
                recent.addItem(item)
            }
            let parent = NSMenuItem(title: "Copy recent", action: nil, keyEquivalent: "")
            menu.addItem(parent)
            parent.submenu = recent
        }
        if phase == .idle { add("Forget recent dictations and voice history", #selector(forget)) }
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
        add("Settings…", phase == .idle ? #selector(openSettings) : nil)
        add("Edit replacements…", #selector(vocabulary))
        menu.addItem(.separator())
        add("Quit KKS Dictate", #selector(quit))
    }

    func menuDidClose(_ menu: NSMenu) {
        // AppKit can dispatch a selected submenu action after menuDidClose.
        // Retire that exact submenu on the next turn, never a replacement.
        let old = menu.items.first(where: { $0.title == "Copy recent" })?.submenu
        DispatchQueue.main.async { old?.removeAllItems() }
    }

    @objc private func toggleCopy() { preferences.copyFallback.toggle() }
    @objc private func toggleLive() { preferences.stream.toggle() }
    @objc private func service(_ sender: NSMenuItem) { preferences.remote = sender.tag == 1 }
    @objc private func openSettings() { settingsWindow.show() }

    private func configure(_ command: Preferences.Command) {
        guard phase == .idle else { return }
        switch command {
        case .record(let key, let pair):
            recorder.title = key.name
            recorder.save = { [weak self] first, second in self?.set(first, second, for: key) ?? false }
            recorder.present(pair: pair)
        case .reset(let key): _ = set(key.standard, nil, for: key)
        case .clear(let key): _ = set(nil, nil, for: key)
        case .access: accessibility()
        case .reveal: reveal()
        case .vocabulary: vocabulary()
        case .widgets: workspace.editWidgets()
        case .reload: workspace.reloadWidgets()
        }
    }

    private func set(_ first: Shortcut?, _ second: Shortcut?, for key: Binding) -> Bool {
        guard phase == .idle, keys.bind(first, to: key, second: second) else {
            preferences.message = "Shortcut in use"
            return false
        }
        shortcut = keys.assigned(.dictate)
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
                notice(input.name, cursorStreaming ? "Stream settled words" : "Type at stop")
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

    @objc private func copyRecent(_ sender: NSMenuItem) {
        prune()
        guard let id = sender.representedObject as? UUID,
              let draft = drafts.first(where: { $0.id == id }) else { notice("Draft expired", "Choose a recent dictation"); return }
        copy(draft.text)
    }

    @objc private func copyDraft() { prune(); if let draft = drafts.first { copy(draft.text) } }
    @objc private func copyOriginal() { prune(); if let draft = drafts.first { copy(draft.original) } }
    @objc private func forget() { drafts.removeAll(); timeline.forgetAll(); prune() }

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

    @objc private func sleeping() {
        keys.releasePressed()
        if phase != .idle { finish("Recording interrupted", insert: false) }
        chip.hide()
    }

    private func loseField() {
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
            let meter = UserDefaults.standard.bool(forKey: "meterOnly") && heading.isEmpty
            chip.show(heading, meter ? "" : (text.isEmpty ? "Listening…" : text))
        case .finishing: chip.show("", "Finishing…")
        }
    }

    @objc private func toggle() {
        switch phase {
        case .idle: begin()
        case .authorizing, .connecting: finish(nil, insert: false)
        case .listening: stop()
        case .finishing: break
        }
    }

    private func begin(background: Bool = false, system: Bool = false) {
        output = system ? MacAudio() : nil
        lastAlert = nil
        rolling = background
        muted = false
        chipVisibleForRetry = false
        let token = UUID()
        generation = token
        hide?.cancel()
        chip.resize(small: small)
        keys.interceptEscape(!rolling)
        field = rolling ? nil : Target.capture()
        cursor = rolling || field?.writable == true ? nil : CursorInput()
        insertOnFinish = field?.writable == true || cursor != nil
        stream = liveText ? field?.stream() : nil
        copyOnFinish = !rolling && !insertOnFinish && copyUnsupported
        text = ""
        original = ""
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
                    let ready = background ? "Choose Transcribe microphone in background again" : self.shortcut ? "Ready · press \(self.keys.chord.label)" : "Ready · use mic menu"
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
        do { try current.start(remote: remote, rolling: rolling, system: output != nil) }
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
        do { try capture.accept(event) }
        catch { finish("Voice timeline interrupted", insert: false); return }
        switch event.kind {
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
            timeout(70)
        case "listening" where phase == .connecting:
            timeline.add(capture)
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
            if phase == .listening {
                chipVisibleForRetry = true
                chip.notice("Recovering", "Buffering audio…")
            }
            status.button?.toolTip = "Recovering transcript from buffered audio"
        case "muted" where phase == .listening:
            muted = event.level != 0
            status.button?.contentTintColor = muted ? .systemOrange : .systemRed
            if output == nil {
                if muted && rolling { chip.follow(nil) }
                updateChip()
            }
        case "signal" where rolling && phase == .listening:
            if !muted && chipVisibleForRetry { chip.hide(); chipVisibleForRetry = false }
        case "segment":
            timeline.changed(capture, force: true)
        case "draft" where phase == .listening || phase == .finishing:
            if rolling { timeline.changed(capture, force: true); return }
            text = event.text
            original = event.original
            if insertOnFinish, cursorStreaming, let cursor {
                if !cursor.update(text, final: false) { loseField() }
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
            if !event.text.isEmpty {
                text = event.text
                original = event.original
                finish(nil, insert: insertOnFinish)
            } else { finish("No speech recognised", insert: false) }
        case "error": finish(event.text, insert: false)
        default: break
        }
    }

    @objc private func pause() {
        // Esc keeps the dictation as a draft. Withdraw just this take's
        // provisional text if the address and every character still agree.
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

    private func stop() {
        meterDeadline?.cancel()
        phase = .finishing
        refreshIcon()
        updateChip()
        timeout(70)
        if let output { output.stop(commit: true); return }
        do { try worker?.stop() }
        catch { finish("Voicecore disconnected", insert: false) }
    }

    private func finish(_ error: String?, insert: Bool) {
        guard phase != .idle else { return }
        changes?.stop()
        changes = nil
        chip.stopTracking()
        watch?.cancel()
        deadline?.cancel()
        meterDeadline?.cancel()
        keys.interceptEscape(false)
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
        defer { field = nil; cursor = nil; stream = nil; text = ""; original = ""; insertOnFinish = false; copyOnFinish = false }
        let ready = !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        if ready || !original.isEmpty {
            drafts.insert(Draft(text: ready ? text : original, original: original), at: 0)
            drafts = Array(drafts.prefix(12))
            prune()
        }
        if let error {
            notice(ready ? "Draft kept · mic menu" : "KKS Dictate", error, alert: true)
        } else if ready && copyOnFinish {
            copy(text)
        } else if ready {
            if insert, let cursor {
                if !cursor.update(text, final: true) {
                    notice("Typing stopped", "Copy the full text from Recent dictations.", alert: true)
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
        guard let library = activeWorkspace?.contexts, library.hasPendingWrites else { return .terminateNow }
        let timeout = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(5)) } catch { return }
            library.cancelDrainNotification()
            self?.notice("History", "Still saving. Quit again when the write finishes.", alert: true)
            sender.reply(toApplicationShouldTerminate: false)
        }
        library.whenDrained { saved in
            if !timeout.isCancelled {
                timeout.cancel()
                sender.reply(toApplicationShouldTerminate: saved)
            }
        }
        return .terminateLater
    }

    func applicationWillTerminate(_ notification: Notification) {
        keys.close()
        activeWorkspace?.close()
        output?.stop(commit: false)
        worker?.close()
    }
}
