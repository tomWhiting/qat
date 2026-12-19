import SwiftUI
import UniformTypeIdentifiers

extension Notification.Name {
    static let transformationsChanged = Notification.Name("KKSTransformationsChanged")
    static let takeRetentionChanged = Notification.Name("KKSTakeRetentionChanged")
}

// A saved session owns its exact prompts. The library supplies the defaults
// for the next session, so changing a preset cannot rewrite history.
@MainActor
enum TakePresets {
    static let key = "takePresetsV1"

    private struct Choice: Codable {
        var name: String
        var when: Frequency = .off
        var placement: TakePlacement?
        var suspended: Frequency?
        var paragraphCount:Int?
    }

    private struct Library: Codable {
        var custom = [TakeRule]()
        var sequence: [Choice]?
        var overrides: [String: TakeRule]?
        var arrangements: [String: [Choice]]?
        var guidance: [String: String]?
        var rewrite = Choice(name: TakeRule.clean.name)
        var append = Choice(name: TakeRule.points.name)
        var rules: [TakeRule] {
            TakeRule.presets.map { base in
                if let saved = overrides?[base.name] { return saved }
                var rule = base
                if let id = base.identifier, let old = try? RewritePrompt.saved(id) {
                    rule.system = old.system
                    rule.instruction = old.combinedTask
                    rule.legacyLinked = true
                } else if let value = guidance?[base.name] { rule.instruction = value }
                return rule
            } + custom
        }

        mutating func retarget(_ old:String, to name:String?) {
            func updated(_ choices:[Choice]) -> [Choice] {
                choices.compactMap { choice in
                    guard choice.name == old else { return choice }
                    guard let name else { return nil }
                    var copy = choice
                    copy.name = name
                    return copy
                }
            }
            sequence = sequence.map(updated)
            arrangements = arrangements?.mapValues(updated)
            if rewrite.name == old { rewrite = updated([rewrite]).first ?? Choice(name:"Clean") }
            if append.name == old { append = updated([append]).first ?? Choice(name:"Key points") }
        }

        // A newly introduced preset may already be someone's custom name.
        // Keep both, and keep that person's existing selection on their copy.
        mutating func resolveNames() {
            let builtins = Set(TakeRule.presets.map { $0.name.lowercased() })
            var used = builtins.union(custom.map { $0.name.lowercased() })
            for i in custom.indices where builtins.contains(custom[i].name.lowercased()) {
                let old = custom[i].name
                var name = old + " (custom)"
                var index = 2
                while used.contains(name.lowercased()) {
                    name = old + " (custom \(index))"
                    index += 1
                }
                used.insert(name.lowercased())
                custom[i].name = name
                retarget(old,to:name)
            }
        }
    }

    // Old drafts contain one generic system instruction and a combined
    // task/guidance string. Keep the latter at its original priority.
    static func fixed(_ rule: TakeRule) -> TakeRule {
        guard rule.scope == nil else { return rule }
        var copy = rule
        copy.scope = .dictation
        if rule.system == TakeRule.editor {
            copy.system = "Follow the supplied editing instruction for this passage."
        }
        return copy
    }

    private static var library: Library {
        guard let data = UserDefaults.standard.data(forKey: key),
              var book = try? PropertyListDecoder().decode(Library.self, from: data) else { return Library() }
        book.custom = book.custom.map { fixed($0) }
        book.resolveNames()
        return book
    }

    private static func store(_ book: Library) {
        guard let data = try? PropertyListEncoder().encode(book) else { return }
        UserDefaults.standard.set(data, forKey: key)
        NotificationCenter.default.post(name:.transformationsChanged, object:nil)
    }

    static var all: [TakeRule] { library.rules }
    static var rules: [TakeRule] { all.filter(\.writes) }
    static var named: [String] { (library.arrangements ?? [:]).keys.sorted() }

    static func remember(_ name:String) {
        var book = library
        if book.arrangements == nil { book.arrangements = [:] }
        let singles = [book.rewrite,book.append].enumerated().compactMap { index,choice -> Choice? in
            guard choice.when != .off else { return nil }
            var step = choice
            step.placement = index == 0 ? .rewrite : .after
            return step
        }
        book.arrangements?[name] = book.sequence ?? singles
        store(book)
    }

