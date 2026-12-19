import AppKit
import AVFoundation
import SwiftUI

@MainActor
final class Preferences: ObservableObject {
    let keys: HotKeys
    private let defaults: UserDefaults
    @Published var remote: Bool {
        didSet {
            guard remote != oldValue else { return }
            defaults.set(remote ? "rocketFish" : "local", forKey: "transcriptionService")
            // A model list or an in-flight request belongs to one listener.
            cancel()
            delivery = nil
            fixedService = false
            health = ""
            channelsMessage = ""
            catalogue = nil
            catalogueMessage = ""
            models = nil
            selected = ""
            status = ""
        }
    }
    @Published var copyFallback: Bool {
        didSet { defaults.set(copyFallback, forKey: "copyWhenUnavailable") }
    }
    // Never restore active capture, clipboard monitoring or a model change.
    @Published var tracking = false
    let gate = GateMonitor()
    @Published var active = false
    @Published var busy = false
    @Published var settingsVisible = false
    @Published var fixedService = false
    @Published var health = ""
    @Published var models: VoiceModels?
    @Published var catalogue: [VoiceModels.Artifact]?
    @Published var catalogueMessage = ""
    private var readiness: Task<VoiceModels.Health?,Never>?
    private var inventory: Task<Void,Never>?
    @Published var delivery: VoiceDelivery?
    @Published var channelsMessage = ""
    @Published var updatingChannels = false
    var subscribe: ((String) throws -> Void)?
    var channelKey: String { remote ? "remoteChannels" : "localChannels" }

    func delivered(_ event: Reading) {
        updatingChannels = false
        if event.kind == "deferred" { channelsMessage = event.text; return }
        guard let state = try? JSONDecoder().decode(VoiceDelivery.self, from: Data(event.text.utf8)) else {
            channelsMessage = "Couldn’t read the subscription status."
            return
        }
        delivery = state
        channelsMessage = state.reason ?? ""
    }
    @Published var selected = ""
    @Published var status = ""
    @Published var message = ""
    @Published var trusted = false
    @Published fileprivate var appearanceRequest: UUID?
    @Published fileprivate var promptRequest: UUID?
    @Published var exclusions: String {
        didSet {
            let names = exclusions.split(separator: ",").map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
            defaults.set(names, forKey: "excludedClipboardApps")
        }
    }
    @Published var floating: Bool {
        didSet { defaults.set(floating, forKey: "floatingDictation") }
    }
    @Published var stream: Bool {
        didSet { defaults.set(!stream, forKey: "insertWhenFinished") }
    }
    @Published var mouse: Bool {
        didSet { defaults.set(mouse, forKey: "followMouse") }
    }
    @Published var small: Bool {
        didSet { defaults.set(small, forKey: "smallChip") }
    }
    enum Command { case record(Binding), recordProfile(UUID), clear(Binding), reset(Binding), vocabulary, access, reveal, widgets, reload }
    var run: (Command) -> Void = { _ in }
    var remember: (Bool) -> Void = { _ in }
    private var request: Task<Void, Never>?
    private var generation = UUID()
    init(_ keys: HotKeys, defaults: UserDefaults = .standard) {
        self.keys = keys
        self.defaults = defaults
        remote = defaults.string(forKey: "transcriptionService") == "rocketFish"
        copyFallback = defaults.bool(forKey: "copyWhenUnavailable")
        exclusions = (defaults.stringArray(forKey: "excludedClipboardApps") ?? []).joined(separator: ", ")
        floating = defaults.object(forKey: "floatingDictation") as? Bool ?? true
        stream = !defaults.bool(forKey: "insertWhenFinished")
        mouse = defaults.bool(forKey: "followMouse")
        small = defaults.bool(forKey: "smallChip")
    }

    func cancel() {
        generation = UUID()
        readiness?.cancel()
        inventory?.cancel()
        request?.cancel()
        request = nil
        busy = false
    }

