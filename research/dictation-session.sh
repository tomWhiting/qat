#!/bin/sh
# Drive the delegate without authorising/opening any input device, inserting
# text, or contacting Claude. The process doubles as its own synthetic CLI.
set -eu
cd "$(dirname "$0")/../kks-reader/desktop"
dir=../target/measure/draft-session
mkdir -p "$dir/Transformations" "$dir/Contents/Helpers" "$dir/Contents/Resources/Transformations"
cp Transformations/*.md "$dir/Contents/Resources/Transformations/"
(cd .. && cargo build --release --offline --locked --bin kks-reader)
cp ../target/release/kks-reader "$dir/Contents/Helpers/"
cp Transformations/*.md "$dir/Transformations/"
set --
for file in *.swift; do
    if [ "$file" != Dictate.swift ]; then set -- "$@" "$file"; fi
done
# Exercise the real profile resolution and draft setup. Cut away the
# destination lookup, permission prompt and device setup before compiling.
awk '
    /^@main$/ { next }
    /^        rolling = background$/ { skip = 1; cuts++; next }
    skip && /^    }$/ { skip = 0 }
    !skip { print }
    END { if (cuts != 1 || skip) exit 1 }
' Dictate.swift > "$dir/Session.swift"
cat >> "$dir/Session.swift" <<'SWIFT'

@main @MainActor struct SessionTrial {
    static func main() async throws {
        let args = CommandLine.arguments
        if args.contains("-p") && !args.contains("--session-id") {
            _ = FileHandle.standardInput.readDataToEndOfFile()
            let folder = URL(fileURLWithPath: ProcessInfo.processInfo.environment["XDG_STATE_HOME"]!)
            func emit(_ value:[String:Any]) throws {
                var data = try JSONSerialization.data(withJSONObject:value)
                data.append(10)
                try FileHandle.standardOutput.write(contentsOf:data)
            }
            for (index,part) in ["<p from=\"1\">First &am","p; sec","ond.</p>"].enumerated() {
                let event: [String:Any] = index == 0
                    ? ["type":"content_block_start","content_block":["type":"text","text":part]]
                    : ["type":"content_block_delta","delta":["text":part]]
                try emit(["type":"stream_event","event":event])
                if index < 2 {
                    let flag = folder.appendingPathComponent("preview-\(index)")
                    for _ in 0..<200 where !FileManager.default.fileExists(atPath:flag.path) { usleep(20000) }
                    guard FileManager.default.fileExists(atPath:flag.path) else { exit(2) }
                }
            }
            try emit(["type":"result","subtype":"success","is_error":false])
            return
        }
        if args.contains("-p") {
            precondition(!args.contains("--resume") && args.contains("--no-session-persistence"))
            let id = args[args.firstIndex(of:"--session-id")! + 1]
            let content = String(decoding: FileHandle.standardInput.readDataToEndOfFile(), as: UTF8.self)
            precondition(content.contains("purple station") && !content.contains("DO_NOT_SHARE_PATH"))
            let appendix = content.contains("Generate an addition")
            let change = content.contains("Instruction: make stronger")
            let chunk = content.contains("Instruction: chunk")
            let system = args[args.firstIndex(of:"--system-prompt")! + 1]
            if content.contains("Use the attached material to answer the target.") {
                precondition(system.contains("Respond to the user") && content.contains("Check the ticket") && content.contains("second exhibit"))
            } else { precondition(system.hasPrefix(TakeRule.common) && system.contains(TakeRule.written)) }
            if change { precondition(system.contains(TakeRule.revision.system)) }
            if content.contains("Instruction: Preserve all measurements.") {
                let env = ProcessInfo.processInfo.environment
                precondition(args[args.firstIndex(of:"--model")! + 1] == "sonnet")
                precondition(env["CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING"] == "0" && env["MAX_THINKING_TOKENS"] == "8192")
                precondition(system.contains("Station editor.") && !content.contains("Station editor."))
                precondition(!system.contains("Preserve all measurements."))
            }
            if content.hasSuffix("Target:\nhello") && !appendix { precondition(system.contains(TakeRule.clean.system)) }
            var value = change ? "**Perfect**" : appendix ? "- Phone the station" : chunk ? "Revised first sentence." : "**Clean** text."
            let target = content.components(separatedBy:"\nTarget:\n").last!
            if content.contains("Instruction: test-reconsider") {
                if target == "Meet on Thursday." { value = target }
                else {
                    precondition(target == "Meet on Thursday. Actually Friday." && content.contains("already edited"))
                    value = "Meet on Friday."
                }
            }
            if content.contains("Instruction: test-copyedit") {
                value = target.replacingOccurrences(of:"Friday.",with:"FRIDAY.")
            }
            if content.contains("Instruction: test-turn") {
                if target.contains("  ") { value = target }
                else { value = target.replacingOccurrences(of:"Um, ",with:"") }
            }
            if content.contains("Instruction: test-independent") {
                precondition(["# Clean text","Changed details."].contains(target) && !args.contains("--resume"))
                value = target == "# Clean text" ? "Natural version" : "Updated version"
            }
            if content.contains("Instruction: test-points") { value = "- Key point" }
            if content.contains("Instruction: test-tasks") { value = "- [ ] Task" }
            let operation = content.components(separatedBy:"\nRecent revisions:").first!
            let grouped = operation.contains("Produce the requested parts together")
            func envelope(_ parts:[String]) throws -> String {
                let dict = Dictionary(uniqueKeysWithValues:parts.enumerated().map { ("part\($0.offset+1)",$0.element) })
                return String(decoding:try JSONEncoder().encode(dict),as:UTF8.self)
            }
            if grouped {
                if target == "Mixed result" { value = try envelope(["- Key point"]) }
                else if target == "Keep my Thursday meeting." {
                    value = try envelope(["I'm sorry, I can't edit the target.", "- Thursday meeting"])
                } else if target == "Keep my Friday meeting." {
                    value = try envelope(["Friday meeting.", "I cannot produce key points."])
                }
                else if target == "hello" {
                    precondition(system.contains(TakeRule.clean.system) && system.contains(TakeRule.points.system))
                    value = try envelope(["**Clean** text.","- Phone the station"])
                } else if target == "rough" && operation.contains("test-series") {
                    precondition(["test-clean","test-series","test-above","test-points","test-tasks"].allSatisfy(content.contains))
                    value = try envelope(["# Clean text","**Brief**","- Key point","- [ ] Task"])
                } else if target == "Changed details." {
                    precondition(content.contains("Manual correction, current wording: Changed details."))
                    value = try envelope(["Revised brief","- Key point","- [ ] Task"])
                } else if operation.contains("test-heading") {
                    precondition(operation.contains("test-per-group") && target.contains("Clean") && !target.contains("rough"))
                    let title = target.contains("fourth") ? "Last" : "First"
                    value = try envelope(["## "+title+"\n"+target.trimmingCharacters(in:.whitespacesAndNewlines),"- Group "+title])
                } else {
                    precondition(operation.contains("test-points") && operation.contains("test-tasks"))
                    value = try envelope(["- Key point","- [ ] Task"])
                }
            }
            if operation.contains("test-funny") || operation.contains("test-tidy") {
                precondition(operation.contains("test-funny") && operation.contains("test-tidy"))
                value = target.replacingOccurrences(of:"rough",with:"Clean")
            }
            if operation.contains("test-accept") {
                precondition(target.hasPrefix("## ") && target.components(separatedBy:"## ").count == 2)
                value = "- Accept " + (target.contains("## First") ? "First" : "Last")
            }
            if operation.contains("test-email") || operation.contains("test-plan") {
                let dir = URL(fileURLWithPath:ProcessInfo.processInfo.environment["XDG_STATE_HOME"]!)
                let email = operation.contains("test-email")
                let other = dir.appendingPathComponent(email ? "plan" : "email")
                try Data().write(to:dir.appendingPathComponent(email ? "email" : "plan"))
                for _ in 0..<150 where !FileManager.default.fileExists(atPath:other.path) { usleep(20000) }
                precondition(FileManager.default.fileExists(atPath:other.path) && target.contains("## Last") && !target.contains("rough"))
                value = email ? "An email" : "A plan"
            }
            if content.contains("Instruction: test-frequency") { value = "Processed." }
            if content.contains("Instruction: test-delay") {
                value = "Refined " + target
                let log = URL(fileURLWithPath:ProcessInfo.processInfo.environment["XDG_STATE_HOME"]!)
                    .appendingPathComponent(UUID().uuidString + ".turn")
                try target.write(to:log,atomically:true,encoding:.utf8)
            }
            if content.contains("Instruction: test-refuse") { exit(1) }
            // The reply that erased a 15 minute dictation, word for word.
            if content.contains("Instruction: test-decline") {
                value = "I'm sorry, I can't produce a cleaned version of this target. Its text is not part of the transcript I was given, and the target itself is empty."
            }
            if operation.contains("test-first") || operation.contains("test-joined") {
                // A step added while speaking shares its stage's next range.
                // It never reopens text that stage has already released.
                if operation.contains("test-joined") { precondition(operation.contains("test-first") && !target.contains("Alpha")) }
                value = target.uppercased()
            }
            // The operation is stated once. History carries only the author's
            // corrections and typed requests, never a stage instruction.
            let trail = content.components(separatedBy:"\nRecent revisions:\n")[1].components(separatedBy:"\nReference material:")[0]
            precondition(!trail.contains("test-") && operation.contains("\nOperation: "))
            if content.contains("Instruction: stale") { usleep(300000) }
            if chunk {
                for part in ["Revised", " first"] {
                    let obj: [String:Any] = ["type":"stream_event","event":["type":"content_block_delta","delta":["text":part]]]
                    var bytes = try JSONSerialization.data(withJSONObject:obj)
                    bytes.append(10)
                    try FileHandle.standardOutput.write(contentsOf:bytes)
                    usleep(350000)
                }
            }
            for object: [String:Any] in [
                ["type":"stream_event","event":["type":"content_block_delta","delta":["text":chunk ? " sentence." : value]]],
                ["type":"result","subtype":"success","is_error":false,"result":content.contains("Instruction: test-delay-echo") ? target : value,"session_id":id]
            ] {
                var bytes = try JSONSerialization.data(withJSONObject:object)
                bytes.append(10)
                if object["result"] != nil && content.contains("Instruction: test-delay") {
                    let file = URL(fileURLWithPath:ProcessInfo.processInfo.environment["XDG_STATE_HOME"]!)
                        .appendingPathComponent("reply.time")
                    try String(DispatchTime.now().uptimeNanoseconds).write(to:file,atomically:true,encoding:.utf8)
                }
                try FileHandle.standardOutput.write(contentsOf:bytes)
                if (chunk || content.contains("Instruction: test-delay") || content.contains("Instruction: test-turn")) && object["event"] != nil {
                    usleep(530000)
                    if content.contains("Instruction: test-delay-partial") {
                        let flag = URL(fileURLWithPath:ProcessInfo.processInfo.environment["XDG_STATE_HOME"]!).appendingPathComponent("seen-partial")
                        for _ in 0..<200 where !FileManager.default.fileExists(atPath:flag.path) { usleep(20000) }
                        exit(1)
                    }
                }
            }
            return
        }
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.accessory)
        UserDefaults.standard.register(defaults:["takeSeconds":1,"insertAtZero":false])
        let delegate = Dictate()
        try await delegate.exercise()
    }
}

extension Dictate {
    func exercise() async throws {
        func expect(_ value: @autoclosure () -> Bool, _ message:String) {
            if !value() { print("FAILED",message); exit(1) }
            print("ok",message)
        }
        expect(!CleanupInput.enough("um, uh… ummmm, ah, hmm.",minimum:1),"filler-only turn never goes to a rewrite")
        expect(!CleanupInput.enough("um so",minimum:3) && CleanupInput.enough("Meet on Thursday.",minimum:3),"quiet needs a meaningful thought")
        let gate = GateMonitor()
        let older = try JSONDecoder().decode(GateOptions.self,from:JSONEncoder().encode(GateOptions()))
        expect(older.requireBoth == nil && older.engine == "WebRTC","previous detector settings still load")
        var pair = older
        pair.engine = "Both"
        pair.requireBoth = true
        let restoredPair = try JSONDecoder().decode(GateOptions.self,from:Data(pair.wire!.utf8))
        expect(restoredPair.requireBoth == true && restoredPair.engine == "Both","combined detector settings round trip")
        func testEvent(_ kind:String,_ raw:String) -> Reading {
            Reading(kind:kind,text:"Vocabulary substitution",original:raw,level:0)
        }
        for version in ["Tuesday","Thursday"] {
            gate.receive(Reading(kind:"signal",text:#"{"start":800,"end":3200,"data":[{"text":"\#(version)","start":880,"end":3100,"estimated":false}]}"#,original:"words",level:16000))
        }
        expect(gate.labels.count == 1 && gate.labels[0].text == "Thursday" && gate.labels[0].start == 16880,"word clock adds only item start and replaces revisions")
        gate.receive(Reading(kind:"signal",text:#"{"start":800,"end":3200,"sample_rate":24000,"data":[]}"#,original:"words",level:16000))
        expect(gate.labels.count == 1,"a mismatched sample clock cannot displace a timed word")
        gate.receive(Reading(kind:"gate",text:#"{"speech":true,"raw":true,"web":true,"silero":true,"level":0.2,"threshold":0.03,"probability":0.8,"peaks":[1,2,3,4,5]}"#,original:"Both",level:17600))
        expect(gate.wave.map(\.end) == [16320,16640,16960,17280,17600] && gate.labels[0].start == 16880,"third peak interval contains the spoken word onset")
        gate.receive(testEvent("draft","Meet on Thursday"))
        expect(gate.words == "Meet on Thursday","tester displays the raw hypothesis before stop")
        gate.receive(testEvent("draft","Meet on Friday"))
        expect(gate.words == "Meet on Friday","next hypothesis replaces earlier words")
        gate.receive(testEvent("final","Meet on Friday."))
        expect(gate.words == "Meet on Friday." && !gate.testing,"final words stay visible for comparison")
        gate.stop()
        expect(gate.words.isEmpty,"leaving the tester clears its words")
        gate.receive(testEvent("draft","A quiet thought"))
        gate.receive(testEvent("error",""))
        expect(gate.words == "A quiet thought","an interrupted test keeps its last preview")
        let loud = GateReading(speech:true,raw:true,web:true,silero:false,level:0.2,threshold:0.1,probability:0.01)
        let quiet = GateReading(speech:false,raw:false,web:false,silero:false,level:0.01,threshold:0.1,probability:0.01)
        gate.accept(quiet,at:1600)
        gate.sampleRoom()
        gate.accept(loud,at:3200)
        gate.accept(loud,at:3520)
        gate.accept(quiet,at:4800)
        gate.accept(quiet,at:66000)
        expect(gate.room?.done == true && gate.room?.speech == 1600 && gate.room!.advice.contains("WebRTC"),"quiet check weighs 100 ms by sample time and suggests the detector that opened")
        expect(SectionID.allCases.filter { $0.matches("vad") } == [.detection] && SectionID.input.matches("rocket") && SectionID.appearance.matches("contrast"),"settings search recognises VAD, route and contrast")
        let pasteboard = NSPasteboard.withUniqueName()
        defer { pasteboard.releaseGlobally() }
        pasteboard.clearContents()
        expect(DraftPaste.perform("one",board:pasteboard,current:{true},paste:{true}),"paste into empty board")
        try await Task.sleep(for:.milliseconds(550))
        expect(pasteboard.pasteboardItems?.isEmpty == true,"empty pasteboard restored")
        expect(!DraftPaste.perform(String(repeating:"x",count:1_048_577),board:pasteboard,current:{true},paste:{true}) &&
               pasteboard.pasteboardItems?.isEmpty == true,"reject oversized text before claiming clipboard")
        pasteboard.setString("Prior copy",forType:.string)
        let checklist = "## Plan\n\n- [ ] One\n- [x] Two\n\tDetail"
        var received = ""
        var reason = ""
        for line in [String(repeating:"x",count:8193), "Short text 🪐",String(repeating:"blue sky ",count:25) + "."] {
            var calls = 0
            expect(DraftPaste.perform(line,board:pasteboard,current:{true},paste:{
                calls += 1
                return pasteboard.string(forType:.string) == line
            }) && calls == 1, "one native paste for \(line.utf16.count) UTF-16 units")
            expect(!DraftPaste.perform("other",board:pasteboard,current:{true},paste:{true}),"overlapping paste rejected")
            try await Task.sleep(for:.milliseconds(550))
            expect(pasteboard.string(forType:.string) == "Prior copy","restore after single line")
        }
        expect(DraftPaste.perform(checklist,board:pasteboard,current:{ true },paste:{
            received = pasteboard.string(forType:.string) ?? ""
            return ClipboardPolicy.protectedCopy(pasteboard)
        }) && received == checklist,"native paste receives exact Markdown in one transient item")
        try await Task.sleep(for:.milliseconds(650))
        expect(pasteboard.string(forType:.string) == "Prior copy","restore prior clipboard")
        expect(!DraftPaste.perform(checklist,board:pasteboard,report:{reason=$0},current:{true},paste:{false}) && reason.contains("Paste unavailable") &&
               pasteboard.string(forType:.string) == "Prior copy","unavailable Paste restores original immediately")
        expect(!DraftPaste.perform(checklist + "\u{1b}[201~",board:pasteboard,current:{true},paste:{true}),"reject terminal control sequence")
        expect(DraftPaste.perform(checklist,board:pasteboard,current:{true},paste:{true}),"second paste")
        pasteboard.clearContents()
        pasteboard.setString("Newer copy",forType:.string)
        try await Task.sleep(for:.milliseconds(650))
        expect(pasteboard.string(forType:.string) == "Newer copy","newer copy wins")
        pasteboard.clearContents()
        pasteboard.setString("Secret",forType:.string)
        pasteboard.setData(Data(),forType:.init("org.nspasteboard.ConcealedType"))
        expect(!DraftPaste.perform(checklist,board:pasteboard,report:{reason=$0},current:{true},paste:{true}) && reason.contains("protected") &&
               pasteboard.string(forType:.string) == "Secret","protected board left untouched")
        func tryRoundTrip(_ take: Take) -> Bool {
            guard let data = try? PropertyListEncoder().encode(take),
                  let t = try? PropertyListDecoder().decode(Take.self,from:data) else { return false }
            return t.current?.combined == take.combined && t.passes == take.passes
        }
        func sample(_ window: NSWindow, _ file: String) throws {
            guard let content = window.contentView else { exit(1) }
            content.layoutSubtreeIfNeeded()
            if let bitmap = content.bitmapImageRepForCachingDisplay(in:content.bounds) {
                content.cacheDisplay(in:content.bounds,to:bitmap)
                let dest = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent().appendingPathComponent(file + ".png")
                try bitmap.representation(using:.png,properties:[:])?.write(to:dest)
            }
        }
        func wait(_ line:Int = #line,_ ready: ()->Bool) async throws {
            for _ in 0..<180 {
                if ready() { return }
                try await Task.sleep(for:.milliseconds(50))
            }
            print("FAIL timeout at",line,editor?.take.text ?? "",editor?.passes.map { ($0.rule.name,$0.cursor,$0.result) } ?? [],editor?.needsReview ?? false)
            exit(1)
        }
        func event(_ kind: String,_ message: String = "") {
            receive(Reading(kind:kind,text:message,original:message,level:0))
        }
        func simulateStart() {
            phase = .listening
            capture = VoiceHistory(minutes:15,rolling:false)
            paused = false
            editor?.beginSpeech()
        }
        func settle(_ words:String) {
            phase = .finishing
            event("final",words)
        }
        let sampleText = NSTextView(frame:NSRect(x:0,y:0,width:320,height:75))
        sampleText.string = "The blue hour"
        let light = ReadingLight()
        light.install(on:sampleText)
        let line = NSRange(location:0,length:13)
        let word = NSRange(location:4,length:4)
        light.show([line],word:word)
        var custom = OverlayInk.initial(.reader)
        custom.voiceColor = .init(.yellow)
        custom.glow = 0.38
        custom.underline = true
        custom.fill = 0.85
        light.configure(custom)
        let attributes = light.temporaryAttributes(atCharacterIndex:4,effectiveRange:nil)
        expect(attributes[.foregroundColor] as? NSColor == custom.word &&
               attributes[.underlineStyle] as? Int == NSUnderlineStyle.single.rawValue &&
               abs(((attributes[.backgroundColor] as? NSColor)?.alphaComponent ?? 0)-custom.fill)<0.001,
               "changing style repaints the same spoken word")
        light.show([line],word:NSRange(location:9,length:4))
        let old = light.temporaryAttributes(atCharacterIndex:4,effectiveRange:nil)
        expect(old[.foregroundColor] == nil && old[.underlineStyle] == nil &&
               abs(((old[.backgroundColor] as? NSColor)?.alphaComponent ?? 0)-custom.glow)<0.001,
               "moving the word restores its passage glow")
        custom.glow = 0
        custom.fill = 0
        custom.underline = false
        custom.changeWord = false
        light.configure(custom)
        expect(light.temporaryAttributes(atCharacterIndex:9,effectiveRange:nil).isEmpty && light.word != nil,
               "no highlights retains the word clock")
        let scripted = ShelfReader()
        var drafts = [String](), lines = [String]()
        var previewDone = false
        scripted.draft = { part in
            guard !part.isEmpty else { return }
            let directory = URL(fileURLWithPath:ProcessInfo.processInfo.environment["XDG_STATE_HOME"]!)
            let flag = directory.appendingPathComponent("preview-\(drafts.count)")
            drafts.append(part)
            try? Data().write(to:flag)
        }
        scripted.line = { line, _ in lines.append(line) }
        scripted.ended = { reason in expect(reason == nil,"scripted Reader ended cleanly"); previewDone = true }
        try scripted.start(Material("Source", from:"Fixture"),passage:nil,preview:true)
        try await wait { previewDone }
        expect(drafts == ["First ", "First & sec"] && lines == ["First & second."],"Reader releases two partials before the provider can finish, then one linked sentence")
        let context = TakeReference(title:"Reference",text:"purple station",origin:"DO_NOT_SHARE_PATH")
        let published = try JSONDecoder().decode([VoiceModels.Artifact].self,from:Data(#"[{"id":"new-engine","title":"New","family":"words","artifact_bytes":2048},{"id":"unmapped","title":"Another","family":"words"}]"#.utf8))
        let service = try JSONDecoder().decode(VoiceModels.self,from:Data(#"{"words":["custom","native"],"details":[{"id":"native","catalogue_id":"new-engine","runtime":"metal"},{"id":"custom"}],"live":"native"}"#.utf8))
        expect(service.readers(for:published[0]).map(\.id) == ["native"] && service.readers(for:published[1]).isEmpty && service.words.contains("custom"),"catalogue mapping preserves custom readers and excludes unconfigured artifacts")
        var pasted = Take(source:"Paste and resume")
        pasted.attach([context])
        pasted.append.when = .whole
        openEditor(pasted,floating:true)
        simulateStart()
        event("draft","a first hypothesis")
        editor!.edit("Pasted earlier notes. Edited ending.")
        settle("Different recognition entirely.")
        holdClock()
        try await wait { editor?.isBusy == false }
        expect(editor?.take.text == "Pasted earlier notes. Edited ending." && editor?.take.appendix == "- Phone the station" && editor?.needsReview == false,"a changed hypothesis cannot block additions to an edited draft")
        let pasteID = editor!.take.id
        closeEditor()
        store.remove(pasteID)
        var take = Take(source:"Fixture")
        take.attach([context])
        openEditor(take,floating:true)
        simulateStart()
        let e = editor!
        event("draft","I like the planet.")
        e.edit("I love the planet.")
        event("draft","I like the planet. More words.")
        expect(e.take.text == "I love the planet. More words.","editing while speaking")
        togglePause()
        settle("I like the planet. More words.")
        expect(paused && e.take.id == take.id,"pause drains into same session")
        simulateStart()
        event("draft","We kept the folder.")
        settle("We kept the folder.")
        expect(e.take.original == "I like the planet. More words. We kept the folder." && e.take.text.contains("love"),"resume preserves edits and original")
        togglePause()
        try await Task.sleep(for:.milliseconds(1250))
        expect(held && editor === e,"hold freezes countdown")
        togglePause()
        try await wait { editor == nil }
        expect(store.takes.count == 1 && store.takes[0].versions.count >= 2,"expiry saves without insertion")
        let original = store.takes[0]
        historyAction(original,original.current,"transform")
        let copy = editor!
        expect(copy.take.id != original.id && copy.take.text == original.current?.combined && copy.take.visibleRefs.isEmpty && !copy.speechActive,"transform from history isolates selected revision without prior references or mic")
        copy.panel?.settings?.close()
        copy.attach([context])
        copy.setPass(pass("requirements",.separate).rule,placement:.separate,deferRun:true)
        copy.retry()
        try await wait { !copy.isBusy }
        expect(copy.passes.first?.result == "**Clean** text." && copy.take.text == original.current?.combined && store.takes.first(where:{ $0.id == original.id })?.head == original.head,"new document leaves both history source and copy transcript intact")
        closeEditor()
        store.remove(copy.take.id)
        historyAction(original,original.versions.first,"branch")
        expect(editor?.take.current?.parent == original.versions.first?.id,"branch parent")
        closeEditor()
        var prepared = Take(source:"Fixture 2")
        prepared.attach([context])
        prepared.rewrite.when = .whole
        prepared.append.when = .whole
        openEditor(prepared,floating:true)
        simulateStart()
        event("draft","hello")
        settle("hello")
        holdClock()
        try await wait { self.editor?.isBusy == false }
        let active = editor!
        expect(active.take.text == "**Clean** text." && active.take.appendix == "- Phone the station","rewrite plus append")
        expect(active.panel!.insertion == "**Clean** text.\n\n- Phone the station", "default insertion includes additions")
        try await Task.sleep(for:.milliseconds(260))
        try sample(active.panel!.window, "overlay")
        func children(_ v: NSView) -> [NSView] { [v] + v.subviews.flatMap(children) }
        let styled = children(active.panel!.window.body).compactMap { $0 as? CopyingTextView }
            .first { $0.string.hasPrefix("Clean text.") && $0.copyMarkdown != nil }!
        var copied = ""
        active.panel?.copy = { copied = $0; return true }
        styled.setSelectedRange(NSRange(location: 0, length: styled.string.utf16.count))
        styled.copy(nil)
        expect(copied == "**Clean** text.\n\n- Phone the station", "formatted selection copies Markdown")
        active.request("make stronger",range:NSRange(location:0,length:9))
        try await wait { !active.isBusy }
        expect(active.take.text == "**Perfect** text.","scoped revision in its own conversation")
        active.undo(false)
        expect(active.take.text == "**Clean** text.","undo")
        active.undo(true)
        expect(active.take.text == "**Perfect** text.","redo")
        active.request("stale",range:NSRange(location:0,length:11))
        active.edit("Human revision.")
        try await wait { !active.isBusy }
        expect(active.take.text == "Human revision.","stale response cannot overwrite")
        closeEditor()
        var chunk = Take(source:"Fixture 3")
        chunk.attach([context])
        chunk.rewrite.when = .chunks
        chunk.rewrite.instruction = "chunk"
        openEditor(chunk,floating:true)
        simulateStart()
        let words = String(repeating:"xxxx ",count:15) + "xxxxx. A live tail with more than twenty four characters"
        event("draft",words)
        event("draft",words + " now")
        let canvas = children(editor!.panel!.window.body).compactMap { $0 as? CopyingTextView }
        try await wait { canvas.contains { $0.string.hasPrefix("Revised ") && !$0.string.contains("first") } }
        expect(editor!.take.text.hasPrefix("xxx"),"first streamed words visible before completion")
        try await wait { canvas.contains { $0.string.contains("Revised first") && !$0.string.contains("sentence.") } }
        expect(canvas.count == 1 && canvas[0].string.contains("live tail") && editor!.take.text.hasPrefix("xxx")
               && (canvas[0].layoutManager as? ReadingLight)?.passages.isEmpty == false,
               "one inline preview marks only the target, original stays intact")
        try sample(editor!.panel!.window,"inline")
        try await wait { self.editor?.take.text.hasPrefix("Revised first") == true }
        event("draft",words + " now and later")
        expect(editor?.take.text == "Revised first sentence. A live tail with more than twenty four characters now and later","progressive rewrite preserves later speech")
        event("error","fixture interruption")
        expect(editor?.panel?.visible == true,"interrupted draft stays visible")
        closeEditor()
        let flushed = await withCheckedContinuation { c in store.drain { c.resume(returning:$0) } }
        expect(flushed,"flush")
        let restored = TakeStore()
        restored.load()
        try await wait { restored.takes.count == 3 }
        expect(restored.takes.first(where:{$0.id == prepared.id})?.text == "Human revision.","edits restored")
        expect(restored.takes.first(where:{$0.id == chunk.id})?.interrupted == true,"interruption restored")
        showDrafts()
        try await Task.sleep(for:.milliseconds(300))
        expect(history?.panel.isVisible == true,"history visible")
        try sample(history!.panel, "history")
        history?.dismiss()
        func pass(_ label:String,_ placement:TakePlacement,_ frequency:Frequency = .whole) -> TakePass {
            TakePass(rule:TakeRule(name:label,when:frequency,system:TakeRule.editor,instruction:"test-" + label),placement:placement)
        }
        var correction = Take(source:"Across a pause")
        correction.attach([context])
        correction.passes = [pass("reconsider",.rewrite,.chunks)]
        openEditor(correction,floating:true)
        simulateStart()
        event("draft","Meet on Thursday.")
        editor!.activity(true,at:1600)
        editor!.activity(false,at:16000)
        try await wait { self.editor!.passes[0].cursor > 0 }
        editor!.activity(true,at:17000)
        settle("Meet on Thursday. Actually Friday.")
        holdClock()
        try await wait { self.editor?.isBusy == false }
        expect(editor!.take.text == "Meet on Friday." && editor!.take.original == "Meet on Thursday. Actually Friday.","quiet triggers a short thought and stop revisits its editable context")
        closeEditor()
        let apology = "I’m sorry, I can’t produce a cleaned version of this target."
        expect(ReplyCheck.declined(apology,target:"Meet on Thursday.") && ReplyCheck.declined("**I cannot** edit this.",target:"rough") &&
               !ReplyCheck.declined("I'm sorry, I can't make Thursday.",target:"um, I'm sorry I can't make Thursday") &&
               !ReplyCheck.declined("- Installer ships Friday",target:"We ship on Friday"),"an apology about the task is told apart from the author's own words")
        var declined = Take(source:"Declined")
        declined.attach([context])
        declined.passes = [pass("decline",.rewrite,.chunks)]
        openEditor(declined,floating:true)
        simulateStart()
        event("draft","Meet on Thursday.")
        editor!.activity(true,at:1600)
        editor!.activity(false,at:16000)
        try await wait { self.editor!.passes[0].cursor > 0 && !self.editor!.isBusy }
        expect(editor!.take.text == "Meet on Thursday." && !editor!.take.versions.contains { $0.text.contains("sorry") },"a declined reply never replaces the words it was given")
        editor!.activity(true,at:17000)
        settle("Meet on Thursday. Then lunch.")
        holdClock()
        try await wait { self.editor?.isBusy == false }
        expect(editor!.take.text == "Meet on Thursday. Then lunch." && !editor!.needsReview &&
               editor!.passes[0].cursor == editor!.take.text.utf16.count && !editor!.take.versions.contains { $0.text.contains("sorry") },
               "the stage moves past a declined passage and later speech survives")
        closeEditor()
        var joined = Take(source:"Joined")
        joined.attach([context])
        joined.passes = [pass("first",.rewrite,.chunks)]
        openEditor(joined,floating:true)
        simulateStart()
        event("draft","Alpha one is ready.")
        editor!.activity(true,at:1600)
        editor!.activity(false,at:16000)
        try await wait { self.editor!.passes[0].cursor > 0 && !self.editor!.isBusy }
        expect(editor!.take.text == "ALPHA ONE IS READY.","first transform released its sentence")
        editor!.setPass(pass("joined",.rewrite,.chunks).rule,placement:.rewrite)
        expect(editor!.passes.count == 2 && editor!.passes[1].cursor == editor!.passes[0].cursor && editor!.passes[1].cursor > 0,
               "a transform added while speaking starts where its stage has reached")
        editor!.activity(true,at:17000)
        settle("Alpha one is ready. Beta two follows.")
        holdClock()
        try await wait { self.editor?.isBusy == false }
        expect(editor!.take.text == "ALPHA ONE IS READY. BETA TWO FOLLOWS." && !editor!.needsReview,"both instructions reach one agent for new speech only")
        closeEditor()
        correction.passes = [pass("reconsider",.rewrite,.chunks),pass("copyedit",.rewrite,.sentences)]
        openEditor(correction,floating:true)
        simulateStart()
        event("draft","Meet on Thursday.")
        editor!.activity(true,at:1600)
        editor!.activity(false,at:16000)
        try await wait { self.editor!.passes[1].cursor > 0 }
        editor!.activity(true,at:17000)
        settle("Meet on Thursday. Actually Friday.")
        holdClock()
        try await wait { self.editor?.isBusy == false }
        expect(editor!.take.text == "Meet on FRIDAY.","downstream rewrite revisits the overlapping passage")
        closeEditor()
        correction.passes = [pass("frequency",.rewrite,.paragraphs)]
        openEditor(correction,floating:true)
        simulateStart()
        event("draft","A topic")
        editor!.activity(true,at:1600)
        editor!.activity(false,at:34000)
        try await wait { self.editor!.take.text == "Processed." }
        editor!.activity(true,at:35000)
        event("draft","A topic Another thought")
        expect(editor!.take.text == "Processed.\n\nAnother thought" && editor!.take.original == "A topic Another thought","long pause starts a paragraph without changing source")
        closeEditor()
        var seam = SpeechTail()
        seam.previous = "One two three. Next thought"
        seam.protectedEnd = 6
        seam.timing = [3200:13]
        seam.pendingTiming = [3200:19]
        var currentText = "First. Next thought"
        seam.revise("One three. Next thought today",in:&currentText)
        expect(currentText == "First. Next thought today","word timing survives an upstream deletion")
        let voices = VoiceHistory(minutes:1,rolling:false)
        func track(_ at:Int) throws {
            try voices.accept(Reading(kind:"model",text:"fixture",original:"",level:at))
            try voices.accept(Reading(kind:"signal",text:#"{"start":0,"end":3200,"data":{"track":0}}"#,original:"voice_tracks",level:at))
            try voices.accept(Reading(kind:"segment",text:"test",original:"test",level:at+3200))
        }
        try track(0)
        let mark = voices.clip(0..<3200,audio:false)!.marks[0]
        expect(voices.title(mark) == "Voice 1","voice starts anonymous")
        voices.name(mark.voiceKey!,as:"Host")
        try track(3200)
        let later = voices.clip(3200..<6400,audio:false)!.marks[0]
        expect(voices.title(mark) == "Host · Voice 1" && voices.title(later) == "Voice 2","track id reuse cannot inherit a name")
        let labels = VoiceHistory(minutes:1,rolling:false)
        try labels.accept(Reading(kind:"signal",text:#"{"start":0,"end":48000,"data":{"coverage":"settled","turns":[{"start":0,"end":48000,"speaker":{"cluster":0}}]}}"#,original:"turns",level:0))
        try labels.accept(Reading(kind:"segment",text:"test",original:"test",level:48000))
        let cluster = labels.clip(0..<48000,audio:false)!.marks[0]
        labels.referenceAudio = { Data(count:$0.count*2) }
        expect(labels.title(cluster).hasPrefix("Voice 1") && labels.reference(cluster.voiceKey!)?.samples.count == 96000,"settled anonymous turn offers a reference without manual trimming")
        try labels.accept(Reading(kind:"signal",text:#"{"start":16000,"end":32000,"data":{"turns":[{"start":16000,"end":32000,"speaker":{"cluster":1}}]}}"#,original:"turns",level:0))
        expect(labels.reference(cluster.voiceKey!) == nil,"overlapping voices cannot supply a clean two-second sample")
        var staged = Take(source:"Live stages")
        staged.attach([context])
        var heading = pass("heading",.rewrite,.paragraphs)
        heading.paragraphCount = 3
        var points = pass("per-group",.after,.paragraphs)
        points.paragraphCount = 3
        staged.passes = [pass("accept",.after,.sections),heading,points,pass("funny",.rewrite,.chunks),pass("tidy",.rewrite,.chunks),pass("email",.separate),pass("plan",.separate)]
        openEditor(staged,floating:true)
        simulateStart()
        let stagedRaw = "rough first sentence has enough words to get started.\n\nrough second.\n\nrough third.\n\nrough fourth."
        event("draft",stagedRaw)
        event("draft",stagedRaw+" More")
        try await wait { editor?.take.text.hasPrefix("## First") == true }
        expect(editor?.take.appendix == "- Group First","three cleaned paragraphs released as one live heading and addition")
        settle(stagedRaw+" More")
        holdClock()
        let stagedEditor = editor!
        try await wait { !stagedEditor.isBusy }
        expect(stagedEditor.take.text.contains("## Last") && stagedEditor.take.original == stagedRaw+" More" && !stagedEditor.take.text.contains("rough"),"finish flushes the short group through the same live rules")
        expect(stagedEditor.passes[0].result == "- Accept First\n\n- Accept Last" && stagedEditor.passes[2].result == "- Group First\n\n- Group Last","section and paragraph outputs each emitted exactly once")
        expect(stagedEditor.passes.suffix(2).map(\.result) == ["An email","A plan"] && tryRoundTrip(stagedEditor.take),"parallel barrier requires both versions to start against one processed transcript")
        closeEditor()
        var many = Take(source:"Pipeline")
        many.attach([context])
        many.passes = [pass("clean",.rewrite),pass("series",.rewrite),pass("independent",.separate),
                       pass("above",.before),pass("points",.after),pass("tasks",.after)]
        openEditor(many,floating:true)
        simulateStart()
        event("draft","rough")
        settle("rough")
        holdClock()
        let run = editor!
        try await wait { !run.isBusy }
        expect(run.take.text == "# Clean text" && run.take.original == "rough", "one combined document pass and original")
        expect(run.passes[2].result == "Natural version", "independent version uses cleaned transcript")
        expect(run.panel!.insertion == "**Brief**\n\n# Clean text\n\n- Key point\n\n- [ ] Task" &&
               run.panel!.insertion == run.take.current?.combined,"above and two below persist in order")
        try await Task.sleep(for:.milliseconds(200))
        try sample(run.panel!.window,"many")
        expect(tryRoundTrip(run.take),"combined and independent versions survive storage")
        let completed = run.passes
        run.toggleProcessing(adding:true)
        expect(run.panel!.insertion == "# Clean text" && tryRoundTrip(run.take),"disabled additions excluded without reverting cleanup")
        run.toggleProcessing(adding:true)
        expect(!run.isBusy && run.passes == completed && run.panel!.insertion == run.take.current?.combined,"restoring completed sections needs no new turn")
        run.edit("Changed details.")
        try await wait { !run.isBusy }
        expect(run.take.combined == "Revised brief\n\nChanged details.\n\n- Key point\n\n- [ ] Task","after editing regenerate each addition exactly once")
        expect(run.passes[2].result == "Updated version","independent version updated from current draft")
        closeEditor()
        for timing in [Frequency.sentences,.paragraphs] {
            var unit = Take(source:timing.rawValue)
            unit.attach([context])
            unit.passes = [pass("frequency",.rewrite,timing)]
            openEditor(unit,floating:true)
            simulateStart()
            let phrase = timing == .sentences ? "Yes. Hi" : "Yes. Hi.\n\nNext"
            event("draft",phrase)
            event("draft",phrase + " there")
            try await wait { self.editor!.take.text.hasPrefix("Processed.") }
            expect(editor!.take.text == (timing == .sentences ? "Processed. Hi there" : "Processed.\n\nNext there"), timing.rawValue)
            event("error","stop")
            closeEditor()
        }
        let folder = URL(fileURLWithPath:ProcessInfo.processInfo.environment["XDG_STATE_HOME"]!)
        func calls() throws -> [String] {
            try FileManager.default.contentsOfDirectory(at:folder,includingPropertiesForKeys:nil)
                .filter { $0.pathExtension == "turn" }.map { try String(contentsOf:$0,encoding:.utf8) }
        }
        var failures = 0
        var destination = 0
        var inserted = [String]()
        insertionDestination = {
            let address = destination
            return { text in
                guard address == destination else { return false }
                inserted.append(text)
                return true
            }
        }
        let captureTarget = insertionDestination
        var quick = Take(source:"One tap")
        quick.passes = []
        openEditor(quick,floating:true)
        simulateStart()
        event("draft","Keep this text.")
        editor!.panel!.showOperations()
        expect(editor!.panel!.isInteracting,"controls open before explicit insert")
        performShortcut(.finishInsert)
        expect(pendingInsert != nil,"queued with controls open")
        event("final","Keep this text.")
        expect(inserted == ["Keep this text."] && editor == nil,"explicit insertion survives already open controls")
        inserted.removeAll()
        openEditor(quick,floating:true)
        simulateStart()
        settle("Retry me.")
        insertionDestination = { nil }
        performShortcut(.insertOnly)
        expect(editor != nil && pendingInsert == nil && lastAlert != nil,"unavailable destination explains why instead of a paused ring")
        insertionDestination = captureTarget
        performShortcut(.insertOnly)
        expect(inserted == ["Retry me."] && editor == nil,"one-key retry without copying")
        inserted.removeAll()
        inserted.removeAll()
        openEditor(quick,floating:true)
        simulateStart()
        event("draft","Before pause.")
        performShortcut(.gesture)
        expect(phase == .finishing && pausing,"single tap pauses")
        event("final","Before pause.")
        performShortcut(.gesture)
        expect(!paused && editor?.speechActive == true,"single tap resumes")
        capture = VoiceHistory(minutes:15,rolling:false)
        phase = .listening
        syncShortcuts()
        event("draft","After pause.")
        performShortcut(.finishInsert)
        destination += 1
        performShortcut(.insertOnly)
        event("final","After pause.")
        expect(inserted.count == 1 && inserted[0].contains("After pause.") && editor == nil,"latest explicit insert rebinds once")
        inserted.removeAll()
        var stuck = Take(source:"Rapid edit")
        stuck.attach([context])
        stuck.text = "First draft"
        stuck.original = stuck.text
        stuck.interrupted = false
        stuck.passes = [pass("points",.after)]
        openEditor(stuck,floating:true)
        let rapid = editor!
        rapid.edit("Pasted revision.")
        rapid.setPass(pass("tasks",.after).rule,placement:.after,deferRun:true)
        expect(!rapid.isBusy && rapid.take.text == "Pasted revision.","changing operations during edit debounce leaves Run available")
        rapid.retry()
        try await wait { !rapid.isBusy }
        expect(rapid.take.combined == "Pasted revision.\n\n- Key point\n\n- [ ] Task","explicit run after paste finishes with both additions")
        closeEditor()
        var partial = Take(source:"One missing addition")
        partial.attach([context])
        partial.text = "Mixed result"
        partial.original = partial.text
        partial.interrupted = false
        partial.passes = [pass("points",.after),pass("tasks",.after),pass("separate",.separate)]
        openEditor(partial,floating:true)
        let mixed = editor!
        mixed.retry()
        try await wait { !mixed.isBusy }
        expect(mixed.needsReview && mixed.take.combined == "Mixed result\n\n- Key point","one missing part keeps the other complete output")
        expect(mixed.passes.last?.result == "**Clean** text." && countdownEnd == nil,"missing addition does not block a separate version or trigger automatic insertion")
        mixed.retry()
        try await wait { !mixed.isBusy }
        expect(!mixed.needsReview && mixed.take.combined == "Mixed result\n\n- Key point\n\n- [ ] Task","retry requests only the omitted part")
        closeEditor()
        for (words,expected) in [("Keep my Thursday meeting.","Keep my Thursday meeting.\n\n- Thursday meeting"),
                                 ("Keep my Friday meeting.","Friday meeting.")] {
            var paired = Take(source:"One declined part")
            paired.attach([context])
            paired.original = words
            paired.text = words
            paired.interrupted = false
            paired.passes = [pass("clean",.rewrite),pass("points",.after)]
            openEditor(paired,floating:true)
            let session = editor!
            session.retry()
            try await wait { !session.isBusy }
            expect(session.needsReview && session.take.combined == expected && session.panel?.insertion == expected &&
                   session.take.original == words && countdownEnd == nil,
                   "a refusal inside a grouped reply stays out of the draft and insertion, valid sibling survives · " + words)
            closeEditor()
        }
        var question = Take(source:"Question")
        question.attach([context,TakeReference(title:"Extra",text:"second exhibit",origin:"fixture")])
        question.passes = []
        openEditor(question,floating:true)
        holdClock()
        editor!.act("Check the ticket")
        try await wait { editor?.isBusy == false }
        expect(held && editor!.take.text == "**Clean** text." && editor!.take.original == "Check the ticket","Reader action uses both sources and holds the answer for review")
        closeEditor()
        let previousAuto = UserDefaults.standard.object(forKey:"insertAtZero")
        UserDefaults.standard.set(true,forKey:"insertAtZero")
        for moved in [false,true] {
            let take = Take(source:"Auto")
            openEditor(take,floating:true)
            simulateStart()
            inserted.removeAll()
            settle("Automatic")
            try await wait { countdownEnd != nil }
            if moved { destination += 1 }
            try await wait { editor == nil || held }
            expect(moved ? (inserted.isEmpty && held) : (inserted == ["Automatic"] && editor == nil),"automatic insertion checks destination changed=\(moved)")
            if editor != nil { closeEditor() }
        }
        UserDefaults.standard.set(previousAuto,forKey:"insertAtZero")
        for test in ["spacing","word","accepted","late"] {
            var pending = Take(source:"Progressive")
            pending.attach([context])
            pending.passes = [pass("turn",.rewrite,.chunks)]
            openEditor(pending,floating:true)
            simulateStart()
            inserted.removeAll()
            let active = editor!
            let first = "Um, Please send the revision to the blue station."
            event("draft",first + " Some")
            event("draft",first + " Some more")
            let views = children(active.panel!.window.body).compactMap { $0 as? CopyingTextView }
            try await wait { views.contains { $0.string.hasPrefix("Please send") } }
            if test == "accepted" { try await wait { !active.isBusy } }
            toggle()
            if test != "late" { toggle() }
            let phrase = test == "word" ? first.replacingOccurrences(of:"blue",with:"green")
                : first.replacingOccurrences(of:"Please send",with:"Please  send")
            let final = phrase + " Some more words."
            settle(final)
            try await wait { !active.isBusy }
            if test == "late" { toggle() }
            let result = test == "word" ? "Please send the revision to the green station. Some more words."
                : "Please send the revision to the blue station. Some more words."
            let good = inserted == [result] && active.take.original == final &&
                active.take.current?.combined == result && active.take.combined == result
            print(good ? "ok" : "FAILED","live insertion",test,inserted)
            if !good { failures += 1 }
            if editor != nil { closeEditor() }
        }
        for test in ["tail","final","during","moved","pause","error","edited","cancel","repeat","stop","partial","echo","interrupt","expiry","immediate"] {
            let before = try calls().count
            var pending = Take(source:"Finish " + test)
            pending.attach([context])
            pending.passes = [pass(test == "error" ? "refuse" : test == "partial" ? "delay-partial" : test == "echo" ? "delay-echo" : "delay",.rewrite,(test == "tail" || test == "during") ? .sentences : .whole)]
            if test == "during" { pending.passes?.append(pass("points",.after)) }
            openEditor(pending,floating:true)
            simulateStart()
            inserted.removeAll()
            let words = test == "tail" ? "One. Two. Three. Four." : "rough"
            event("draft",words)
            if test == "final" { finishShortcut(insert:true) }
            else { toggle() }
            if ["interrupt","expiry"].contains(test) { toggle() }
            if test == "final" { expect(pendingInsert != nil,"finish shortcut arms insertion before final words") }
            if test == "expiry" {
                expect(pendingInsert != nil,"early press armed")
                try await Task.sleep(for:.milliseconds(15_300))
                expect(pendingInsert != nil,"request survives a slow final transcript")
            }
            let active = editor!
            if test == "tail" {
                let done = active.ready
                active.ready = { [weak self] success in
                    done?(success)
                    let at = DispatchTime.now().uptimeNanoseconds
                    guard self?.countdownEnd != nil,
                          let str = try? String(contentsOf:folder.appendingPathComponent("reply.time"),encoding:.utf8),
                          let sent = UInt64(str) else { fatalError("Missing reply or clock") }
                    print("Final reply write to clock callback return, ms",Double(at-sent)/1e6)
                }
            }
            let start = ContinuousClock.now
            if test == "interrupt" { event("error","lost voice") }
            else { settle(words) }
            if !["final","tail","error","interrupt","expiry"].contains(test) {
                let views = children(active.panel!.window.body).compactMap { $0 as? CopyingTextView }
                try await wait { views.contains { $0.string.contains("Refined rough") } }
                toggle()
                if test == "partial" { try Data().write(to:folder.appendingPathComponent("seen-partial")) }
                if test == "repeat" { toggle() }
                if test == "stop" { active.stopProcessing() }
                if test == "immediate" { insertDraftNow() }
                if test == "moved" { destination += 1 }
                if test == "pause" { togglePause() }
                if test == "edited" { active.edit("Hand edit") }
                if test == "cancel" { pause() }
            }
            try await wait { !active.isBusy }
            let elapsed = start.duration(to:.now)
            if test == "tail" { expect(countdownEnd != nil, "clock active after cleanup") }
            if ["error","partial","echo","stop","interrupt"].contains(test) {
                expect(inserted.isEmpty && editor === active && countdownEnd == nil, "failure blocks automatic insertion " + test)
            }
            if ["tail","error","partial","echo","stop","interrupt"].contains(test) { toggle() }
            let count = try calls().count - before
            let expected: [String] = switch test {
            case "during": ["Refined rough\n\n- Key point"]
            case "tail": ["Refined One. Refined Two. Refined Three. Refined Four."]
            case "error","partial","echo","stop","interrupt","immediate": [words]
            case "final","repeat","expiry": ["Refined " + words]
            default: []
            }
            let ok = inserted == expected && (test != "tail" || count == 4) &&
                (test != "edited" || active.take.text == "Hand edit") &&
                (!["error","partial","echo","stop","interrupt"].contains(test) || editor == nil) &&
                (test != "pause" || held && pendingInsert == nil)
            print(ok ? "ok" : "FAILED","finish",test,elapsed,"slow turns",count,"inserted",inserted)
            if !ok { failures += 1 }
            if test == "edited" {
                active.retry()
                try await wait { !active.isBusy }
                expect(active.take.text == "Refined Hand edit" && active.take.original == words,"retry uses the manual draft and leaves recognition intact")
            }
            if editor != nil { closeEditor() }
        }
        for test in ["add", "speech", "hand", "earlier", "timing"] {
            var take = Take(source:"Race " + test)
            take.attach([context])
            take.passes = [pass("delay",.rewrite,.sentences)]
            openEditor(take,floating:true)
            simulateStart()
            let e = editor!
            let views = children(e.panel!.window.body).compactMap { $0 as? CopyingTextView }
            let first = "Amber \(test)."
            let before = try calls().count
            event("draft",first + " Next")
            event("draft",first + " Next bit")
            try await wait { views.contains { $0.string.contains("Refined Amber") } }
            var source = first + " Next bit."
            var prefix = "Refined " + first
            switch test {
            case "add":
                e.setPass(pass("points",.after).rule,placement:.after)
                e.setPass(pass("tasks",.after).rule,placement:.after)
            case "timing":
                var updated = e.passes[0].rule
                updated.when = .paragraphs
                e.setPass(updated,placement:.rewrite,id:e.passes[0].id)
            case "speech":
                source = "Azure speech. Next bit."
                prefix = "Refined Azure speech."
            case "hand":
                views.first!.editAtCaret?(NSRange(location:0,length:0))
                guard let typing = e.panel!.window.firstResponder as? NSTextView, typing.isEditable else {
                    fatalError("Formatted draft did not accept typing")
                }
                typing.insertText("Violet", replacementRange:NSRange(location:0,length:5))
                expect(e.take.text == "Violet hand. Next bit","live typing during a rewrite")
                prefix = "Violet hand."
            default:
                event("draft",source)
                event("draft",source + " ")
                try await wait { views.contains { $0.string.contains("Refined Next") } }
                e.edit("Blue. Next bit. ")
                prefix = "Blue."
                source += " "
            }
            settle(source)
            holdClock()
            try await wait { !e.isBusy }
            let count = try calls().count - before
            let good = e.take.text.trimmingCharacters(in:.whitespaces) == prefix + " Refined Next bit." &&
                count == (test == "speech" ? 3 : 2) && (test != "add" || e.take.appendix == "- Key point\n\n- [ ] Task")
            print(good ? "ok" : "FAIL",test,"turns",count,"result",e.take.text,"notes",e.take.appendix)
            if test == "timing" { expect(e.passes[0].rule.when == .paragraphs,"new cadence survives older response") }
            if !good { failures += 1 }
            closeEditor()
        }
        expect(failures == 0,"live corrections and settings races")
        let savedDefaults = UserDefaults.standard.data(forKey:TakePresets.key)
        defer { UserDefaults.standard.set(savedDefaults,forKey:TakePresets.key) }
        let examples = TakeRule.examples
        expect(examples.count >= 13 && Set(TakePresets.all.map(\.key)).count == TakePresets.all.count,"bundled library loaded with unique keys")
        for rule in examples {
            let roundTrip = try TakeRule.importing(rule.markdown)
            expect(rule == roundTrip && TakePresets.problem(rule,replacing:rule.name) == nil, "portable " + rule.name)
        }
        var composed = examples.first { $0.name == "Clarify" }!
        let extraction = examples.first { $0.name == "Extract" }!
        composed.include(extraction)
        expect(composed.system.hasSuffix(extraction.system) && composed.instruction == extraction.instruction && !composed.prompt(speech:true,linked:true).contains(extraction.instruction),"combine preserves guidance boundary")
        var invalid = composed
        invalid.system = String(repeating:"a",count:32768)
        expect(TakePresets.problem(invalid,replacing:invalid.name) != nil,"combined system budget includes format")
        var guided = TakeRule.clean
        guided.instruction = "Preserve all measurements."
        guided.system = "Station editor."
        TakePresets.save(guided,replacing:guided.name)
        let revised = TakePresets.rules.first { $0.name == guided.name }!
        expect(revised == guided,"system and guidance remain distinct")
        var fixtureDraft = Take(source:"Test")
        fixtureDraft.rewrite = revised
        fixtureDraft.rewrite.when = .whole
        fixtureDraft.attach([context])
        openEditor(fixtureDraft,floating:true)
        let prefs = UserDefaults.standard
        let settingKeys = ["rewriteModel","rewriteAdaptive","rewriteBudget","rewriteTokens"]
        let prior = settingKeys.map { prefs.object(forKey:$0) }
        defer { for (key,value) in zip(settingKeys,prior) { prefs.set(value,forKey:key) } }
        for key in settingKeys { prefs.removeObject(forKey:key) }
        var env = [String:String]()
        TransformationSettings.apply(to:&env)
        expect(env.isEmpty,"default transformation leaves thinking settings alone")
        prefs.set("opus",forKey:"rewriteModel")
        prefs.set("on",forKey:"rewriteAdaptive")
        prefs.set("custom",forKey:"rewriteBudget")
        prefs.set(8192,forKey:"rewriteTokens")
        editor!.chooseModel("sonnet")
        simulateStart()
        event("draft","A measurement.")
        settle("A measurement.")
        holdClock()
        try await wait { self.editor?.isBusy == false }
        let version = editor!.take.versions.last { $0.title == "Clean" }
        expect(version?.system == revised.prompt(speech:false,linked:false) && version?.instruction == guided.instruction,"history stores effective system and separate guidance")
        closeEditor()
        var first = TakePass(rule:revised,placement:.rewrite)
        first.rule.when = .sentences
        first.result = "Must stay in this draft"
        TakePresets.use([first,TakePass(rule:TakeRule.points,placement:.after)])
        let saved = TakePresets.sequence!
        expect(saved.count == 2 && saved[0].result.isEmpty && saved[0].rule.when == .sentences && saved[1].placement == .after,"saved operations exclude dictation contents")
        TakePresets.remember("Measurements")
        TakePresets.use(nil)
        expect(TakePresets.sequence(named:"Measurements")?.map(\.rule) == saved.map(\.rule) && TakePresets.sequence == nil,"profile resolves the saved steps without changing defaults")
        phase = .idle
        let oldFloating = preferences.floating
        let oldStream = preferences.stream
        preferences.floating = true
        preferences.stream = false
        useProfile(ShortcutProfile(kind:.field))
        expect(!floatingTake && liveText && cursorStreaming && skipRewrite && rewrite == nil && editor?.passes.isEmpty == true,"field shortcut bypasses all edits and forces live delivery")
        closeEditor()
        expect(!liveText && preferences.floating,"field shortcut leaves delivery defaults alone")
        preferences.floating = false
        useProfile(ShortcutProfile(kind:.draft,arrangement:"Measurements",model:"sonnet"))
        expect(floatingTake && editor?.passes.map(\.rule) == saved.map(\.rule) && editor?.take.modelOverride == "sonnet","draft shortcut applies only its own arrangement and editing model")
        closeEditor()
        expect(!preferences.floating && TakePresets.sequence == nil,"draft shortcut keeps defaults")
        performShortcut(.directField)
        expect(directField && liveText && !floatingTake && skipRewrite,"direct launch streams without edits")
        closeEditor()
        performShortcut(.fieldAtStop)
        expect(directField && !liveText && !floatingTake && skipRewrite,"field at stop skips live updates and edits")
        closeEditor()
        performShortcut(.cleanDraft)
        expect(floatingTake && editor?.passes.first?.rule.when == .chunks,"live clean uses chunks")
        simulateStart()
        event("draft","First sentence.")
        expect(keys.context == .speaking,"recording shortcuts active")
        performShortcut(.startOnly)
        expect(phase == .listening,"repeated Start cannot stop")
        performShortcut(.disableEdits)
        expect(editor?.passes.allSatisfy { $0.rule.when == .off } == true,"disable edits during capture")
        performShortcut(.pauseOnly)
        performShortcut(.pauseOnly)
        event("final","First sentence.")
        performShortcut(.pauseOnly)
        expect(paused && phase == .idle && keys.context == .paused,"repeated Pause cannot resume")
        performShortcut(.resumeOnly)
        performShortcut(.resumeOnly)
        expect(!paused && editor?.speechActive == true,"resume speech")
        // The fixture cuts off begin() before capture opens, including on resume.
        capture = VoiceHistory(minutes:15,rolling:false)
        phase = .listening
        syncShortcuts()
        event("draft","Second thought.")
        performShortcut(.finish)
        performShortcut(.finish)
        expect(phase == .finishing && keys.context == .finishing && pendingInsert == nil,"repeated Stop cannot insert")
        let finalAt = ContinuousClock.now
        event("final","Second thought.")
        expect(phase == .idle && editor?.isBusy == false && countdownEnd != nil,"no edits ready on final event")
        expect(keys.context == .review,"review bindings available on final")
        print("final to ready without edits",finalAt.duration(to:.now))
        inserted.removeAll()
        performShortcut(.insertOnly)
        performShortcut(.insertOnly)
        expect(inserted.count == 1 && editor == nil && inserted[0].contains("First sentence.") && inserted[0].contains("Second thought."),"insert both parts once")
        expect(keys.context == .idle,"start bindings restored after insertion")
        preferences.stream = oldStream
        preferences.floating = oldFloating
        TakePresets.recall("Measurements")
        expect(TakePresets.sequence?.map(\.rule) == saved.map(\.rule),"arrangement restores prompts and timing")
        TakePresets.use(nil)
        TakePresets.restore(guided.name)
        expect(TakePresets.rules.contains(TakeRule.clean),"restore built-in instruction")
        let fixture = "# Along the river\n\nThe old railway follows the water for the first four miles. At the fork, take the path through the gardens.\n\n## What to bring\n\n- A map of the valley\n- A warm coat\n- Something for lunch"
        let shelf = workspace
        shelf.draft = { fixture }
        try await wait { shelf.contexts.ready }
        shelf.perform(.lastDraft)
        let sheet = NSApp.windows.compactMap { $0 as? WorkspacePanel }.first { $0.title == "Reader" }!
        openEditor(Take(source:"Layout"),floating:true)
        simulateStart()
        let draft = editor!.panel!.window
        event("draft","I remember that walk.")
        try await Task.sleep(for:.milliseconds(350))
        let dockKey = "workspace.floatingDictation.dock"
        let previousDock = UserDefaults.standard.object(forKey:dockKey)
        defer { UserDefaults.standard.set(previousDock,forKey:dockKey) }
        draft.dockAt(4)
        try await Task.sleep(for:.milliseconds(200))
        let start = draft.frame
        try sample(draft,"short")
        UserDefaults.standard.set(6,forKey:dockKey)
        NotificationCenter.default.post(name:.draftDockChanged,object:nil)
        draft.contentView!.layoutSubtreeIfNeeded()
        let inputPane = children(draft.body).compactMap { $0 as? NSTextView }.first { $0.isEditable }!.enclosingScrollView!
        let shortPane = inputPane.convert(inputPane.bounds,to:nil)
        let edgeFrame = draft.frame
        let screen = draft.screen!.visibleFrame
        let readerScreen = sheet.screen!.visibleFrame
        let defaults = UserDefaults.standard
        let behaviour = defaults.object(forKey:"draftBehaviour")
        defaults.set("desktop",forKey:"draftBehaviour")
        NotificationCenter.default.post(name:.sheetBehaviourChanged,object:nil)
        expect(!draft.collectionBehavior.contains(.canJoinAllSpaces),"desktop lock applies live")
        defaults.set("away",forKey:"draftBehaviour")
        NotificationCenter.default.post(name:.sheetBehaviourChanged,object:nil)
        expect(draft.collectionBehavior.contains(.canJoinAllSpaces),"outside-click mode follows desktops")
        defaults.set(behaviour,forKey:"draftBehaviour")
        NotificationCenter.default.post(name:.sheetBehaviourChanged,object:nil)
        expect(draft.contentView!.subviews.contains(where:{ $0.toolTip == "Drag to resize" && $0.frame.minX == 0 }),"dictation resize edge faces inward")
        expect(edgeFrame.maxX == screen.maxX && edgeFrame.minY == screen.minY && edgeFrame.maxY == screen.maxY && shortPane.maxY < 110, "short draft sits at foot of right edge")
        event("draft","I remember that walk. The bridge was closed when we got to the fork, so we went the long way home.\n\nWe stopped to watch a pair of swallows feeding under the eaves. By the time we turned back the tide was coming in.\n\nCan we take the same path again on Sunday?")
        try await Task.sleep(for:.milliseconds(350))
        let longPane = inputPane.convert(inputPane.bounds,to:nil)
        expect(draft.frame == edgeFrame && longPane.minY == shortPane.minY && longPane.maxY > shortPane.maxY, "words rise inside fixed right edge")
        toggleTakePanel()
        expect(!draft.presented && editor != nil, "hide live overlay without ending take")
        let overflow = String(repeating:"A long line runs across the desk. The train is late.\n",count:140) + "Last words."
        event("draft",overflow)
        expect(!draft.presented,"incoming speech stays hidden")
        toggleTakePanel()
        expect(draft.presented && (inputPane.documentView as! NSTextView).string == overflow,"reveal speech received while hidden")
        try await Task.sleep(for:.milliseconds(350))
        func checkBottom(_ pane:NSScrollView, _ side:String) {
            draft.contentView?.layoutSubtreeIfNeeded()
            let frame = pane.convert(pane.bounds,to:nil)
            let text = pane.documentView as! NSTextView
            let last = text.layoutManager!.usedRect(for:text.textContainer!).maxY + text.textContainerOrigin.y
            print("overflow",side,draft.frame,frame,pane.documentVisibleRect,"last",last)
            expect(draft.frame.minY == screen.minY && frame.minY >= 22 && frame.minY <= 60 && frame.maxY <= draft.frame.height,"controls and text inside "+side)
            expect(pane.documentVisibleRect.minY > 0 && pane.documentVisibleRect.maxY >= last - 1,"last line visible in "+side)
        }
        expect(draft.frame == edgeFrame,"same screen and edge on reveal")
        checkBottom(inputPane,"right edge")
        draft.dockAt(4)
        try await Task.sleep(for:.milliseconds(250))
        checkBottom(inputPane,"lower right")
        expect(sheet.frame.minX == readerScreen.minX && sheet.frame.height == readerScreen.height, "Reader at left edge")
        print("start/end",start,draft.frame,screen)
        expect(start.minY == draft.frame.minY && draft.frame.height > start.height && start.maxX == screen.maxX && start.minY == screen.minY, "draft rises from lower right")
        for panel in [draft,sheet] {
            let glass = children(panel.contentView!).compactMap { $0 as? NSVisualEffectView }.first!
            expect(glass.blendingMode == .behindWindow && glass.state == .active && !panel.hasShadow,
                   panel.title + " uses active behind-window material")
        }
        try sample(sheet, "sheet")
        editor?.panel?.presentMarkdown()
        try await Task.sleep(for:.milliseconds(200))
        let formatted = draft.body.arrangedSubviews.compactMap { $0 as? NSScrollView }.first { !$0.isHidden }!
        expect(formatted !== inputPane,"formatted pane active")
        checkBottom(formatted,"formatted")
        let paperclip = editor!.panel!.attachments
        paperclip.addClipboard("The first note",protected:false)
        paperclip.addClipboard("The second note",protected:false)
        let attachments = editor!.take.visibleRefs
        expect(attachments.map(\.title) == ["Clipboard 1","Clipboard 2"] && attachments.map(\.text) == ["The first note","The second note"] && attachments[0].id != attachments[1].id,"clipboard snapshots remain distinct")
        try sample(draft, "live")
        editor!.setPass(TakeRule(name:"Key points",when:.whole,system:TakeRule.editor,instruction:"test-points"),placement:.after)
        editor!.setPass(TakeRule(name:"Tasks",when:.whole,system:TakeRule.editor,instruction:"test-tasks"),placement:.after)
        let sections = editor!.passes.filter { $0.placement.added }
        editor!.toggleProcessing(adding:true)
        expect(editor!.passes.filter { $0.placement.added }.allSatisfy { $0.rule.when == .off },"one click disables both sections")
        editor!.toggleProcessing(adding:false)
        expect(editor!.passes.contains { !$0.placement.added && $0.rule.when != .off },"one click enables cleanup")
        editor!.toggleProcessing(adding:true)
        expect(editor!.passes.filter { $0.placement.added } == sections,"one click restores section timing and identity")
        editor!.toggleProcessing(adding:false)
        expect(editor!.passes.filter { !$0.placement.added }.allSatisfy { $0.rule.when == .off } && editor!.passes.filter { $0.placement.added } == sections, "switches operate independently")
        editor!.panel!.showOperations()
        try await wait { editor?.panel?.settings?.isShown == true }
        try await Task.sleep(for:.milliseconds(250))
        if let controls = editor?.panel?.settings?.contentViewController?.view.window {
            try sample(controls,"controls")
            let size = controls.frame.size
            let bounds = controls.screen!.visibleFrame
            editor!.setPass(pass("above",.before).rule,placement:.before)
            try await Task.sleep(for:.milliseconds(350))
            expect(controls.frame.size == size && bounds.contains(controls.frame),"operations stay on-screen while sections change")
            expect(controls.frame.width > 450 && controls.frame.height > 245, "quick controls open during speech")
        } else { fatalError("missing quick controls") }
        editor?.panel?.settings?.close()
        sheet.dismiss()
        closeEditor()
        let heightKey = "workspace.floatingDictation.height"
        let savedHeight = UserDefaults.standard.object(forKey:heightKey)
        UserDefaults.standard.set(350.0,forKey:heightKey)
        defer { UserDefaults.standard.set(savedHeight,forKey:heightKey) }
        openEditor(Take(source:"Height"),floating:true)
        simulateStart()
        event("draft","Short.")
        try await Task.sleep(for:.milliseconds(350))
        let tall = editor!.panel!.window
        let raw = children(tall.body).compactMap { $0 as? NSTextView }.first { $0.isEditable }!
        let pane = raw.enclosingScrollView!
        let rect = pane.convert(pane.bounds,to:nil)
        print("Manual floor",tall.frame.height,"text pane",rect)
        expect(tall.frame.height == 350 && rect.minY < 60 && rect.maxY < 110,"one line stays at bottom after manual resize")
        closeEditor()
        print("Session trial passed")
    }
}
SWIFT
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors \
    -module-cache-path ../target/swift-modules "$@" "$dir/Session.swift" -o "$dir/trial"
state=$(mktemp -d "$PWD/$dir/state-XXXXXX")
result=$(env XDG_STATE_HOME="$state" XDG_CONFIG_HOME="$state" KKS_REWRITE_CMD="$PWD/$dir/trial" "$dir/trial") || { echo "$result"; exit 1; }
echo "$result"
case "$result" in *"Session trial passed"*) ;; *) exit 1 ;; esac
