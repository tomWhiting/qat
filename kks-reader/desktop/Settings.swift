import AppKit
import AVFoundation
import SwiftUI

@MainActor
final class Preferences: ObservableObject {
    let keys: HotKeys
    @Published var remote = false
    @Published var copyFallback = false
    @Published var tracking = false
    @Published var active = false
    @Published var busy = false
    @Published var models: VoiceModels?
    @Published var selected = ""
    @Published var status = ""
    @Published var message = ""
    @Published var trusted = false
    @Published var exclusions = (UserDefaults.standard.stringArray(forKey: "excludedClipboardApps") ?? []).joined(separator: ", ") {
        didSet {
            let names = exclusions.split(separator: ",").map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
            UserDefaults.standard.set(names, forKey: "excludedClipboardApps")
        }
    }
    @Published var stream = !UserDefaults.standard.bool(forKey: "insertWhenFinished") {
        didSet { UserDefaults.standard.set(!stream, forKey: "insertWhenFinished") }
    }
    @Published var mouse = UserDefaults.standard.bool(forKey: "followMouse") {
        didSet { UserDefaults.standard.set(mouse, forKey: "followMouse") }
    }
    @Published var small = UserDefaults.standard.bool(forKey: "smallChip") {
        didSet { UserDefaults.standard.set(small, forKey: "smallChip") }
    }
    enum Command { case record(Binding, Bool), clear(Binding), reset(Binding), vocabulary, access, reveal, widgets, reload }
    var run: (Command) -> Void = { _ in }
    var remember: (Bool) -> Void = { _ in }
    private var request: Task<Void, Never>?
    private var generation = UUID()
    init(_ keys: HotKeys) { self.keys = keys }

    func cancel() {
        generation = UUID()
        request?.cancel()
        request = nil
        busy = false
    }