    func refresh(apply: Bool = false, signal: VoiceModels.Signal? = nil, preserveChoice:Bool = false) {
        if signal != nil && (active || busy) { return }
        guard !apply || (!active && !busy && models?.words.contains(selected) == true) else { return }
        cancel()
        let token = generation
        let route = remote
        let change = apply ? selected : nil
        if !apply && signal == nil {
            readiness = Task { try? await VoiceModels.health(remote:route) }
            catalogueMessage = "Reading catalogue…"
            inventory = Task { [weak self] in
                do {
                    let entries = try await VoiceModels.catalogue(remote:route)
                    guard let self, self.generation == token, self.remote == route else { return }
                    self.catalogue = entries
                    self.catalogueMessage = ""
                } catch {
                    guard let self, self.generation == token else { return }
                    self.catalogueMessage = self.catalogue == nil ? "Catalogue unavailable for this listener." : "Catalogue refresh failed. Showing the last list."
                }
            }
        } else { readiness = nil; catalogueMessage = "" }
        let probe = readiness
        busy = true
        status = apply ? "Requesting \(selected)…" : "Reading listener…"
        request = Task { [weak self] in
            do {
                var reply = try await VoiceModels.request(remote: route, select: change, signal:signal)
                let deadline = ContinuousClock.now.advanced(by:.seconds(45))
                for attempt in 0...60 {
                    guard let self, self.generation == token, self.remote == route else { return }
                    self.fixedService = false
                    self.models = reply
                    if reply.loading == nil {
                        if !preserveChoice || !reply.words.contains(self.selected) { self.selected = reply.live }
                        self.status = "Live · " + reply.live + (reply.runtime.map { " · " + $0 } ?? "")
                        if let pool = reply.reader { self.status += " · " + pool }
                        let refused = (reply.refused_model == (change ?? signal?.name) && reply.outcome == "refused") ? reply.refused : nil
                        if change != nil { self.delivery = nil }
                        if let signal {
                            let changed = reply.signals?.contains { $0.name == signal.name && $0.enabled != signal.enabled } == true
                            self.status += changed ? " · Reader updated" : " · " + (refused ?? "Reader change unconfirmed")
                            self.delivery = nil
                        }
                        if let change, reply.live != change {
                            self.status += " · " + (refused ?? "Switch did not take effect")
                        }
                        let current:VoiceModels.Health?
                        if let probe, attempt == 0 { current = await probe.value }
                        else { current = try? await VoiceModels.health(remote:route) }
                        guard self.generation == token else { return }
                        self.health = current?.summary ?? "Session availability unknown"
                        self.busy = false
                        return
                    }
                    self.selected = reply.live
                    guard attempt < 60, ContinuousClock.now < deadline else {
                        self.status = "Still loading · last live model " + reply.live + ". Refresh to check."
                        self.busy = false
                        return
                    }
                    self.status = "Loading " + (reply.loading ?? "") + " · Live " + reply.live
                    try await Task.sleep(for: .milliseconds(750))
                    try Task.checkCancellation()
                    reply = try await VoiceModels.request(remote: route)
                }
            } catch {
                guard let self, self.generation == token else { return }
                self.status = error.localizedDescription
                self.fixedService = error is VoiceModels.Fixed
                if change != nil || signal != nil, let snapshot = try? await VoiceModels.request(remote:route), self.generation == token {
                    self.models = snapshot
                    self.selected = snapshot.live
                }
                let current:VoiceModels.Health?
                if let probe { current = await probe.value }
                else { current = try? await VoiceModels.health(remote:route) }
                guard self.generation == token else { return }
                self.health = current?.summary ?? "Session availability unknown"
                self.busy = false
            }
        }
    }
}

@MainActor
final class SettingsWindow: NSObject, NSWindowDelegate {
    let window: NSWindow
    let prefs: Preferences
    init(_ prefs: Preferences) {
        self.prefs = prefs
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 830, height: 690),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
        super.init()
        window.title = "KKS Dictate · Settings"
        window.isReleasedWhenClosed = false
        let host = NSHostingView(rootView: SettingsPage(prefs: prefs))
        host.sizingOptions = []
        window.contentView = host
        window.contentMinSize = NSSize(width: 735, height: 410)
        window.center()
        window.setFrameAutosaveName("KKSSettings")
        window.delegate = self
    }
    func show() {
        if !prefs.active && !prefs.busy { prefs.refresh() }
        present()
    }
    func showPrompts() {
        prefs.promptRequest = UUID()
        present()
    }
    func showAppearance() {
        prefs.appearanceRequest = UUID()
        present()
    }
    private func present() {
        prefs.gate.visible = true
        prefs.settingsVisible = true
        prefs.message = ""
        NSApp.activate()
        window.makeKeyAndOrderFront(nil)
    }
    func windowDidBecomeKey(_ notification: Notification) { prefs.trusted = AXIsProcessTrusted() }
    func windowDidMiniaturize(_ notification: Notification) { prefs.settingsVisible = false }
    func windowDidDeminiaturize(_ notification: Notification) { prefs.settingsVisible = true }
    func windowWillClose(_ notification: Notification) { prefs.settingsVisible = false; prefs.gate.visible = false; prefs.gate.stop(); prefs.cancel() }
}

