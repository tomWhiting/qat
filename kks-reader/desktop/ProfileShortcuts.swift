import SwiftUI

// Only the recipe crosses sessions. Never persist a live cursor, result or prompt history here.
struct PresetStep: Codable, Identifiable, Equatable {
    var id = UUID()
    var key:String
    var timing:Frequency
    var placement:TakePlacement
    var paragraphs = 1
    var guidance = ""
    var enabled = true

    init(key:String,timing:Frequency,placement:TakePlacement) {
        self.key = key
        self.timing = timing
        self.placement = placement
    }
    init(_ pass:TakePass) {
        key = pass.rule.key
        timing = pass.suspended ?? pass.rule.when
        placement = pass.placement
        paragraphs = pass.paragraphCount ?? 1
        enabled = pass.suspended == nil && timing != .off
        if timing == .off { timing = .whole }
    }
    func resolve(_ rules:[TakeRule]) -> TakePass? {
        var rule:TakeRule
        if key.isEmpty {
            guard !guidance.trimmingCharacters(in:.whitespacesAndNewlines).isEmpty else { return nil }
            rule = TakeRule(name:"Custom",system:guidance)
        } else {
            guard let source = rules.first(where:{ $0.key == key }) else { return nil }
            rule = source
            rule.instruction = assemble([source.instruction,guidance])
        }
        rule.when = timing
        return TakePass(rule:rule,placement:placement,paragraphCount:paragraphs)
    }
}

extension ShortcutProfile {
    @MainActor func resolvedSteps() -> [TakePass]? {
        guard kind == .draft else { return [] }
        if let steps {
            let rules = TakePresets.rules
            let active = steps.filter(\.enabled)
            let resolved = active.compactMap { $0.resolve(rules) }
            return resolved.count == active.count ? resolved : nil
        }
        if !arrangement.isEmpty { return TakePresets.sequence(named:arrangement) }
        if let passes = TakePresets.sequence { return passes }
        return [false,true].compactMap { append in
            let rule = TakePresets.preferred(append:append)
            return rule.when == .off ? nil : TakePass(rule:rule,placement:append ? .after : .rewrite)
        }
    }
}

struct ShortcutList: View {
    @ObservedObject var prefs: Preferences
    @ObservedObject var keys: HotKeys
    @SwiftUI.Binding var filter: String
    let editPresets: (Bool) -> Void
    @State private var category = "Dictation"

    private var searching: Bool { !filter.trimmingCharacters(in:.whitespacesAndNewlines).isEmpty }
    private func match(_ text:String) -> Bool {
        filter.split(whereSeparator:\.isWhitespace).allSatisfy { text.localizedCaseInsensitiveContains(String($0)) }
    }

    private static let groups: [(String, String, [Binding])] = [
        ("Dictation","Recording", [.startOnly,.finish,.pauseOnly,.resumeOnly,.finishInsert]),
        ("Dictation","Combined shortcuts", [.gesture,.dictate,.pauseTake,.toggleTake,.streaming]),
        ("Dictation","Start in a specific mode", Binding.starts + [.dictateRaw]),
        ("Dictation","Draft and insertion", [.insertOnly,.cancelInsert,.disableEdits,.insertNow,.keep,.showTake,.hideTake]),
        ("Dictation","History", [.drafts,.copyLast,.copyOriginal,.timeline]),
        ("Reader","Playback", [.read,.readClipboard,.playOnly,.pauseReader,.resumeReader,.stop,.back,.forward]),
        ("Reader","View", [.showReader,.hideReader,.switchReading,.follow,.copyReader,.pin]),
        ("Reader","Combined shortcuts", [.reader,.play]),
        ("Workspace","Panels", [.showWorkspace,.hideWorkspace,.workspace,.history,.notes,.addNote]),
        ("Capture","Background transcription", [.startMic,.stopMic,.startMac,.stopMac,.rolling,.macAudio]),
        ("Capture","Save context", [.screenshot,.recording,.remember,.addSelection,.useClipboard,.lastDraft])
    ]
    static var listed:[Binding] { groups.flatMap { $0.2 } }