    static func recall(_ name:String, remove:Bool = false) {
        var book = library
        guard let steps = book.arrangements?[name] else { return }
        if remove { book.arrangements?[name] = nil } else { book.sequence = steps }
        store(book)
    }

    static var sequence: [TakePass]? {
        let book = library
        return resolve(book, book.sequence)
    }

    // A shortcut reads a named chain without recalling it into the user's defaults.
    static func sequence(named name:String) -> [TakePass]? {
        let book = library
        guard let choices = book.arrangements?[name], let passes = resolve(book,choices),
              passes.count == choices.count else { return nil }
        return passes
    }

    private static func resolve(_ book:Library,_ choices:[Choice]?) -> [TakePass]? {
        let rules = book.rules.filter(\.writes)
        return choices?.compactMap { step in
            guard let placement = step.placement,
                  var rule = rules.first(where: { $0.name == step.name }) else { return nil }
            rule.when = step.when
            return TakePass(rule:rule,placement:placement,suspended:step.suspended,paragraphCount:step.paragraphCount)
        }
    }

    static func use(_ steps: [TakePass]?) {
        var book = library
        book.sequence = steps?.map { Choice(name:$0.rule.name, when:$0.rule.when, placement:$0.placement, suspended:$0.suspended,paragraphCount:$0.paragraphCount) }
        store(book)
    }

    static func preferred(append: Bool) -> TakeRule {
        let book = library
        let choice = append ? book.append : book.rewrite
        guard var rule = book.rules.first(where: { $0.name == choice.name && $0.writes }) else {
            return append ? .points : .clean
        }
        rule.when = choice.when
        return rule
    }

    static func choose(_ rule: TakeRule, append: Bool) {
        var book = library
        guard book.rules.contains(where: { $0.name == rule.name }) else { return }
        let selection = Choice(name: rule.name, when: rule.when)
        if append { book.append = selection } else { book.rewrite = selection }
        store(book)
    }

    static func problem(_ rule: TakeRule, replacing: String?) -> String? {
        let name = rule.name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty, name.count <= 60, !name.contains(where: \.isNewline) else {
            return "Give the preset a name of up to 60 characters."
        }
        if let replacing, name != replacing, TakeRule.presets.contains(where: { $0.name == replacing }) {
            return "Duplicate this built-in preset to give it another name."
        }
        guard !all.contains(where: { $0.name != replacing && $0.name.caseInsensitiveCompare(name) == .orderedSame }) else {
            return "Choose a different name. This one is in use."
        }
        if name.utf8.count > 512 || name.contains("\0") || rule.system.contains("\0") || rule.instruction.contains("\0") ||
            !rule.system.contains(where:{ !$0.isWhitespace }) { return "Give this operation a system prompt without null characters." }
        if let detail = rule.detail, detail.utf8.count > 1024 || detail.contains(where:\.isNewline) {
            return "Keep the description to one line up to 1 KiB."
        }
        if rule.prompt(speech:rule.reads,linked:true).utf8.count > 32768 || rule.instruction.utf8.count > 16384 {
            return "Use up to 32 KiB for the combined system prompt and 16 KiB for guidance."
        }
        return nil
    }

    static func save(_ rule: TakeRule, replacing old: String?) {
        guard problem(rule, replacing: old) == nil else { return }
        var book = library
        var preset = fixed(rule)
        preset.name = preset.name.trimmingCharacters(in:.whitespacesAndNewlines)
        preset.when = .off
        if let old, let base = TakeRule.presets.first(where:{ $0.name == old }) {
            preset.identifier = base.identifier
            if book.overrides == nil { book.overrides = [:] }
            book.overrides?[old] = preset
        } else if let old {
            guard let i = book.custom.firstIndex(where:{ $0.name == old }) else { return }
            let prior = book.custom[i]
            preset.identifier = prior.identifier ?? UUID().uuidString
            let settings = UserDefaults.standard
            if !preset.reads, settings.string(forKey:"speechMode") == prior.key {
                settings.removeObject(forKey:"speechMode")
            }
            if settings.string(forKey:"fieldTransformation") == prior.key {
                if preset.writes { settings.set(preset.key,forKey:"fieldTransformation") }
                else { settings.removeObject(forKey:"fieldTransformation") }
            }
            book.custom[i] = preset
            book.retarget(old,to:preset.writes ? preset.name : nil)
        } else {
            preset.identifier = UUID().uuidString
            book.custom.append(preset)
        }
        store(book)
    }