enum SectionID: String, CaseIterable {
    case input = "Mic & service", detection = "Speech detection", signals = "Voicecore", speakers = "Speakers"
    case dictation = "Dictation", draft = "Floating draft", rewrites = "Transformations"
    case reader = "Reader", appearance = "Appearance", chip = "Indicator"
    case shortcuts = "Shortcuts", context = "Workspace", history = "History"
    var category:String {
        switch self {
        case .input,.detection,.signals,.speakers: "Voice input"
        case .dictation,.draft,.rewrites: "Writing"
        case .reader,.appearance,.chip: "Reading & display"
        case .shortcuts,.context,.history: "General"
        }
    }
    var keywords:String {
        switch self {
        case .input: "Microphone, device, Rocket Fish, Mac, transcription model, listener, catalogue, downloads, performance, latency, metrics"
        case .detection: "Voice activity detection, VAD, Silero, WebRTC, test microphone, noise, quiet, threshold, pauses, paragraphs, overlap"
        case .signals: "Channels, signals, emotion, prosody, pitch, cleaned, recognition, timing, diarization"
        case .speakers: "Voice references, name, remember, forget, speaker recognition"
        case .dictation: "Presets, profiles, stages, transformations, Field, insertion, stream, copy, replacements, vocabulary, accessibility"
        case .draft: "Countdown, rewrite, append, arrangements, defaults"
        case .rewrites: "Claude, Haiku, model, thinking, prompt, instructions, rules, cleanup, field preview"
        case .reader: "Presets, profiles, speech engine, voice, speed, playback, history, read aloud"
        case .appearance: "Font, blur, glass, colour, color, word highlight, contrast, position"
        case .chip: "Cursor, compact, meter, pointer"
        case .shortcuts: "Keys, bindings, chords, hotkey, profiles, direct to field, finish and insert"
        case .context: "Clipboard, widget, copies, exclusions, Liminal"
        case .history: "Retention, saved audio, expiry, background recording, minutes"
        }
    }
    func matches(_ query:String) -> Bool {
        let haystack = rawValue + " " + category + " " + keywords
        return query.split(whereSeparator:\.isWhitespace).allSatisfy { haystack.localizedCaseInsensitiveContains(String($0)) }
    }
    var symbol: String {
        switch self {
        case .input: "mic"
        case .speakers: "person.2"
        case .history: "clock"
        case .dictation: "waveform"
        case .signals: "slider.horizontal.3"
        case .detection: "waveform.and.mic"
        case .appearance: "circle.lefthalf.filled"
        case .draft: "text.alignleft"
        case .chip: "cursorarrow.motionlines"
        case .shortcuts: "keyboard"
        case .reader: "text.book.closed"
        case .rewrites: "text.badge.star"
        case .context: "square.grid.2x2"
        }
    }
}

private struct SettingsPage: View {
    @ObservedObject var prefs: Preferences
    @AppStorage("terminalAtStop") private var terminalAtStop = false
    @AppStorage("meterOnly") private var meterOnly = false
    @AppStorage("clipboardMinimum") private var clipboardMinimum = 0
    @AppStorage("readerVoice") private var voice = ProcessInfo.processInfo.environment["KKS_VOICE"] ?? "af_aoede.6+af_heart.2+ff_siwis.2"
    @AppStorage("readerSpeed") private var speed = Double(ProcessInfo.processInfo.environment["KKS_SPEED"] ?? "") ?? 1.3
    @State private var filter = ""
    @State private var voiceRevision = 0
    @AppStorage("speakerReferences") private var speakerReferences = ""
    @AppStorage("voiceInput") private var voiceInput = ""
    @State private var inputs: [String] = []
    @AppStorage("voiceMinutes") private var voiceMinutes = 15
    @AppStorage("readerBehaviour") private var readerBehaviour = "all"
    @AppStorage("draftBehaviour") private var draftBehaviour = "all"
    @AppStorage("readerEdge") private var readerEdge = "left"
    @AppStorage("keepReadings") private var keepReadings = true
    @AppStorage(TakePresets.key) private var transformationBook = Data()
    @AppStorage("speechMode") private var speechMode = "direct"
    @State private var section = SectionID.dictation

