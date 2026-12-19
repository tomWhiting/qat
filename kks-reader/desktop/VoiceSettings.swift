import SwiftUI

extension Notification.Name { static let speakerSelectionChanged = Notification.Name("KKS.speakerSelectionChanged") }

struct VoiceDelivery: Decodable, Sendable {
    struct Snapshot: Decodable, Sendable {
        let reader, model: String
        let channels: [Channel]
    }
    struct Channel: Decodable, Sendable {
        struct Source: Decodable, Sendable { let name: String; let enabled: Bool }
        var group:String {
            switch channel {
            case "text","words","cleaned","activity","turns": "Words & timing"
            case "speakers","diarization","voice_tracks","recognition": "Speakers"
            case "pitch","prosody","rhythm","energy","rate": "Delivery"
            case "mood","emotions","sounds","annotations","scores": "Expression & sounds"
            default: "Other signals"
            }
        }
        let channel: String
        let unavailable: String?
        let readers: [Source]?
    }
    let info: Snapshot?
    let confirmed: [String]?
    let reason: String?

    static let tracking:Set<String> = ["turns","diarization","speakers","voice_tracks"]
    static func selection(_ stored: String?) -> Set<String> {
        let defaults = "text activity words pitch prosody rhythm turns energy rate scores sounds mood annotations emotions diarization speakers voice_tracks cleaned values combinations"
        let input = stored ?? ProcessInfo.processInfo.environment["KKS_VOICE_CHANNELS"] ?? defaults
        return Set(input.split { $0.isWhitespace || $0 == "," }.map(String.init)).union(["text"]).subtracting(["recognition"])
    }
}

struct VoiceDeliverySettings: View {
    @ObservedObject var prefs: Preferences
    @State private var wanted = Set<String>()
    @State private var loading = false
    @State private var requested: VoiceModels.Signal?

    private func reload() {
        guard !loading, !prefs.active else { return }
        let remote = prefs.remote
        loading = true
        let cached = prefs.delivery != nil
        prefs.channelsMessage = cached ? "Refreshing last known signals…" : "Checking the listener…"
        Task {
            defer { loading = false }
            for attempt in 0..<3 {
                guard remote == prefs.remote, !prefs.active else { return }
                do {
                    let data = try await Task.detached {
                        try Helper.collect("kks-recent",arguments:["--voice-capabilities",remote ? "remote" : "local"],limit:262144)
                    }.value
                    guard remote == prefs.remote, !prefs.active else { return }
                    prefs.delivery = try JSONDecoder().decode(VoiceDelivery.self,from:data)
                } catch {
                    guard !prefs.active, remote == prefs.remote else { return }
                    if attempt == 2 {
                        prefs.channelsMessage = cached ? "Refresh failed. Showing last known signals." : "Can’t reach the listener. Check Mic & service and try again."
                        return
                    }
                    prefs.channelsMessage = "Listener unavailable · retrying…"
                    try? await Task.sleep(for:.milliseconds(450 * (attempt+1)))
                    continue
                }
                prefs.channelsMessage = ""
                return
            }
        }
    }

    private func apply() {
        let names = wanted.union(["text"]).subtracting(["recognition"]).sorted().joined(separator:" ")
        UserDefaults.standard.set(names,forKey:prefs.channelKey)
        prefs.channelsMessage = "Saved for the next take."
        if prefs.active, prefs.delivery?.info != nil, let subscribe = prefs.subscribe {
            do {
                try subscribe(names)
                prefs.updatingChannels = true
                prefs.channelsMessage = "Waiting for confirmation…"
            } catch { prefs.channelsMessage = error.localizedDescription }
        }
    }

