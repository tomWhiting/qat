import AppKit

// Run only in the disposable RewriteTrial bundle. No microphone or destination field.
@main @MainActor
final class RewriteTrial: NSObject, NSApplicationDelegate {
    static func main() {
        guard Bundle.main.bundleIdentifier == "au.ablative.kks.rewrite.trial",
              ProcessInfo.processInfo.environment["KKS_REWRITE_CMD"]?.hasSuffix("/dictation-rewrite-fixture.sh") == true
        else { exit(2) }
        alarm(62)
        let app = NSApplication.shared
        let owner = RewriteTrial()
        app.delegate = owner
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(owner) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        Task {
            do { try await run(); exit(0) }
            catch { print(error); exit(1) }
        }
    }

    func run() async throws {
        let user = UserDefaults.standard
        let keys = [TakePresets.key,"fieldTransformation","speechMode"]
        keys.forEach { user.removeObject(forKey:$0) }
        defer { keys.forEach { user.removeObject(forKey:$0) } }
        let modes = ["dictation", "full", "summary", "key-points"]
        let data = try Helper.collect("kks-reader", arguments: ["desktop-prompts"], limit: 65536)
        let defaults = try JSONDecoder().decode([String: RewritePrompt].self, from:data)
        precondition(Set(defaults.keys) == Set(modes))
        for mode in modes {
            let prompt = RewritePrompt(system:"Only custom \(mode)", task:mode == "dictation" ? "" : "Custom task")
            user.set(try JSONEncoder().encode(prompt), forKey: RewritePrompt.key(mode))
        }
        user.set("off",forKey:"rewriteAdaptive")
        user.set("custom",forKey:"rewriteBudget")
        user.set(6172,forKey:"rewriteTokens")
        user.set("custom-test",forKey:"rewriteModel")
        defer {
            for mode in modes { user.removeObject(forKey:RewritePrompt.key(mode)) }
            for key in ["rewriteModel","rewriteAdaptive","rewriteBudget","rewriteTokens"] { user.removeObject(forKey:key) }
        }
        for mode in [ReadingMode.full,.summary,.points] {
            let r = ShelfReader()
            var spoken = "", error: String?
            r.line = { text, refs in
                precondition(refs == [NSRange(location:0,length:6)])
                spoken = text
            }
            r.ended = { error = $0 }
            try r.start(Material("Hello.",from:"test"), passage:nil, mode:mode)
            for _ in 0..<220 where spoken.isEmpty && error == nil { try await Task.sleep(for:.milliseconds(25)) }
            r.stop()
            guard spoken == mode.rawValue + "." else { throw WorkspaceError(error ?? "Missed custom " + mode.rawValue) }
        }
        print("Three speech modes received distinct full replacements.")
        var shared = TakeRule(name:"Brief me",system:"Focus on decisions.\n\n## Guidance\n\nUse specific evidence.", instruction:"Keep dates.",scope:.both,detail:"A short brief")
        let roundTrip = try TakeRule.importing(shared.markdown)
        precondition(roundTrip == shared)
        precondition((try? TakeRule.importing("Not an operation")) == nil)
        TakePresets.save(shared,replacing:nil)
        let key = TakePresets.rules.first { $0.name == shared.name }!.key
        user.set(key,forKey:"speechMode")
        user.set(key,forKey:"fieldTransformation")
        let old = shared.name
        shared.name = "Brief again"
        TakePresets.save(shared,replacing:old)
        let choice = ReadingMode.preferred
        precondition(choice.rawValue == key && choice.title == "Claude · Brief again")
        for preview in [false,true] {
            let r = ShelfReader()
            var spoken = "", error:String?
            r.line = { text,refs in
                precondition(refs == [NSRange(location:0,length:6)])
                spoken = text
            }
            r.ended = { error = $0 }
            try r.start(Material("Hello.",from:"trial"),passage:nil,mode:choice,preview:preview)
            for _ in 0..<220 where spoken.isEmpty && error == nil { try await Task.sleep(for:.milliseconds(25)) }
            r.stop()
            guard spoken == (preview ? "Written." : "Spoken.") else { throw WorkspaceError(error ?? "Missed shared task") }
        }
        TakePresets.remove(shared.name)
        precondition(ReadingMode.preferred == .direct && user.string(forKey:"fieldTransformation") == nil)
        print("Markdown round trip, rename, Reader and Field guidance, links and removal passed.")
        let retained = ShelfReader()
        let item = Material("Replay probe.", from: "Generated")
        var delivered = [String](), finished = [String](), timed = false
        retained.line = { sentence, refs in
            precondition(refs == [NSRange(location: 0, length: 13)])
            delivered.append(sentence)
        }
        retained.ended = { finished.append($0 ?? "") }
        retained.position = { event, span in
            if event.sentence == 0 && span == NSRange(location: 0, length: 13) { timed = true }
        }
        try retained.start(item, passage: nil, mode: .full)
        for _ in 0..<220 where finished.isEmpty { try await Task.sleep(for: .milliseconds(25)) }
        guard finished.first?.contains("synthetic speech fault") == true, retained.loaded == item.id,
              retained.reading == nil else { throw WorkspaceError("Lost script after speech fault: " + finished.description) }
        retained.replay()
        for _ in 0..<400 where finished.count < 2 { try await Task.sleep(for: .milliseconds(25)) }
        let calls = try String(contentsOfFile: ProcessInfo.processInfo.environment["KKS_TRIAL_DIR"]! + "/calls", encoding: .utf8)
        guard finished.count == 2, finished.last == "", timed, delivered == ["Local recovery."],
              calls == "rewrite\nspeech\nspeech\n" else {
            throw WorkspaceError("Local replay failed: " + finished.description + calls)
        }
        retained.stop()
        print("After audio helper failure Play reused the linked text, with one provider call and no duplicate lines.")
        var copied = ""
        let preview = RewritePreview { copied = $0; return true }
        // The Field path waits for eight non-hesitation words in each
        // live batch. A short final correction still runs below.
        let short = "Meet me at the station at ten."
        let meeting = "Please meet me at the station at eleven."
        precondition(!CleanupInput.enough(short,minimum:8) && CleanupInput.enough(meeting,minimum:8))
        preview.update(short,final:false)
        preview.update(meeting,final:false)
        let panel = NSApp.windows.compactMap { $0 as? WorkspacePanel }.first { $0.title == "Dictation rewrite" }!
        func views(_ root: NSView) -> [NSView] { [root] + root.subviews.flatMap { views($0) } }
        let all = views(panel.body)
        let text = all.compactMap { $0 as? CopyingTextView }
        precondition(text.count == 2)
        let source = text[0], result = text[1]
        for _ in 0..<160 where result.string != "Eleven." { try await Task.sleep(for:.milliseconds(25)) }
        guard result.string == "Eleven." else { throw WorkspaceError("No live output: " + result.string) }
        preview.update(meeting + " Bring tea.",final:true)
        for _ in 0..<160 where result.string != "Eleven. Tea." { try await Task.sleep(for:.milliseconds(25)) }
        guard result.string == "Eleven. Tea.", source.string == meeting + " Bring tea." else {
            throw WorkspaceError("Preview lost the earlier sentence: " + result.string)
        }
        result.listenAtCharacter?(9)
        let index = (source.string as NSString).range(of:"Bring").location
        precondition(source.layoutManager?.temporaryAttribute(.backgroundColor,atCharacterIndex:index,effectiveRange:nil) != nil)
        precondition(source.layoutManager?.temporaryAttribute(.backgroundColor,atCharacterIndex:0,effectiveRange:nil) == nil)
        all.compactMap { $0 as? ActionButton }.first { $0.title == "Copy rewrite" }!.performClick(nil)
        precondition(copied == "Eleven. Tea.")
        preview.dismiss()
        precondition(result.string.isEmpty && source.string.isEmpty)
        print("Live text, changed draft, final suffix, source click, copy and dismiss passed.")
        let revised = RewritePreview { _ in false }
        revised.update(meeting, final: false)
        let other = NSApp.windows.compactMap { $0 as? WorkspacePanel }.first { $0 !== panel && $0.title == "Dictation rewrite" }!
        let revisedViews = views(other.body).compactMap { $0 as? CopyingTextView }
        let output = revisedViews[1]
        for _ in 0..<160 where output.string != "Eleven." { try await Task.sleep(for: .milliseconds(25)) }
        guard output.string == "Eleven." else { throw WorkspaceError("Missing draft") }
        revised.update("Bring tea.", final: true)
        precondition(output.string.isEmpty)
        for _ in 0..<160 where output.string != "Tea." { try await Task.sleep(for: .milliseconds(25)) }
        guard output.string == "Tea." else { throw WorkspaceError("Stale result after correction") }
        output.listenAtCharacter?(1)
        precondition(revisedViews[0].layoutManager?.temporaryAttribute(.backgroundColor, atCharacterIndex: 0, effectiveRange: nil) != nil)
        revised.dismiss()
        print("Correction after first preview replaced the old sentence and link.")
        let amended = RewritePreview { _ in false }
        amended.update(meeting, final: false)
        let current = NSApp.windows.compactMap { $0 as? WorkspacePanel }.first { $0.isVisible && $0.title == "Dictation rewrite" }!
        let panes = views(current.body).compactMap { $0 as? CopyingTextView }
        let words = panes[1]
        for _ in 0..<160 where words.string != "Eleven." { try await Task.sleep(for: .milliseconds(25)) }
        guard words.string == "Eleven." else { throw WorkspaceError("Missing first batch") }
        let changed = meeting + " Actually, make that noon so we can have lunch."
        amended.update(changed, final: false)
        for _ in 0..<340 where words.string != "Eleven. Noon." { try await Task.sleep(for: .milliseconds(25)) }
        guard words.string == "Eleven. Noon." else { throw WorkspaceError("Missing second batch") }
        amended.update(changed, final: true)
        for _ in 0..<160 where words.string != "Noon." { try await Task.sleep(for: .milliseconds(25)) }
        guard words.string == "Noon." else { throw WorkspaceError("Contradictory final: " + words.string) }
        words.listenAtCharacter?(0)
        for point in [0, (changed as NSString).range(of:"Actually").location] {
            precondition(panes[0].layoutManager?.temporaryAttribute(.backgroundColor, atCharacterIndex: point, effectiveRange: nil) != nil)
        }
        amended.dismiss()
        print("Final correction across two draft batches cites both original passages.")

        func floatingControls() throws -> (WorkspacePanel, [ActionButton], [CopyingTextView]) {
            guard let window = NSApp.windows.compactMap({ $0 as? WorkspacePanel }).first(where: { $0.isVisible && $0.title == "Dictation" })
            else { throw WorkspaceError("Missing floating panel") }
            precondition(!window.canBecomeKey && !window.isKeyWindow && !window.isOpaque)
            guard let root = window.contentView, let glass = root.subviews.first as? NSVisualEffectView,
                  !window.hasShadow, root.layer?.borderWidth == 0, glass.blendingMode == .behindWindow,
                  glass.material == .sidebar, glass.maskImage != nil, window.body.alphaValue == 1 else {
                throw WorkspaceError("Draft needs a borderless, independently blurred backdrop")
            }
            let elements = views(window.body)
            return (window, elements.compactMap { $0 as? ActionButton }, elements.compactMap { $0 as? CopyingTextView })
        }
        var inserts = [String]()
        var accepts = false
        var stops = 0
        let floating = RewritePreview(enabled: false, insert: { words in
            inserts.append(words)
            return accepts
        }, finish: { stops += 1 }, copy: { _ in fatalError("clipboard write") })
        floating.update("Dra", final: false)
        let (window, controls, texts) = try floatingControls()
        let original = controls.first { $0.title == "Insert" }!
        precondition(texts.count == 1 && texts[0].string == "Dra" && original.isHidden && !original.isEnabled)
        controls.first { $0.title == "Finish" }!.performClick(nil)
        floating.update("Draft corrected.", final: true)
        precondition(stops == 1 && inserts.isEmpty && original.isEnabled && !original.isHidden)
        original.performClick(nil)
        precondition(window.isVisible && texts[0].string == "Draft corrected." && inserts.count == 1)
        accepts = true
        original.performClick(nil)
        precondition(!window.isVisible && inserts == ["Draft corrected.", "Draft corrected."])
        print("Floating only, Finish, retained failed insert, explicit retry and dismissal passed.")

        let options = RewritePrompt(system: "Only custom dictation", task: "", extra: "Use plain language.")
        user.set(try JSONEncoder().encode(options), forKey: RewritePrompt.key("dictation"))
        let question = "Could we meet on Friday at ten? Bring tea. Actually, make that eleven."
        for finalOnly in [true, false] {
            let preview = RewritePreview(atEnd: finalOnly, insert: { inserts.append($0); return true },
                                         copy: { _ in fatalError("clipboard write") })
            preview.update(question, final: false)
            let (panel, actions, fields) = try floatingControls()
            let rewritten = actions.first { $0.title == "Insert rewrite" }!
            let raw = actions.first { $0.title == "Insert original" }!
            for _ in 0..<130 where fields[1].string.isEmpty { try await Task.sleep(for: .milliseconds(25)) }
            precondition(fields[1].string.isEmpty == finalOnly && !rewritten.isEnabled && !raw.isEnabled)
            preview.update(question, final: true)
            for _ in 0..<160 where !rewritten.isEnabled { try await Task.sleep(for: .milliseconds(25)) }
            guard rewritten.isEnabled && raw.isEnabled && fields[1].string == "Friday at eleven? Bring tea."
            else { throw WorkspaceError("Incomplete linked rewrite: " + fields[1].string) }
            fields[1].listenAtCharacter?(0)
            for (fragment, marked) in [("Could",true), ("Bring",false), ("Actually",true)] {
                let offset = (question as NSString).range(of: fragment).location
                precondition((fields[0].layoutManager?.temporaryAttribute(.backgroundColor, atCharacterIndex: offset, effectiveRange: nil) != nil) == marked)
            }
            panel.contentView?.layoutSubtreeIfNeeded()
            for action in [raw, rewritten] {
                let frame = action.convert(action.bounds, to: panel.contentView)
                precondition(frame.width >= action.intrinsicContentSize.width - 1 && frame.height > 0)
                precondition(panel.contentView!.bounds.contains(frame))
            }
            let count = inserts.count
            (finalOnly ? rewritten : raw).performClick(nil)
            precondition(!panel.isVisible && inserts.count == count + 1)
            precondition(inserts.last == (finalOnly ? "Friday at eleven? Bring tea." : question))
        }
        print("Final-only and progressive overlays, additions, XML reuse, disjoint links and both insertion choices passed.")
    }
}