    @State private var query = ""
    @State private var visited:Set<SectionID> = [.dictation]

    private func select(_ id:SectionID) {
        if section == .detection && section != id && !prefs.active { prefs.gate.stop() }
        visited.insert(id)
        section = id
    }

    private var navigation: some View {
        VStack(alignment:.leading, spacing:8) {
            TextField("Find a setting",text:$query).textFieldStyle(.roundedBorder)
                .onSubmit {
                    if !query.isEmpty, let first = SectionID.allCases.first(where:{ $0.matches(query) }) { select(first) }
                }
                .overlay(alignment:.trailing) {
                    if !query.isEmpty {
                        Button { query = "" } label: { Image(systemName:"xmark.circle.fill") }
                            .buttonStyle(.plain).padding(.trailing,5).accessibilityLabel("Clear search")
                    }
                }
            ScrollView {
                VStack(alignment:.leading,spacing:3) {
                    ForEach(["Voice input","Writing","Reading & display","General"],id:\.self) { category in
                        let items = SectionID.allCases.filter { $0.category == category && $0.matches(query) }
                        if !items.isEmpty {
                            Text(category).font(.caption.bold()).foregroundStyle(.secondary).padding(.top,8)
                            ForEach(items,id:\.self) { id in
                                Button { select(id) } label: {
                                    HStack(spacing:7) {
                                        Image(systemName:id.symbol).frame(width:17)
                                        Text(id.rawValue)
                                    }
                                    .frame(maxWidth:.infinity,alignment:.leading).padding(6)
                                    .contentShape(Rectangle())
                                    .background(section == id ? Color.accentColor.opacity(0.16) : .clear,
                                                in:RoundedRectangle(cornerRadius:6))
                                }.buttonStyle(.plain).help(id.keywords)
                            }
                        }
                    }
                    if !SectionID.allCases.contains(where:{ $0.matches(query) }) {
                        Text("No matching pages").foregroundStyle(.secondary)
                    }
                    if prefs.active {
                        Text("Pause capture to switch input or service.").font(.caption).foregroundStyle(.secondary)
                    }
                    if !prefs.message.isEmpty { Text(prefs.message).font(.callout).fixedSize(horizontal:false,vertical:true) }
                }.frame(maxWidth:.infinity,alignment:.leading)
            }
        }.padding(12).frame(width:178).background(.bar)
    }

    var body: some View {
        HStack(spacing:0) {
            navigation
            Divider()
            // Mount on first use. Keep scroll positions, unsaved prompts and
            // signal selections alive when looking up a related setting.
            ZStack {
                ForEach(SectionID.allCases.filter { visited.contains($0) },id:\.self) { id in
                    ScrollView {
                        group(id) { page(id) }.padding(17)
                    }
                    .opacity(id == section ? 1 : 0)
                    .disabled(id != section).allowsHitTesting(id == section)
                    .accessibilityHidden(id != section)
                }
            }.background(Color(nsColor:.windowBackgroundColor))
        }
        .onChange(of:prefs.remote) { if !prefs.active { prefs.gate.stop() } }
        .onChange(of:prefs.promptRequest,initial:true) { if prefs.promptRequest != nil { select(.rewrites) } }
        .onChange(of:prefs.appearanceRequest,initial:true) {
            if prefs.appearanceRequest != nil { select(.appearance) }
        }
    }

    @ViewBuilder private func page(_ id:SectionID) -> some View {
        switch id {
        case .input: input
        case .detection: SpeechDetectionSettings(prefs:prefs)
        case .signals: VoiceDeliverySettings(prefs:prefs).id(prefs.remote)
        case .speakers: speakers.disabled(prefs.active)
        case .dictation: dictation.disabled(prefs.active)
        case .draft: TakePresetSettings()
        case .rewrites: RewriteSettings()
        case .reader: reader
        case .appearance: GlassSettings(request:prefs.appearanceRequest)
        case .chip: indicator
        case .shortcuts: shortcuts.disabled(prefs.active)
        case .context: context
        case .history: history.disabled(prefs.active)
        }
    }