    var body:some View {
        VStack(alignment:.leading,spacing:12) {
            TextField("Find any action, preset or shortcut",text:$filter)
                .textFieldStyle(.roundedBorder)
                .overlay(alignment:.trailing) {
                    if !filter.isEmpty {
                        Button { filter = "" } label: { Image(systemName:"xmark.circle.fill") }
                            .buttonStyle(.plain).padding(.trailing,5).accessibilityLabel("Clear search")
                    }
                }
            if !searching {
                Picker("Category",selection:$category) {
                    ForEach(["Dictation","Presets","Reader","Workspace","Capture"],id:\.self) { Text($0) }
                }.pickerStyle(.segmented).labelsHidden()
            }
            Text(searching ? "Matching across all categories" : "Click a shortcut to record up to four strokes. Pause 1.4 seconds to save.")
                .font(.caption).foregroundStyle(.secondary)
            if !searching && category == "Dictation" {
                Text("Use one key in different contexts. For example, bind the same key to Pause and Resume.").font(.caption).foregroundStyle(.secondary)
                if let label = keys.display(.dictate) {
                    Text("Dictate / Finish / Insert uses \(label). Record it on a separate action to move it.")
                        .font(.callout)
                }
                if let label = keys.display(.pauseTake) {
                    Text("Pause / Resume uses \(label) for dictation, or Reader when no draft is open and the key is free.").font(.callout)
                }
            }
            if searching || category == "Presets" {
                HStack {
                    Text("Presets").font(.headline)
                    Spacer()
                    Button("Dictation presets…") { editPresets(false) }
                    Button("Reader presets…") { editPresets(true) }
                }.controlSize(.small)
                if keys.profiles.isEmpty && !searching {
                    Text("Create a preset to bind a model, destination and instructions to one shortcut.").foregroundStyle(.secondary)
                }
                ForEach(keys.profiles) { profile in
                    if match("Preset " + profile.title + " " + profile.kind.rawValue + " " + profile.strokes.map(\.label).joined()) {
                        HStack {
                            Text(profile.title)
                            Text(profile.kind.rawValue).font(.caption).foregroundStyle(.secondary)
                            Spacer()
                            PresetBinding(prefs:prefs,keys:keys,profile:profile)
                        }
                    }
                }
            }
            ForEach(Self.groups.indices,id:\.self) { index in
                let group = Self.groups[index]
                if searching || category == group.0 {
                    let rows = group.2.filter { key in
                        match([group.0,group.1,key.name,keys.configured(key) ?? "",scope(key),
                               key == .finish || key == .finishInsert ? "finish" : "",
                               key == .disableEdits ? "model cleanup" : ""].joined(separator:" "))
                    }
                    if !rows.isEmpty {
                        Text(searching ? group.0 + " · " + group.1 : group.1).font(.headline)
                        VStack(spacing:0) {
                            ForEach(rows,id:\.self) { key in
                                if key != rows.first { Divider() }
                                shortcutRow(key)
                            }
                        }.padding(.horizontal,10)
                            .background(.quaternary.opacity(0.45),in:RoundedRectangle(cornerRadius:9))
                    }
                }
            }
            if !searching && category == "Dictation" {
                Toggle("Quick finish on a repeated Dictate key",isOn:SwiftUI.Binding(
                    get:{ keys.quickFinish },set:{ keys.setQuickFinish($0) }))
                Text("Only for double-tap Dictate and presets. A dedicated Stop or Stop and insert shortcut takes priority. Shared prefixes wait for the next stroke.").font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    private func scope(_ key:Binding) -> String {
        if key == .gesture { return "Tap to start, pause or resume. Double-tap within 340 ms to finish and insert. Tap to insert a finished draft." }
        if key == .pauseTake { return "Dictation first · otherwise active Reader playback" }
        let values = key.contexts
        if values.count == Binding.Context.allCases.count { return "" }
        if values.count > 5 { return "During dictation" }
        return values.map(\.rawValue).joined(separator:" · ")
    }

    private func shortcutRow(_ key:Binding) -> some View {
        HStack(spacing:10) {
            VStack(alignment:.leading,spacing:1) {
                Text(key.name).fixedSize(horizontal:false,vertical:true)
                if !scope(key).isEmpty { Text(scope(key)).font(.caption).foregroundStyle(.secondary) }
            }
            Spacer()
            if !keys.assigned(key), keys.configured(key) != nil {
                Text("Unavailable").font(.caption).foregroundStyle(.orange)
            }
            Button(keys.configured(key) ?? "Record") {
                prefs.run(.record(key))
            }.accessibilityLabel("Record " + key.name)
            Button { prefs.run(.clear(key)) } label: { Image(systemName:"xmark.circle") }
                .disabled(keys.desired(key) == nil).help("Clear " + key.name)
            Button { prefs.run(.reset(key)) } label: { Image(systemName:"arrow.counterclockwise") }
                .disabled(key.standard == nil).help("Restore default for " + key.name)
        }.controlSize(.small).padding(.vertical,6)
    }
}

private struct PresetBinding:View {
    let prefs:Preferences
    let keys:HotKeys
    let profile:ShortcutProfile
    var body:some View {
        HStack {
            if keys.unavailable.contains(profile.id) { Text("Unavailable").foregroundStyle(.orange) }
            Button(profile.strokes.isEmpty ? "Record shortcut" : profile.strokes.map(\.label).joined(separator:" › ")) {
                prefs.run(.recordProfile(profile.id))
            }
            Button {
                var copy = profile
                copy.strokes = []
                keys.saveProfile(copy)
            } label: { Image(systemName:"xmark.circle") }.disabled(profile.strokes.isEmpty).help("Clear shortcut")
        }.controlSize(.small)
    }
}

struct PresetSettings:View {
    @ObservedObject var prefs:Preferences
    @ObservedObject var keys:HotKeys
    let reading:Bool
    @State private var editing:UUID?
    @State private var deleting:ShortcutProfile?
    @AppStorage(TakePresets.key) private var library = Data()

    private func add(_ original:ShortcutProfile? = nil) {
        var profile = original ?? ShortcutProfile(kind:reading ? .selection : .draft)
        profile.id = UUID()
        profile.strokes = []
        if original == nil && !reading { profile.steps = [] }
        let base = original.map { $0.title + " copy" } ?? (reading ? "New reading" : "New dictation")
        profile.name = base
        var n = 1
        while keys.profiles.contains(where:{ $0.title == profile.name }) {
            n += 1
            profile.name = base + " \(n)"
        }
        keys.saveProfile(profile)
        editing = profile.id
    }

    private func binding(_ value:ShortcutProfile) -> SwiftUI.Binding<ShortcutProfile> {
        SwiftUI.Binding(get:{ keys.profiles.first(where:{ $0.id == value.id }) ?? value },
                        set:{ keys.saveProfile($0) })
    }

    var body:some View {
        let profiles = keys.profiles.filter { $0.kind.reading == reading }
        VStack(alignment:.leading,spacing:10) {
            HStack {
                Text(reading ? "Reader presets" : "Dictation presets").font(.headline)
                Spacer()
                Button("New preset",systemImage:"plus") { add() }
            }
            if !reading {
                Picker("Default for Start and Dictate",selection:SwiftUI.Binding(get:{ keys.preferred?.id },set:{ keys.setDefault($0) })) {
                    Text("Use settings below").tag(UUID?.none)
                    ForEach(keys.dictationChoices) { profile in Text(profile.title).tag(Optional(profile.id)) }
                }
            }
            ForEach(profiles) { profile in
                HStack {
                    Button {
                        editing = editing == profile.id ? nil : profile.id
                    } label: {
                        Label(profile.title,systemImage:editing == profile.id ? "chevron.down" : "chevron.right")
                            .lineLimit(1)
                    }.buttonStyle(.plain)
                    Spacer()
                    PresetBinding(prefs:prefs,keys:keys,profile:profile)
                    Menu {
                        Button("Duplicate") { add(profile) }
                        Button("Delete…",role:.destructive) { deleting = profile }
                    } label:{ Image(systemName:"ellipsis.circle") }.menuStyle(.borderlessButton).fixedSize()
                }
                if editing == profile.id {
                    PresetEditor(profile:binding(profile)).padding(.leading,12)
                        .id(library)
                }
            }
        }.disabled(prefs.active)
        .confirmationDialog("Delete this preset and its shortcut?",isPresented:SwiftUI.Binding(
            get:{deleting != nil},set:{ if !$0 { deleting = nil } }),presenting:deleting) { profile in
            Button("Delete " + profile.title,role:.destructive) { keys.saveProfile(profile,remove:true) }
        }
    }
}

private struct PresetEditor:View {
    @SwiftUI.Binding var profile:ShortcutProfile
    private func copy(_ passes:[TakePass]) {
        profile.steps = passes.map(PresetStep.init)
        profile.arrangement = ""
    }
    private var steps:SwiftUI.Binding<[PresetStep]> {
        SwiftUI.Binding(get:{ profile.steps ?? [] },
                        set:{ profile.steps = $0; profile.arrangement = "" })
    }

    var body:some View {
        VStack(alignment:.leading,spacing:9) {
            TextField("Preset name",text:$profile.name).textFieldStyle(.roundedBorder)
            if profile.kind.reading {
                Picker("Source",selection:$profile.kind) {
                    Text("Selection").tag(ShortcutProfile.Kind.selection)
                    Text("Clipboard").tag(ShortcutProfile.Kind.clipboard)
                }.pickerStyle(.segmented)
                Picker("Read",selection:$profile.mode) {
                    ForEach(ReadingMode.allCases,id:\.rawValue) { mode in Text(mode.title).tag(mode.rawValue) }
                    if !ReadingMode.allCases.contains(where:{ $0.rawValue == profile.mode }) {
                        Text("Missing prompt").tag(profile.mode)
                    }
                }
            } else {
                Picker("Destination",selection:$profile.kind) {
                    Text("Field").tag(ShortcutProfile.Kind.field)
                    Text("Floating draft").tag(ShortcutProfile.Kind.draft)
                }.pickerStyle(.segmented)
                if profile.kind == .field {
                    Toggle("Stream as I speak",isOn:SwiftUI.Binding(get:{ profile.streamField ?? true },set:{ profile.streamField = $0 }))
                    Text("Field dictation skips transformations. Turn streaming off to insert at stop.").font(.caption)
                } else {
                    HStack {
                        Text("Transformations").font(.headline)
                        Spacer()
                        Menu("Copy steps from") {
                            Button("Current defaults") { copy(ShortcutProfile().resolvedSteps() ?? []) }
                            ForEach(TakePresets.named,id:\.self) { name in
                                Button(name) { if let passes = TakePresets.sequence(named:name) { copy(passes) } }
                            }
                        }.fixedSize()
                        Button("Clear") { copy([]) }
                    }
                    if profile.steps == nil {
                        let source = profile.arrangement.isEmpty ? "current defaults" : profile.arrangement
                        Text("Following \(source). Edit a copy to customise just this preset.").font(.caption)
                        if let passes = profile.resolvedSteps() {
                            ForEach(passes) { pass in
                                Text(pass.rule.name + " · " + pass.rule.when.stage + " · " + pass.placement.label)
                            }
                            Button("Edit a copy") { copy(passes) }
                        } else { Text("Missing arrangement. Choose a new source or clear it.").foregroundStyle(.orange) }
                    } else {
                        PresetStages(steps:steps)
                    }
                    TextField("Editing model · blank uses your default",text:$profile.model).textFieldStyle(.roundedBorder)
                }
            }
        }.controlSize(.small)
    }
}

private struct PresetStages:View {
    @SwiftUI.Binding var steps:[PresetStep]
    private var rules:[TakeRule] { TakePresets.rules }

    var body:some View {
        let choices = rules
        if steps.isEmpty { Text("No transformations").foregroundStyle(.secondary) }
        ForEach(Frequency.ordered,id:\.self) { timing in
            let group = steps.filter { $0.timing == timing }
            if !group.isEmpty {
                Text(timing.stage).font(.subheadline.bold())
                ForEach(group) { step in
                    row(step,group,choices)
                }
            }
        }
        Menu("Add step") {
            ForEach(Frequency.ordered,id:\.self) { timing in
                Menu(timing.stage) {
                    ForEach(choices,id:\.key) { rule in
                        Button(rule.name) { add(rule.key,timing) }
                    }
                    Divider()
                    Button("Custom instruction…") { add("",timing) }
                }
            }
        }.fixedSize()
    }

    private func add(_ key:String,_ timing:Frequency) {
        steps.append(PresetStep(key:key,timing:timing,placement:.rewrite))
    }

    private func move(_ step:PresetStep, by offset:Int) {
        let indices = steps.indices.filter { steps[$0].timing == step.timing }
        guard let position = indices.firstIndex(where:{ steps[$0].id == step.id }),
              indices.indices.contains(position+offset) else { return }
        steps.swapAt(indices[position],indices[position+offset])
    }

    @ViewBuilder private func row(_ step:PresetStep,_ group:[PresetStep],_ choices:[TakeRule]) -> some View {
        let binding = SwiftUI.Binding<PresetStep>(get:{ steps.first(where:{ $0.id == step.id }) ?? step },set:{ updated in
            guard let i = steps.firstIndex(where:{ $0.id == step.id }) else { return }
            steps[i] = updated
        })
        VStack(alignment:.leading,spacing:5) {
            HStack {
                Toggle("Enabled",isOn:binding.enabled).labelsHidden()
                Picker("Instruction",selection:binding.key) {
                    ForEach(choices,id:\.key) { Text($0.name).tag($0.key) }
                    Text("Custom").tag("")
                    if !step.key.isEmpty && !choices.contains(where:{ $0.key == step.key }) {
                        Text("Missing instruction").tag(step.key)
                    }
                }.labelsHidden()
                Button { move(step,by:-1) } label:{ Image(systemName:"arrow.up") }
                    .disabled(step.id == group.first?.id).help("Move up")
                Button { move(step,by:1) } label:{ Image(systemName:"arrow.down") }
                    .disabled(step.id == group.last?.id).help("Move down")
                Button { steps.removeAll { $0.id == step.id } } label:{ Image(systemName:"minus.circle") }.help("Remove step")
            }
            HStack {
                Picker("When",selection:SwiftUI.Binding(get:{ step.timing },set:{ timing in
                    var next = binding.wrappedValue
                    next.timing = timing
                    if !timing.destinations.contains(next.placement) { next.placement = .rewrite }
                    binding.wrappedValue = next
                })) {
                    ForEach(Frequency.ordered,id:\.self) { Text($0.stage).tag($0) }
                }.labelsHidden()
                if step.timing == .paragraphs {
                    Stepper("Every \(step.paragraphs)",value:binding.paragraphs,in:1...50).fixedSize()
                }
                Picker("Output",selection:binding.placement) {
                    ForEach(step.timing.destinations,id:\.self) { Text($0.label).tag($0) }
                }.labelsHidden().disabled(step.timing.destinations.count == 1)
            }
            TextField(step.key.isEmpty ? "What should this step do?" : "Optional guidance for this preset",
                      text:binding.guidance,axis:.vertical).textFieldStyle(.roundedBorder).lineLimit(1...5)
            if step.enabled && step.resolve(choices) == nil {
                Text("Choose an instruction or enter a custom one.").foregroundStyle(.orange)
            }
        }.padding(.bottom,5)
    }
}