    static func restore(_ name:String) {
        guard let base = TakeRule.presets.first(where:{ $0.name == name }) else { return }
        var book = library
        book.overrides?[name] = nil
        book.guidance?[name] = nil
        if let id = base.identifier { UserDefaults.standard.removeObject(forKey:RewritePrompt.key(id)) }
        store(book)
    }

    static func remove(_ name:String) {
        guard !TakeRule.presets.contains(where:{ $0.name == name }) else { return }
        var book = library
        if let rule = book.custom.first(where:{ $0.name == name }) {
            for key in ["speechMode","fieldTransformation"] where UserDefaults.standard.string(forKey:key) == rule.key {
                UserDefaults.standard.removeObject(forKey:key)
            }
        }
        book.custom.removeAll { $0.name == name }
        book.retarget(name,to:nil)
        store(book)
    }
}

struct TakeRetentionSettings: View {
    @AppStorage("takeDays") private var days = 0
    @AppStorage("takeAudioMinutes") private var minutes = 15
    @State private var editingDays = 0
    @State private var confirmExpiry = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Dictation history").font(.headline)
            HStack {
                Text("Transcripts and revisions")
                Spacer()
                TextField("Days", value: $editingDays, format: .number)
                    .textFieldStyle(.roundedBorder).frame(width: 64)
                Text("days")
                Button("Apply") {
                    if editingDays != 0 && (days == 0 || editingDays < days) { confirmExpiry = true }
                    else { apply() }
                }.disabled(editingDays == days || editingDays < 0 || editingDays > 36500)
            }.alert("Remove older dictations?", isPresented: $confirmExpiry) {
                Button("Cancel", role: .cancel) { editingDays = days }
                Button("Apply", role: .destructive) { apply() }
            } message: {
                Text("Dictations last edited more than \(editingDays) days ago and their associated audio will be deleted.")
            }
            Text("Saved on this Mac. Set days to 0 to keep until deleted. Deleting local history leaves Claude’s separate sessions intact.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Stepper(minutes == 0 ? "Recovery audio · Off" : "Recovery audio · \(minutes) min", value: $minutes, in: 0...60)
            Text("Applies to new dictations. Choose Keep audio in history to retain a recording with its dictation.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }.onAppear { editingDays = days }
    }

    private func apply() {
        days = editingDays
        NotificationCenter.default.post(name: .takeRetentionChanged, object: nil)
    }
}

struct TakePresetSettings: View {
    @AppStorage("insertAtZero") private var autoInsert = false
    @AppStorage("takeSeconds") private var seconds = 5
    @AppStorage(TakePresets.key) private var book = Data()
    @State private var arrangement = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Stepper("Insert countdown · \(seconds) s", value: $seconds, in: 1...30)
            Picker("At zero",selection:$autoInsert) {
                Text("Keep in history").tag(false)
                Text("Insert and keep").tag(true)
            }.pickerStyle(.segmented)
            Text(autoInsert ? "Insert only if the destination stays unchanged during the countdown. Never press Return." : "At zero the draft goes to history without insertion.")
                .font(.caption).foregroundStyle(.secondary)
            Divider()
            Text("Defaults for new drafts").font(.headline)
            VStack(spacing: 8) {
                if let sequence = TakePresets.sequence {
                    ForEach(sequence) { step in
                        HStack {
                            Text(step.rule.name)
                            Spacer()
                            Text(step.placement.label + " · " + step.rule.when.stage + (step.groupSize > 1 ? " × \(step.groupSize)" : ""))
                                .font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    if sequence.isEmpty { Text("No automatic processing") }
                    Button("Return to individual defaults") { TakePresets.use(nil) }
                } else {
                    operation(append:false)
                    operation(append:true)
                }
            }.id(book)
            Text("Transform edits the current stage. Append adds a separate section. New versions use the processed transcript. Enabling either sends the relevant text and attached context to Claude at the selected time.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Divider()
            Text("Saved arrangements").font(.headline)
            HStack {
                TextField("Name these defaults",text:$arrangement)
                let name = arrangement.trimmingCharacters(in:.whitespacesAndNewlines)
                Button("Save") {
                    TakePresets.remember(name)
                    arrangement = ""
                }.disabled(name.isEmpty || name.count > 60 || TakePresets.named.contains(name))
            }
            ForEach(TakePresets.named,id:\.self) { name in
                HStack {
                    Text(name)
                    Spacer()
                    Button("Use for new drafts") { TakePresets.recall(name) }
                    Button("Remove") { TakePresets.recall(name,remove:true) }
                }.controlSize(.small)
            }
            Text("Edit or create operations in Transformations. Saving an arrangement keeps the order, placement and timing of your defaults.").font(.caption).foregroundStyle(.secondary)
        }
    }

    private func operation(append: Bool) -> some View {
        let preferred = TakePresets.preferred(append: append)
        return HStack {
            Text(append ? "Append" : "Rewrite").frame(width: 60, alignment: .leading)
            Picker("Prompt", selection: SwiftUI.Binding(get: { preferred.name }, set: { name in
                guard var rule = TakePresets.rules.first(where: { $0.name == name }) else { return }
                rule.when = preferred.when
                TakePresets.choose(rule, append: append)
            })) {
                ForEach(TakePresets.rules, id: \.name) { Text($0.name).tag($0.name) }
            }.labelsHidden().pickerStyle(.menu).frame(minWidth: 80, maxWidth: .infinity)
            Picker("When", selection: SwiftUI.Binding(get: { preferred.when }, set: { when in
                var rule = preferred
                rule.when = when
                TakePresets.choose(rule, append: append)
            })) {
                ForEach(Frequency.allCases, id: \.self) { Text($0.rawValue).tag($0) }
            }.pickerStyle(.menu).labelsHidden().frame(width: 148)
        }
    }

}

struct TransformationLibrary: View {
    @AppStorage(TakePresets.key) private var book = Data()
    @State private var selected = TakeRule.clean.name
    @State private var draft = TakeRule.clean
    @State private var editing = false
    @State private var replacing: String?
    @State private var confirmRemoval = false
    @State private var failure = ""