    private func group<V: View>(_ id: SectionID, @ViewBuilder content: () -> V) -> some View {
        VStack(alignment: .leading, spacing: 9) {
            Text(id.rawValue).font(.title3.bold())
            VStack(alignment: .leading, spacing: 12, content: content)
                .frame(maxWidth: .infinity, alignment: .leading).padding(15)
                .background(Color(nsColor: .controlBackgroundColor), in: RoundedRectangle(cornerRadius: 11))
                .overlay(RoundedRectangle(cornerRadius: 11).stroke(.secondary.opacity(0.15)))
        }.padding(.top, 4).id(id)
    }

    private var input: some View {
        Group {
            Picker("Microphone", selection: $voiceInput) {
                Text("System default").tag("")
                if !voiceInput.isEmpty && !inputs.contains(voiceInput) {
                    Text(voiceInput + " · unavailable").tag(voiceInput)
                }
                ForEach(inputs, id: \.self) { Text($0).tag($0) }
            }.onAppear {
                let devices = AVCaptureDevice.DiscoverySession(deviceTypes: [.microphone, .external],
                    mediaType: .audio, position: .unspecified)
                inputs = Set(devices.devices.map(\.localizedName)).sorted()
            }
            .disabled(prefs.active)
            Picker("Transcription service", selection: $prefs.remote) {
                Text("This Mac").tag(false)
                Text("Rocket Fish").tag(true)
            }.pickerStyle(.segmented).disabled(prefs.active || prefs.busy).onChange(of: prefs.remote) { _, _ in prefs.refresh() }
            HStack {
                Picker("Model", selection: $prefs.selected) {
                    if prefs.selected.isEmpty { Text("Select model").tag("") }
                    ForEach(prefs.models?.words ?? [], id: \.self) { id in
                        let info = prefs.models?.details?.first(where:{ $0.id == id })
                        Text((info?.title ?? id) + (info?.runtime.map { " · " + $0 } ?? "")).tag(id)
                    }
                }.disabled(prefs.busy || prefs.models == nil)
                if !prefs.fixedService {
                    Button("Apply") { prefs.refresh(apply: true) }
                        .disabled(prefs.active || prefs.busy || prefs.selected.isEmpty || prefs.models?.live == prefs.selected)
                }
                Button { prefs.refresh() } label: { Image(systemName: "arrow.clockwise") }
                    .help("Refresh models").disabled(prefs.busy)
            }
            Text(prefs.status).font(.callout).textSelection(.enabled)
            if !prefs.health.isEmpty { Text("Last check · " + prefs.health).font(.caption) }
            ModelCatalogue(prefs:prefs, visible:section == .input && prefs.settingsVisible).id(prefs.remote)
            ListenerTimings(remote:prefs.remote, visible:section == .input && prefs.settingsVisible).id(prefs.remote)
            Text("The service is remembered on this Mac. Apply changes the model for everyone on this listener.")
                .foregroundStyle(.secondary).font(.caption)
        }
    }