    func refresh(apply: Bool = false) {
        guard !apply || (!active && !busy && models?.words.contains(selected) == true) else { return }
        cancel()
        let token = generation
        let route = remote
        let change = apply ? selected : nil
        if !apply { models = nil; selected = "" }
        busy = true
        status = apply ? "Requesting \(selected)…" : "Reading listener…"
        request = Task { [weak self] in
            do {
                var reply = try await VoiceModels.request(remote: route, select: change)
                for attempt in 0...60 {
                    guard let self, self.generation == token, self.remote == route else { return }
                    self.models = reply
                    if reply.loading == nil {
                        self.selected = reply.live
                        self.status = "Live · " + reply.live + (reply.runtime.map { " · " + $0 } ?? "")
                        if let change, reply.live != change {
                            self.status += " · " + (reply.refused ?? "Switch did not take effect")
                        }
                        self.busy = false
                        return
                    }
                    guard attempt < 60 else { throw WorkspaceError("Still loading. Refresh to check.") }
                    self.status = "Loading " + (reply.loading ?? "") + " · Live " + reply.live
                    try await Task.sleep(for: .milliseconds(750))
                    try Task.checkCancellation()
                    reply = try await VoiceModels.request(remote: route)
                }
            } catch {
                guard let self, self.generation == token else { return }
                self.status = error.localizedDescription
                self.busy = false
                self.models = nil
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
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 780, height: 650),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
        super.init()
        window.title = "KKS Dictate · Settings"
        window.isReleasedWhenClosed = false
        let host = NSHostingView(rootView: SettingsPage(prefs: prefs))
        host.sizingOptions = []
        window.contentView = host
        window.contentMinSize = NSSize(width: 685, height: 410)
        window.center()
        window.setFrameAutosaveName("KKSSettings")
        window.delegate = self
    }
    func show() {
        prefs.message = ""
        if !prefs.busy { prefs.refresh() }
        NSApp.activate()
        window.makeKeyAndOrderFront(nil)
    }
    func windowDidBecomeKey(_ notification: Notification) { prefs.trusted = AXIsProcessTrusted() }
    func windowWillClose(_ notification: Notification) { prefs.cancel() }
}

private enum SectionID: String, CaseIterable {
    case dictation = "Dictation", chip = "Indicator", shortcuts = "Shortcuts", reader = "Reader", context = "Workspace"
    var symbol: String {
        switch self {
        case .dictation: "waveform"
        case .chip: "cursorarrow.motionlines"
        case .shortcuts: "keyboard"
        case .reader: "text.book.closed"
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
    @AppStorage("speakerReferences") private var speakerReferences = ""
    @AppStorage("voiceInput") private var voiceInput = ""
    @State private var inputs: [String] = []
    @AppStorage("voiceMinutes") private var voiceMinutes = 15
    @AppStorage("readerEdge") private var readerEdge = "right"
    @AppStorage("keepReadings") private var keepReadings = true
    @AppStorage("speechMode") private var speechMode = "direct"
    @State private var section = SectionID.dictation

    var body: some View {
        ScrollViewReader { scroll in
            HStack(spacing: 0) {
                VStack(alignment: .leading, spacing: 5) {
                    Label("KKS Dictate", systemImage: "mic.fill").font(.headline).padding(.bottom, 14)
                    ForEach(SectionID.allCases, id: \.self) { id in
                        Button {
                            section = id
                            scroll.scrollTo(id, anchor: .top)
                        } label: {
                            Label(id.rawValue, systemImage: id.symbol)
                                .frame(maxWidth: .infinity, alignment: .leading).padding(8)
                                .contentShape(Rectangle())
                                .background(section == id ? Color.accentColor.opacity(0.15) : .clear,
                                            in: RoundedRectangle(cornerRadius: 7))
                        }.buttonStyle(.plain)
                    }
                    Spacer()
                    if prefs.active { Text("Finish dictation to edit").foregroundStyle(.secondary).font(.caption) }
                    if !prefs.message.isEmpty { Text(prefs.message).font(.callout).fixedSize(horizontal: false, vertical: true) }
                }.padding(14).frame(width: 162).background(.bar)
                Divider()
                ScrollView {
                    VStack(alignment: .leading, spacing: 23) {
                        group(.dictation) { dictation }
                        group(.chip) { indicator }
                        group(.shortcuts) { shortcuts }
                        group(.reader) { reader }
                        group(.context) { context }
                    }.padding(22).disabled(prefs.active)
                }.background(Color(nsColor: .windowBackgroundColor))
                .onAppear { scroll.scrollTo(SectionID.dictation, anchor: .top) }
            }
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

    private var dictation: some View {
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
            Picker("Transcription service", selection: $prefs.remote) {
                Text("This Mac").tag(false)
                Text("Rocket Fish").tag(true)
            }.pickerStyle(.segmented).onChange(of: prefs.remote) { _, _ in prefs.refresh() }
            HStack {
                Picker("Model", selection: $prefs.selected) {
                    if prefs.selected.isEmpty { Text("Select model").tag("") }
                    ForEach(prefs.models?.words ?? [], id: \.self) { Text($0).tag($0) }
                }.disabled(prefs.busy || prefs.models == nil)
                Button("Apply") { prefs.refresh(apply: true) }
                    .disabled(prefs.busy || prefs.selected.isEmpty || prefs.models?.live == prefs.selected)
                Button { prefs.refresh() } label: { Image(systemName: "arrow.clockwise") }
                    .help("Refresh models").disabled(prefs.busy)
            }
            Text(prefs.status).font(.callout).textSelection(.enabled)
            Text("Apply changes the model for everyone on this listener.").foregroundStyle(.secondary).font(.caption)
            Divider()
            if !prefs.remote {
                HStack {
                    Text("Speaker names")
                    Spacer()
                    if !speakerReferences.isEmpty {
                        Text(URL(fileURLWithPath: speakerReferences).lastPathComponent).lineLimit(1)
                        Button("Remove") { speakerReferences = "" }
                    } else {
                        Button("Choose consented references…") {
                            let panel = NSOpenPanel()
                            panel.message = "Pick a list of consented voices. The linked WAVs will be sent to the local listener for each item."
                            panel.canChooseDirectories = false
                            if panel.runModal() == .OK, let url = panel.url { speakerReferences = url.path }
                        }
                    }
                }
            }
            Stepper("Background history · \(voiceMinutes) min", value: $voiceMinutes, in: 1...60)
            Text("Choose microphone or Mac playback from the mic menu. Both send audio to the selected service and keep recent sound in memory here. Playback requires Screen & System Audio Recording access. Stops at sleep or one hour.").font(.caption).foregroundStyle(.secondary)
            Toggle("Stream into field", isOn: $prefs.stream)
            if prefs.stream {
                Toggle("Wait for Stop in terminals and other fields without editing support", isOn: $terminalAtStop)
            }
            Toggle("Copy when insertion is unavailable this session", isOn: $prefs.copyFallback)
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
            Text("Choose a shortcut to record it. For a chord, press the second shortcut within 1.4 seconds of the first.").font(.caption).foregroundStyle(.secondary)
            ForEach(["Dictation","Workspace","Reader","Capture"], id: \.self) { title in
                let items = Binding.allCases.filter { $0.group == title && (filter.isEmpty || $0.name.localizedCaseInsensitiveContains(filter)) }
                if !items.isEmpty {
                    Text(title).font(.headline).foregroundStyle(.secondary).padding(.top, 6)
                    ForEach(items, id: \.self) { key in
                        HStack(spacing: 8) {
                            Text(key.name).fixedSize(horizontal: false, vertical: true).help(key.name)
                            Spacer()
                            Button(prefs.keys.display(key) ?? (prefs.keys.desired(key) == nil ? "Record" : "Unavailable")) {
                                prefs.run(.record(key, false))
                            }.frame(minWidth: 86)
                            Button("Chord") { prefs.run(.record(key, true)) }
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
            Toggle("Keep documents I read aloud in History", isOn: $keepReadings)
            Picker("Read aloud", selection: $speechMode) {
                Text("Local · as written").tag("direct")
                Text("Claude · rewrite for speech").tag("full")
                Text("Claude · abridged").tag("summary")
                Text("Claude · key points").tag("key-points")
            }
            if speechMode != "direct" {
                Text("Read sends the selected words or document to Claude. The original stays in Reader.").font(.caption).foregroundStyle(.secondary)
            }
            TextField("Kokoro voice or blend", text: $voice).textFieldStyle(.roundedBorder)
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
            }
        }
    }
}