    var body: some View {
        VStack(alignment:.leading,spacing:8) {
            if editing { editor } else { library }
            if !failure.isEmpty { Text(failure).foregroundStyle(.orange) }
        }.id(book)
    }

    private var library: some View {
        let all = TakePresets.all
        let rule = all.first { $0.name == selected } ?? .clean
        let builtin = TakeRule.presets.first { $0.name == rule.name }
        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                Picker("Operation",selection:$selected) {
                    ForEach(all,id:\.name) { Text($0.name).tag($0.name) }
                }
                Button("Edit") { start(rule,replacing:rule.name) }
            }
            Text(rule.usage.rawValue).font(.caption).foregroundStyle(.secondary)
            Text(rule.detail.flatMap { $0.isEmpty ? nil : $0 } ?? rule.system).lineLimit(4).textSelection(.enabled)
            if !rule.instruction.isEmpty {
                Text("Guidance · " + rule.instruction).font(.callout).lineLimit(3).textSelection(.enabled)
            }
            HStack {
                Button("New") { start(TakeRule(name:"",system:"",scope:.dictation)) }
                Button("Duplicate") { duplicate(rule) }
                Button("Import…") { loadDocument() }
                Button("Save Markdown…") { saveDocument(rule) }
                Spacer()
                if let builtin {
                    Button("Restore") { TakePresets.restore(rule.name) }.disabled(builtin == rule)
                } else {
                    Button(role:.destructive) { confirmRemoval = true } label: { Image(systemName:"trash") }
                }
            }.controlSize(.small)
            DisclosureGroup("Effective system prompt") {
                if rule.writes {
                    preview("Floating draft",rule.prompt(speech:false,linked:false))
                    preview("Field preview",rule.prompt(speech:false,linked:true))
                }
                if rule.reads { preview("Reader",rule.prompt(speech:true,linked:true)) }
            }
        }.alert("Delete \(rule.name)?",isPresented:$confirmRemoval) {
            Button("Cancel",role:.cancel) {}
            Button("Delete",role:.destructive) {
                selected = TakeRule.clean.name
                TakePresets.remove(rule.name)
            }
        } message: {
            Text("This removes the operation from saved arrangements. Existing drafts keep their prompts.")
        }
    }