    @AppStorage("localChannels") private var localChannels:String?
    @AppStorage("remoteChannels") private var remoteChannels:String?
    private var speakers: some View {
        let enabled = VoiceDelivery.selection(prefs.remote ? remoteChannels : localChannels)
        return Group {
            Toggle("Detect anonymous voices",isOn:SwiftUI.Binding(
                get:{ enabled.contains("voice_tracks") },
                set:{ on in
                    let values = on ? enabled.union(VoiceDelivery.tracking) : enabled.subtracting(VoiceDelivery.tracking)
                    let saved = values.sorted().joined(separator:" ")
                    if prefs.remote { remoteChannels = saved } else { localChannels = saved }
                    NotificationCenter.default.post(name:.speakerSelectionChanged,object:nil)
                }))
            Text("Uses the speaker signals available on this listener. Voice numbers start fresh for each recording item.").font(.caption)
            if !prefs.remote {
                HStack {
                    Text("Speaker names")
                    Spacer()
                    if speakerReferences == VoiceLibrary.list.path {
                        VStack(alignment:.leading) {
                            ForEach(VoiceLibrary.entries,id:\.1) { name,id in
                                HStack {
                                    Text(name)
                                    Button("Forget") {
                                        do { try VoiceLibrary.forget(id); voiceRevision += 1 }
                                        catch { prefs.message = error.localizedDescription }
                                    }
                                }
                            }
                        }.id(voiceRevision)
                    } else if !speakerReferences.isEmpty {
                        Text(URL(fileURLWithPath: speakerReferences).lastPathComponent).lineLimit(1)
                        Button("Remove") { speakerReferences = "" }
                    } else {
                        Button("Import a list…") {
                            let panel = NSOpenPanel()
                            panel.message = "Pick a list of consented voices. The linked WAVs will be sent to the local listener for each item."
                            panel.canChooseDirectories = false
                            if panel.runModal() == .OK, let url = panel.url { speakerReferences = url.path }
                        }
                    }
                }
            }
            Text("In Voice timeline → Speakers, pick Voice 1 or Voice 2 to name it. With permission, Name & remember picks a clear sample for future Mac takes.").font(.caption)
            if prefs.remote { Text("Voice matching is local. Choose This Mac in Mic & service to manage stored voices.").font(.caption) }
        }
    }

    private var history: some View {
        Group {
            Stepper("Background history · \(voiceMinutes) min", value: $voiceMinutes, in: 1...60)
            Text("Choose microphone or Mac playback from the mic menu. Both send audio to the selected service and keep recent sound in memory here. Playback requires Screen & System Audio Recording access. Stops at sleep or one hour.").font(.caption).foregroundStyle(.secondary)
            Divider()
            TakeRetentionSettings()
        }
    }

    private func behaviour(_ setting: SwiftUI.Binding<String>) -> some View {
        Picker("Sheet", selection:setting) {
            Text("All desktops").tag("all")
            Text("This desktop").tag("desktop")
            Text("Hide on outside click").tag("away")
        }.onChange(of:setting.wrappedValue) {
            NotificationCenter.default.post(name:.sheetBehaviourChanged,object:nil)
        }
    }

    private var dictation: some View {
        Group {
            PresetSettings(prefs:prefs,keys:prefs.keys,reading:false)
            Divider()
            Picker("Dictate into", selection: $prefs.floating) {
                Text("Field").tag(false)
                Text("Floating draft").tag(true)
            }.pickerStyle(.segmented)
            if prefs.floating {
                behaviour($draftBehaviour)
                Text("Press Dictate to finish. Place the cursor and press Dictate again to insert. Pause holds recording or the countdown.").font(.caption).foregroundStyle(.secondary)
            } else {
                Toggle("Stream into field", isOn: $prefs.stream)
                if prefs.stream {
                    Toggle("Wait for Stop in terminals and other fields without editing support", isOn: $terminalAtStop)
                }
                Toggle("Copy when insertion is unavailable", isOn: $prefs.copyFallback)
            }
            HStack {
                Button("Edit replacements…") { prefs.run(.vocabulary) }
                Spacer()
                if prefs.trusted {
                    Label("Field access granted", systemImage: "checkmark.circle").foregroundStyle(.secondary)
                } else {
                    Button("Show app") { prefs.run(.reveal) }
                    Button("Accessibility…") { prefs.run(.access) }
                }
            }

        }
    }

    private var indicator: some View {
        Group {
            Picker("Follow", selection: $prefs.mouse) {
                Text("Text cursor").tag(false)
                Text("Pointer").tag(true)
            }.pickerStyle(.segmented)
            HStack {
                Toggle("Compact", isOn: $prefs.small)
                Spacer()
                Toggle("Meter only while typing", isOn: $meterOnly)
            }
        }
    }