    var body: some View {
        VStack(alignment:.leading,spacing:10) {
            HStack {
                Text(prefs.remote ? "Rocket Fish · transcription" : "This Mac · transcription").bold()
                Spacer()
                Button(loading ? "Checking…" : "Discover signals",action:reload)
                    .disabled(prefs.active || loading || prefs.busy)
            }
            if !prefs.health.isEmpty { Text("Last check · " + prefs.health).font(.caption) }
            Text("Voice tracks start anonymously. Label them in Voice timeline → Speakers. Cleaned is a separate text suggestion from the listener. Choose Speech detection to tune the microphone.")
                .font(.caption).foregroundStyle(.secondary)
            if let delivery = prefs.delivery {
                if let info = delivery.info {
                    Text(info.model + " · " + info.reader + " at discovery").font(.callout)
                    HStack {
                        Button("Text only") { wanted = ["text"] }
                        Button("Text & timing") { wanted = ["text","words","activity"] }
                        Button("All available") {
                            wanted = Set(info.channels.filter { $0.unavailable == nil && $0.channel != "recognition" }.map(\.channel)).union(["text"])
                        }
                        Spacer()
                        Button(prefs.active ? "Apply to take" : "Save selection", action:apply)
                            .disabled(prefs.updatingChannels)
                    }
                    ForEach(["Words & timing","Speakers","Delivery","Expression & sounds","Other signals"],id:\.self) { title in
                        let channels = info.channels.filter { $0.group == title }
                        if !channels.isEmpty {
                            Text(title).font(.headline).padding(.top,5)
                            ForEach(channels,id:\.channel) { signal in
                                row(signal, confirmed:delivery.confirmed)
                            }
                        }
                    }
                } else {
                    Text(prefs.active ? "Using the listener’s compatible delivery mode." : "This listener does not advertise signals. Normal transcription remains available.")
                }
                if let names = delivery.confirmed, prefs.active {
                    Text("Receiving · " + names.joined(separator:", ")).font(.caption).textSelection(.enabled)
                }
            }
            if !prefs.channelsMessage.isEmpty { Text(prefs.channelsMessage).font(.callout).textSelection(.enabled) }
            if !prefs.fixedService, let readers = prefs.models?.signals, !readers.isEmpty {
                DisclosureGroup("Service readers · shared by all clients") {
                    ForEach(readers,id:\.name) { source in
                        HStack {
                            Text(source.name)
                            Text(source.kind ?? "").foregroundStyle(.secondary)
                            Spacer()
                            Button(source.enabled ? "Disable…" : "Enable…") { requested = source }
                                .disabled(prefs.active || prefs.busy)
                        }
                    }
                    Text(prefs.status).font(.caption)
                }
            }
        }
        .onAppear {
            wanted = VoiceDelivery.selection(UserDefaults.standard.string(forKey:prefs.channelKey))
            if prefs.delivery == nil { reload() }
        }
        .onReceive(NotificationCenter.default.publisher(for:.speakerSelectionChanged)) { _ in
            let enabled = VoiceDelivery.selection(UserDefaults.standard.string(forKey:prefs.channelKey))
            wanted.subtract(VoiceDelivery.tracking)
            wanted.formUnion(enabled.intersection(VoiceDelivery.tracking))
        }
        .confirmationDialog("Change the shared transcription service?",isPresented:SwiftUI.Binding(
            get:{requested != nil},set:{ if !$0 { requested=nil } }), titleVisibility:.visible, presenting:requested) { signal in
            Button((signal.enabled ? "Disable " : "Enable ") + signal.name) { prefs.refresh(signal:signal) }
            Button("Cancel",role:.cancel) {}
        } message: { _ in
            Text("This affects everyone on " + (prefs.remote ? "Rocket Fish." : "this Mac’s listener."))
        }
    }

    private func row(_ signal: VoiceDelivery.Channel,confirmed:[String]?) -> some View {
        let name = signal.channel
        let fixed = name == "recognition" || name == "text"
        let active = confirmed?.contains(name) == true
        return HStack(alignment:.firstTextBaseline) {
            Toggle(name.replacingOccurrences(of:"_",with:" ").capitalized,isOn:SwiftUI.Binding(
                get:{ name == "recognition" ? active : signal.unavailable == nil && wanted.contains(name) },
                set:{ if $0 { wanted.insert(name) } else { wanted.remove(name) } }))
                .disabled(fixed || signal.unavailable != nil)
            Spacer()
            if name == "recognition" && !active && (prefs.remote || signal.unavailable == nil || signal.unavailable?.contains("reference") == true) {
                Text(prefs.remote ? "Anonymous tracks on Rocket Fish" : "Remember a clip in Speakers for local matching").font(.caption).foregroundStyle(.secondary)
            } else if let reason = signal.unavailable {
                Text(name == "cleaned" && reason.contains("reference") ? "Listener declined cleanup. No voice clip is needed for the app’s Rewrite." : reason).font(.caption).foregroundStyle(.secondary)
            }
            else if let readers = signal.readers, !readers.isEmpty {
                Text(readers.map { $0.name + ($0.enabled ? "" : " (off)") }.joined(separator:", ")).font(.caption).foregroundStyle(.secondary)
            }
            if active && prefs.active { Image(systemName:"checkmark.circle.fill").foregroundStyle(.green).accessibilityLabel("Receiving") }
        }
    }
}