    private func preview(_ title:String,_ prompt:String) -> some View {
        VStack(alignment:.leading,spacing:5) {
            Text(title).bold()
            Text(prompt).textSelection(.enabled)
        }.font(.callout).frame(maxWidth:.infinity,alignment:.leading)
    }

    private func start(_ rule:TakeRule,replacing old:String? = nil) {
        draft = rule
        replacing = old
        failure = ""
        editing = true
    }

    private func duplicate(_ rule:TakeRule) {
        var copy = rule
        copy.name += " copy"
        copy.identifier = nil
        copy.legacyLinked = nil
        start(copy)
    }

    private func loadDocument() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.plainText,UTType(filenameExtension:"md") ?? .text]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            let values = try url.resourceValues(forKeys:[.isRegularFileKey,.fileSizeKey])
            guard values.isRegularFile == true, let size = values.fileSize, size <= 131072 else {
                throw WorkspaceError("Choose a Markdown transformation of at most 128 KiB.")
            }
            let rule = try TakeRule.importing(String(contentsOf:url,encoding:.utf8))
            start(rule)
        } catch { failure = error.localizedDescription }
    }

    private func saveDocument(_ rule:TakeRule) {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = rule.name.replacingOccurrences(of:"/",with:"-") + ".md"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do { try rule.markdown.write(to:url,atomically:true,encoding:.utf8); failure = "" }
        catch { failure = error.localizedDescription }
    }

    private var editor: some View {
        let builtin = TakeRule.presets.contains(where:{ $0.name == replacing })
        return VStack(alignment:.leading,spacing:7) {
            TextField("Name",text:$draft.name).disabled(builtin)
            TextField("Description (optional)",text:SwiftUI.Binding(get:{ draft.detail ?? "" },set:{ draft.detail = $0 }))
            Picker("Available in",selection:SwiftUI.Binding(get:{ draft.usage },set:{ draft.scope = $0 })) {
                ForEach(TransformUse.allCases,id:\.self) { Text($0.rawValue).tag($0) }
            }.pickerStyle(.segmented).disabled(builtin)
            HStack {
                Text("System prompt").font(.headline)
                Spacer()
                Menu("Add from…") {
                    ForEach(TakePresets.all.filter { rule in
                        rule.name != replacing && rule.legacyLinked != true &&
                        (!draft.reads || rule.reads) && (!draft.writes || rule.writes)
                    },id:\.name) { rule in
                        Button(rule.name) { draft.include(rule) }
                    }
                }.fixedSize().help("Copy another operation’s job and guidance into this one.")
            }
            TextEditor(text:$draft.system).frame(height:135)
            Text(draft.legacyLinked == true ? "Existing full override. Include the XML source links." :
                "Describe the job. The app supplies the shared instructions and output format.").font(.caption).foregroundStyle(.secondary)
            Text("Guidance · optional").font(.headline)
            TextEditor(text:$draft.instruction).frame(height:75)
            if let problem = TakePresets.problem(draft,replacing:replacing) {
                Text(problem).foregroundStyle(.orange).font(.caption)
            }
            HStack {
                Button("Cancel") { editing = false }
                Spacer()
                Button("Save") {
                    TakePresets.save(draft,replacing:replacing)
                    selected = draft.name.trimmingCharacters(in:.whitespacesAndNewlines)
                    editing = false
                }.disabled(TakePresets.problem(draft,replacing:replacing) != nil)
            }
        }.textFieldStyle(.roundedBorder)
    }
}