    private var shortcuts: some View {
        VStack(alignment: .leading, spacing: 8) {
            TextField("Find an action", text: $filter).textFieldStyle(.roundedBorder)
            Text("Press up to four keys in sequence. Pause 1.4 seconds to save. When shortcuts share a prefix, wait to run the shorter action or press Esc to cancel.").font(.caption).foregroundStyle(.secondary)
            ProfileShortcuts(prefs:prefs,keys:prefs.keys,filter:filter)
            ForEach(["Dictation","Workspace","Reader","Capture"], id: \.self) { title in
                let items = Binding.allCases.filter { $0.group == title && (filter.isEmpty || $0.name.localizedCaseInsensitiveContains(filter)) }
                if !items.isEmpty {
                    Text(title).font(.headline).foregroundStyle(.secondary).padding(.top, 6)
                    ForEach(items, id: \.self) { key in
                        HStack(spacing: 8) {
                            Text(key.name).fixedSize(horizontal: false, vertical: true).help(key.name)
                            Spacer()
                            Button(prefs.keys.display(key) ?? (prefs.keys.desired(key) == nil ? "Record" : "Unavailable")) {
                                prefs.run(.record(key))
                            }.frame(minWidth: 86)
                            Button { prefs.run(.clear(key)) } label: { Image(systemName: "xmark.circle") }
                                .disabled(prefs.keys.desired(key) == nil).help("Clear \(key.name)")
                            Button { prefs.run(.reset(key)) } label: { Image(systemName: "arrow.counterclockwise") }
                                .disabled(key.standard == nil).help("Restore the default")
                        }.controlSize(.small)
                    }
                }
            }
        }
    }

    private var reader: some View {
        Group {
            Picker("Reader", selection: $readerEdge) {
                Text("Left sheet").tag("left")
                Text("Right sheet").tag("right")
                Text("Floating").tag("floating")
            }.pickerStyle(.segmented).onChange(of: readerEdge) {
                NotificationCenter.default.post(name: .readerEdgeChanged, object: nil)
            }
            behaviour($readerBehaviour)
            Toggle("Keep documents I read aloud in History", isOn: $keepReadings)
            Picker("Read aloud", selection: $speechMode) {
                ForEach(ReadingMode.allCases,id:\.rawValue) { Text($0.title).tag($0.rawValue) }
            }.id(transformationBook)
            if speechMode != "direct" {
                Text("Read sends the selected words or document to Claude. The original stays in Reader.").font(.caption).foregroundStyle(.secondary)
            }
            PresetSettings(prefs:prefs,keys:prefs.keys,reading:true)
            SpeechDestination(localVoice:$voice)
            HStack {
                Text("Speed")
                Slider(value: $speed, in: 0.5...2.5, step: 0.05)
                Text(String(format: "%.2f×", speed)).monospacedDigit()
            }
        }
    }

    private var context: some View {
        Group {
            Toggle("Remember new copies this session", isOn: SwiftUI.Binding(
                get: { prefs.tracking }, set: { prefs.remember($0) }))
            HStack {
                Text("Minimum characters")
                Slider(value: SwiftUI.Binding(get: { Double(clipboardMinimum) },
                    set: { clipboardMinimum = Int($0) }), in: 0...500, step: 1)
                Text("\(clipboardMinimum)").monospacedDigit().frame(width: 38)
            }
            TextField("Skip apps", text: $prefs.exclusions, prompt: Text("Bundle IDs, separated by commas"))
                .textFieldStyle(.roundedBorder)
            Text("Uses the frontmost app when checking new copies. Use Clipboard still works manually.")
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Button("Edit Liminal widgets…") { prefs.run(.widgets) }
                Button("Reload widgets") { prefs.run(.reload) }
            }.disabled(prefs.active)
        }
    }
}


private struct RewriteSettings: View {
    @AppStorage("rewriteAdaptive") private var adaptive = "default"
    @AppStorage("rewriteBudget") private var budget = "default"
    @AppStorage("rewriteTokens") private var tokens = 4096
    @AppStorage("rewriteModel") private var model = ""
    @AppStorage("liveRewrite") private var live = false
    @AppStorage("rewriteAtEnd") private var atEnd = false
    private let mode = "dictation"
    @AppStorage("fieldTransformation") private var field = "dictation"
    @AppStorage(TakePresets.key) private var book = Data()
    @State private var defaults = [String: RewritePrompt]()
    @State private var drafts = [String: RewritePrompt]()
    @State private var failure = ""