struct SpeechDestination: View {
    @SwiftUI.Binding var localVoice: String
    @AppStorage("voicecoreSpeech") private var useService = false
    @AppStorage("mouthPort") private var port = ProcessInfo.processInfo.environment["KKS_MOUTH_PORT"] ?? "8098"
    @AppStorage("mouthStyle") private var style = ""
    private struct Roster: Decodable, Sendable {
        let live, runtime: String
        let loading, refused: String?
        let models, voices: [String]
    }
    @State private var profiles = [MouthProfile]()
    @State private var candidate:MouthProfile?
    @State private var roster: Roster?
    @State private var loading = false
    @State private var error = ""

    var body: some View {
        Picker("Speech engine", selection:$useService) {
            Text("Local Kokoro").tag(false)
            Text("Voicecore Mouth").tag(true)
        }.pickerStyle(.segmented)
        if !useService {
            TextField("Kokoro voice or blend",text:$localVoice).textFieldStyle(.roundedBorder)
        } else {
            Text("Sends spoken text to the configured loopback service or tunnel. A tunnel can send it to another machine. This is separate from transcription. Changes apply to new readings.")
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Text("127.0.0.1")
                TextField("Port",text:$port).frame(width:75).disabled(loading).onChange(of:port) { _,_ in roster=nil; profiles=[]; candidate=nil; error="" }
                Button(loading ? "Checking…" : "Discover voices",action:{ discover() }).disabled(loading)
            }
            if let roster {
                Text(roster.live + " · " + roster.runtime).bold()
                Text("Published · " + roster.models.joined(separator:", ")).font(.caption)
                if let loading = roster.loading { Text("Loading " + loading) }
                if let refused = roster.refused { Text(refused).foregroundStyle(.orange) }
                if !profiles.isEmpty {
                    Menu("Replace shared speech model…") {
                        ForEach(profiles) { profile in Button(profile.id) { candidate = profile } }
                    }.disabled(loading || roster.loading != nil)
                    .confirmationDialog("Replace all published voices?",isPresented:SwiftUI.Binding(
                        get:{candidate != nil}, set:{ if !$0 { candidate = nil } }),titleVisibility:.visible,presenting:candidate) { profile in
                        Button("Load " + profile.id,role:.destructive) { discover(switchTo:profile) }
                        Button("Cancel",role:.cancel) {}
                    } message: { profile in
                        Text("This replaces every speech model on port \(profile.port) for everyone using it.")
                    }
                }
                Menu("Choose voice") {
                    Button("Service default") { style = "" }
                    ForEach(roster.voices,id:\.self) { voice in Button(voice) { style = voice } }
                }
            }
            if !error.isEmpty { Text(error).foregroundStyle(.orange) }
            TextField("Service default or voice blend",text:$style).textFieldStyle(.roundedBorder)
            Text("The first voice selects the model. Blend voices from the same model, e.g. af_aoede.8+af_heart.2.").font(.caption)
        }
    }

    private func discover(switchTo profile:MouthProfile? = nil) {
        guard let number=UInt16(port),number>0 else { error="Enter a port from 1 to 65535."; return }
        guard !loading, profile == nil || profile?.port == number else { return }
        loading = true
        let address = port
        error = ""
        roster = nil
        Task {
            defer { loading = false }
            do {
                if let profile {
                    do { try await profile.activate() }
                    catch { self.error = error.localizedDescription }
                }
                let data = try await Task.detached {
                    try Helper.collect("kks-voice-reader",arguments:["mouth-voices",address],limit:2097152)
                }.value
                guard address == port else { return }
                roster = try JSONDecoder().decode(Roster.self,from:data)
                if let profile, self.error.isEmpty, roster?.live == profile.id { style = "" }
                do { profiles = try MouthProfile.configured(address) }
                catch { profiles = []; self.error = error.localizedDescription }
            } catch {
                if port == address { self.error = "Voicecore Mouth unavailable. Check the speech port and its tunnel." }
            }
        }
    }
}