    private func editor(_ title: String, _ path: WritableKeyPath<RewritePrompt, String>, height: CGFloat) -> some View {
        let key = mode
        return VStack(alignment: .leading, spacing: 5) {
            Text(title).font(.headline)
            TextEditor(text: SwiftUI.Binding(
                get: { drafts[key]?[keyPath:path] ?? "" },
                set: { value in
                    guard var draft = drafts[key] else { return }
                    draft[keyPath:path] = value
                    drafts[key] = draft
                    guard draft.valid, let data = try? JSONEncoder().encode(draft) else { return }
                    if draft == defaults[key] { UserDefaults.standard.removeObject(forKey: RewritePrompt.key(key)) }
                    else { UserDefaults.standard.set(data, forKey: RewritePrompt.key(key)) }
                }))
                .font(.system(size: 13)).frame(height: height).padding(5)
                .background(.background, in: RoundedRectangle(cornerRadius: 5))
                .overlay(RoundedRectangle(cornerRadius: 5).stroke(.secondary.opacity(0.25)))
                .id(key + title)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Claude model")
                TextField("Model ID",text:$model,prompt:Text(ProcessInfo.processInfo.environment["KKS_REWRITE_MODEL"] ?? "haiku"))
                    .textFieldStyle(.roundedBorder)
                Menu("Choose") {
                    Button("Default") { model = "" }
                    ForEach(TransformationSettings.models,id:\.self) { name in
                        Button(name.capitalized) { model = name }
                    }
                }.fixedSize()
            }
            HStack {
                Picker("Adaptive thinking",selection:$adaptive) {
                    Text("Default").tag("default")
                    Text("On").tag("on")
                    Text("Off").tag("off")
                }
                Picker("Thinking tokens",selection:$budget) {
                    Text("Default").tag("default")
                    Text("Off").tag("off")
                    Text("Limit").tag("custom")
                }
                if budget == "custom" {
                    TextField("Tokens",value:$tokens,format:.number.grouping(.never))
                        .textFieldStyle(.roundedBorder).frame(width:76)
                        .onChange(of:tokens) { _, limit in if limit < 1 { tokens = 1 } }
                }
            }
            Text("Applies to the next transformation. Default inherits Claude settings. Model support varies. Override the model for one dictation in its ••• menu.").font(.caption).foregroundStyle(.secondary)
            TransformationLibrary()
            Divider()
            Toggle("Preview Claude rewrites in Field mode", isOn: $live)
            if live {
                Picker("Send text", selection: $atEnd) {
                    Text("As I speak").tag(false)
                    Text("Only at stop").tag(true)
                }.pickerStyle(.segmented)
                Text(atEnd ? "Sends the finished transcript to Claude." : "Sends drafts to Claude as you speak and reconciles changes at stop.").font(.caption)
                Text("The rewrite stays in the preview until you choose it. Background history and Mac audio are excluded.").font(.caption).foregroundStyle(.secondary)
            }
            Picker("Field operation",selection:$field) {
                Text("Field cleanup").tag("dictation")
                ForEach(TakePresets.rules,id:\.key) { Text($0.name).tag($0.key) }
            }.id(book)
            if field == "dictation", let draft = drafts[mode] {
                DisclosureGroup("Field cleanup · full override") {
                editor("System prompt", \.system, height: 165)
                editor("Task before the source (optional)", \.task, height: 62)
                editor("Additional instructions (optional)", \.additions, height: 52)
                Text("Numbered <b> blocks arrive separately. Return <p from=\"2\">…</p> for new wording, <p from=\"2 5\">…</p> for combined sources, or <p from=\"2\"/> to keep the original.")
                    .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                HStack {
                    if !draft.valid {
                        Text("Unsaved. Use a nonempty system prompt up to 32 KiB and 16 KiB total for the task and additions.").foregroundStyle(.orange)
                    } else {
                        Text(draft == defaults[mode] ? "Built-in" : "Saved for the next rewrite").foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("Restore default") {
                        UserDefaults.standard.removeObject(forKey: RewritePrompt.key(mode))
                        drafts[mode] = defaults[mode]
                    }.disabled(draft == defaults[mode])
                }.font(.caption)
                }
            } else if !failure.isEmpty { Text(failure) }
        }.task {
            guard defaults.isEmpty else { return }
            do {
                let builtIn = try await Task.detached {
                    let data = try Helper.collect("kks-reader", arguments: ["desktop-prompts"], limit: 65536)
                    return try JSONDecoder().decode([String: RewritePrompt].self, from: data)
                }.value
                defaults = builtIn
                for (key, value) in builtIn { drafts[key] = (try? RewritePrompt.saved(key)) ?? value }
            } catch { failure = "Couldn’t load the built-in prompts." }
        }
    }
}