struct ModelCatalogue: View {
    @ObservedObject var prefs:Preferences
    let visible:Bool
    @State private var query = ""
    @State private var expanded = false
    @StateObject private var transfers = ListenerDownloads()
    var body:some View {
        let published = prefs.catalogue ?? []
        let ids = Set(published.map(\.id))
        let extra = transfers.items.values.filter { !ids.contains($0.id) }.sorted { $0.id < $1.id }
        let entries = published + extra.map {
            VoiceModels.Artifact(id:$0.id,title:$0.title,family:"Download",artifact_bytes:$0.total_bytes,fetchable:true)
        }
        let service = prefs.models
        DisclosureGroup("Model catalogue · \(entries.count) entries · \(service?.words.count ?? 0) transcription choices",isExpanded:$expanded) {
            VStack(alignment:.leading, spacing:8) {
                Text("Install on " + (prefs.remote ? "Rocket Fish" : "this Mac") + ". Select a configured reader and choose Apply separately.").font(.caption)
                HStack {
                    Text(transfers.status).font(.caption)
                    Spacer()
                    Button("Refresh downloads") { refresh() }.disabled(transfers.posting)
                }
                if let job = transfers.active {
                    Text(job.title + " · " + job.state).font(.callout)
                    TransferProgress(item:job)
                }
                TextField("Find a model, family or reader",text:$query)
                ForEach(entries) { entry in
                    let readers = service?.readers(for:entry) ?? []
                    let names = readers.map(\.id)
                    if query.isEmpty || ([entry.id,entry.title,entry.family]+names).contains(where: { $0.localizedCaseInsensitiveContains(query) }) {
                        Divider()
                        HStack {
                            Text(entry.title).bold().textSelection(.enabled)
                            Spacer()
                            if let size = entry.artifact_bytes {
                                Text(ByteCountFormatter.string(fromByteCount:size,countStyle:.file)).monospacedDigit()
                            }
                        }
                        Text(entry.family+" · "+entry.id).font(.caption).foregroundStyle(.secondary)
                        if let item = transfers.items[entry.id] {
                            HStack {
                                Text(item.state.capitalized)
                                if let error = item.error { Text(error).foregroundStyle(.secondary).textSelection(.enabled) }
                                Spacer()
                                if ["absent","present","failed"].contains(item.state) {
                                    Button(item.state == "present" ? "Verify" : item.state == "failed" ? "Retry" : "Download") {
                                        refresh(item.id)
                                    }.disabled(!transfers.canStart)
                                }
                            }.font(.callout)
                        }
                        if readers.isEmpty {
                            Text(service?.details == nil ? "Listener mapping unavailable" : "No matching configured reader").font(.caption)
                        }
                        ForEach(readers,id:\.id) { reader in
                            HStack {
                                Text(reader.id+" · "+(reader.runtime ?? "Runtime unknown"))
                                Spacer()
                                if service?.live == reader.id { Text("Live").foregroundStyle(.teal) }
                                else if service?.words.contains(reader.id) == true {
                                    Button(prefs.selected == reader.id ? "Selected" : "Select") { prefs.selected = reader.id }
                                        .disabled(prefs.busy || prefs.fixedService)
                                } else { Text("Signal reader") }
                            }.font(.callout)
                        }
                    }
                }
            }
        }
        .onChange(of:expanded && visible,initial:true) { _,active in
            if active { refresh() } else { transfers.stop() }
        }
        .onDisappear { transfers.stop() }
        if !prefs.catalogueMessage.isEmpty { Text(prefs.catalogueMessage).font(.caption) }
    }
    private func refresh(_ id:String? = nil) {
        let remote = prefs.remote
        transfers.start(remote:remote, install:id) { [weak prefs] in
            guard let prefs, prefs.remote == remote, !prefs.busy else { return }
            prefs.refresh(preserveChoice:true)
        }
    }
}
