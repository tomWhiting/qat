// Synthetic contexts and silent mpv only. This driver renders its own views
// into bitmaps. No screen, selected user text, microphone or general pasteboard.
import AppKit
import QuartzCore

@main @MainActor
final class Trial: NSObject, NSApplicationDelegate {
    private var workspace: Workspace!
    private let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
        .appendingPathComponent("target/measure/workspace")
    private var foreground: pid_t?
    private var tookFocus = false

    func applicationDidBecomeActive(_ notification: Notification) {
        tookFocus = true
        log("Workspace trial took focus")
    }

    private func log(_ message: String) { FileHandle.standardError.write(Data((message + "\n").utf8)) }

    static func main() {
        let app = NSApplication.shared
        alarm(75)
        let owner = Trial()
        app.delegate = owner
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(owner) { app.run() }
    }

    private func trigger(_ label: String) {
        let menu = NSMenu()
        workspace.menu(menu, workspaceKey: "", readKey: "")
        let choices = menu.items.compactMap(\.submenu).flatMap(\.items) + menu.items
        let command = choices.first { $0.title == label }!
        precondition(NSApp.sendAction(command.action!, to: command.target, from: command))
    }

    private func panel(_ name: String) -> WorkspacePanel {
        NSApp.windows.compactMap { $0 as? WorkspacePanel }.first { $0.title == name && $0.isVisible }!
    }

    private func snapshot(_ panel: WorkspacePanel, name: String? = nil) throws {
        let view = panel.contentView!
        view.layoutSubtreeIfNeeded()
        let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds)!
        view.cacheDisplay(in: view.bounds, to: rep)
        try rep.representation(using: .png, properties: [:])!.write(to: root.appendingPathComponent((name ?? panel.title) + ".png"))
        log("\(panel.title) \(panel.frame) sizes \(panel.body.arrangedSubviews.map { $0.frame.size })")
    }

    private func children(_ v: NSView) -> [NSView] { [v] + v.subviews.flatMap(children) }

    func applicationDidFinishLaunching(_ notification: Notification) {
        guard ProcessInfo.processInfo.environment["KKS_MPV_ARGS"] == "--ao=null",
              ProcessInfo.processInfo.environment["KKS_DAILY_DIR"] == root.path,
              ProcessInfo.processInfo.environment["XDG_STATE_HOME"] == root.path else { exit(2) }
        foreground = NSWorkspace.shared.frontmostApplication?.processIdentifier
        log("Workspace trial launched")
        Task { @MainActor in
            log("Preparing workspace")
            do { try await self.exercise(); exit(0) } catch { log(error.localizedDescription); exit(1) }
        }
    }

    // Deliver real AppKit mouse events to a word in a disposable text view.
    // No system-wide events, clipboard or frontmost editor.
    private func click(_ word: String, in view: NSTextView) throws {
        let range = (view.string as NSString).range(of: word)
        guard range.location != NSNotFound, let layout = view.layoutManager,
              let box = view.textContainer, let window = view.window else {
            throw WorkspaceError("Missing click target \(word)")
        }
        view.scrollRangeToVisible(range)
        layout.ensureLayout(for: box)
        let glyph = layout.glyphIndexForCharacter(at: range.location)
        let rect = layout.boundingRect(forGlyphRange: NSRange(location: glyph, length: 1), in: box)
        let origin = view.textContainerOrigin
        let point = view.convert(NSPoint(x: rect.midX + origin.x, y: rect.midY + origin.y), to: nil)
        func event(_ type: NSEvent.EventType) -> NSEvent {
            NSEvent.mouseEvent(with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
        }
        let down = event(.leftMouseDown)
        NSApp.postEvent(event(.leftMouseUp), atStart: true)
        view.mouseDown(with: down)
    }

    private func exercise() async throws {
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        UserDefaults.standard.set("direct", forKey: "speechMode")
        let sample = "# Ride\n\n| Stage | Time |\n| --- | ---: |\n| Start | 09:00 |\n"
        let rendered = ReaderMarkdown.style(sample).attributed
        UserDefaults.standard.set("floating", forKey: "readerEdge")
        UserDefaults.standard.removeObject(forKey: "keepReadings")
        guard rendered.string.hasPrefix("Ride"), !rendered.string.contains("|") else {
            throw WorkspaceError("Heading and table syntax is still on screen")
        }
        let store = Contexts(root: root.appendingPathComponent(UUID().uuidString))
        let start = CACurrentMediaTime()
        workspace = Workspace(contexts: store)
        log("Loading generated contexts")
        workspace.report = { [weak self] reason in self?.log("Issue " + reason) }
        for _ in 0..<50 where !store.ready { try await Task.sleep(for: .milliseconds(20)) }
        precondition(store.ready)
        let phrase = "First the yellow bicycle. Next we take the blue umbrella to the station."
        let second = Material("Three possible routes through the gardens", from: "Selection")
        store.add(second)
        workspace.draft = { phrase }
        log("Opening Reader")
        trigger("Add last dictation")
        let primary = store.recent.first!
        trigger("History")
        trigger("Notes & links")
        let show = CACurrentMediaTime()
        log("startup + first open \(Int((show - start) * 1000)) ms")
        try await Task.sleep(for: .milliseconds(260))
        precondition(foreground == NSWorkspace.shared.frontmostApplication?.processIdentifier)
        let reader = panel("Reader")
        reader.dockAt(2)
        let corner = reader.frame
        reader.setFrameOrigin(NSPoint(x: corner.minX - 32, y: corner.minY - 45))
        let moved = reader.frame
        reader.dismiss()
        reader.show()
        precondition(reader.frame == moved && moved != corner)
        reader.dockAt(2)
        precondition(reader.frame == corner)
        let editor = children(reader.body).compactMap { $0 as? NSTextView }.first { $0.string == phrase }!
        var replies = [TakeReference]()
        workspace.respond = { replies.append($0) }
        let reply = children(reader.body).compactMap { $0 as? ActionButton }
            .first { $0.toolTip == "Dictate a reply to selection" }!
        reply.performClick(nil)
        precondition(replies.isEmpty)
        precondition(workspace.references().map(\.text) == [phrase])
        let selection = (phrase as NSString).range(of: "yellow bicycle")
        editor.setSelectedRange(selection)
        reply.performClick(nil)
        precondition(replies.count == 1 && replies[0].text == "yellow bicycle")
        precondition(!replies[0].title.contains("umbrella"))
        precondition(replies[0].offset == selection.location && replies[0].length == selection.length)
        precondition(replies[0].origin == "reader:\(primary.id)")
        precondition(workspace.references().map(\.text) == ["yellow bicycle", phrase])
        let notes = panel("Notes & links")
        let field = children(notes.body).compactMap { $0 as? NSTextField }.first { $0.placeholderString == "Comment or #tag" }!
        field.stringValue = "Check the route #travel"
        precondition(NSApp.sendAction(field.action!, to: field.target, from: field))
        for _ in 0..<80 where store.saved.isEmpty { try await Task.sleep(for: .milliseconds(20)) }
        let anchor = store.saved.first?.annotations.first?.passage
        precondition(anchor?.range == selection && anchor?.quote == "yellow bicycle")
        precondition(store.saved.first?.tags == ["#travel"])
        var linked = store.saved[0]
        linked.annotations.append(Annotation(id: UUID(), passage: anchor, body: "Route options", target: second.id))
        store.save([second, linked])
        for _ in 0..<80 where store.saved.count < 2 { try await Task.sleep(for: .milliseconds(20)) }
        let reload = Contexts(root: store.root)
        reload.load()
        for _ in 0..<80 where !reload.ready { try await Task.sleep(for: .milliseconds(20)) }
        precondition(reload.find(primary.id)?.annotations.last?.target == second.id && reload.find(second.id) != nil)
        let list = children(panel("History").body)
        let search = list.compactMap { $0 as? NSSearchField }.first!
        let table = list.compactMap { $0 as? NSTableView }.first!
        for (query, count) in [("#travel", 1), ("missing", 0), ("", 2)] {
            search.stringValue = query
            workspace.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: search))
            for _ in 0..<50 where table.numberOfRows != count { try await Task.sleep(for: .milliseconds(20)) }
            precondition(table.numberOfRows == count)
        }
        for p in [panel("History"), reader, notes] { try snapshot(p) }
        let buttons = children(reader.body).compactMap { $0 as? ActionButton }
        let play = buttons.first { $0.toolTip == "Read or pause" }!
        var markers = [NSRange]()
        var accented = [NSRange]()
        let originalLight = editor.layoutManager as! ReadingLight
        let previous = workspace.reader.position
        workspace.reader.position = { event, span in
            if let span { markers.append(span) }
            previous?(event, span)
            if let word = originalLight.word, let span {
                precondition(event.exactWord == true && event.sourceWord == true && span == word)
                precondition(originalLight.passages == [selection])
                precondition(originalLight.temporaryAttribute(.foregroundColor, atCharacterIndex: word.location,
                    effectiveRange: nil) as? NSColor == NSColor.controlAccentColor)
                precondition(originalLight.temporaryAttribute(.underlineStyle, atCharacterIndex: word.location,
                    effectiveRange: nil) == nil)
                accented.append(word)
            }
        }
        play.performClick(nil)
        for _ in 0..<160 where workspace.reader.reading != nil { try await Task.sleep(for: .milliseconds(60)) }
        log("Spoken ranges \(markers)")
        precondition(Set(markers) == Set(["yellow", "bicycle"].map { (phrase as NSString).range(of: $0) }))
        precondition(Set(accented) == Set(markers))
        precondition(originalLight.word == nil && originalLight.passages.isEmpty)
        workspace.reader.position = { event, span in
            if let span { markers.append(span) }
            previous?(event, span)
        }
        precondition(workspace.reader.reading == nil)
        reader.dismiss()
        workspace.toggle()
        workspace.toggle()
        precondition(!reader.isVisible && notes.isVisible && panel("History").isVisible)
        let begin = CACurrentMediaTime()
        workspace.toggle()
        workspace.toggle()
        log("warm hide + show, two panels, synchronous \(1000 * (CACurrentMediaTime() - begin)) ms")
        reload.remove(second)
        for _ in 0..<80 where reload.saved.count != 1 { try await Task.sleep(for: .milliseconds(20)) }
        precondition(reload.saved.count == 1 && reload.saved[0].annotations.last?.target == nil
                     && reload.saved[0].annotations.last?.body == "Route options")
        workspace.toggle()
        let text = String(repeating: "the bicycle ", count: 6800)
        for i in 0..<105 {
            store.add(Material(text + "route-\(i).", from: "Synthetic"))
        }
        precondition(store.recent.count == 100 && store.recent.last?.text.hasSuffix("route-5.") == true)
        workspace.toggle()
        for _ in 0..<50 where table.numberOfRows != 102 { try await Task.sleep(for: .milliseconds(20)) }
        precondition(table.numberOfRows == 102)
        let startSearch = CACurrentMediaTime()
        for term in ["garden", "route-1.", "route-19.", "route-5."] {
            search.stringValue = term
            workspace.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: search))
        }
        let submitted = CACurrentMediaTime()
        for _ in 0..<200 where table.numberOfRows != 1 { try await Task.sleep(for: .milliseconds(10)) }
        precondition(table.numberOfRows == 1)
        log("100 x 81600 bytes. Submit four edits \(1000 * (submitted - startSearch)) ms. One result observed after \(1000 * (CACurrentMediaTime() - startSearch)) ms")
        store.clearRecent()
        for _ in 0..<100 where table.numberOfRows != 0 { try await Task.sleep(for: .milliseconds(10)) }
        precondition(table.numberOfRows == 0 && store.saved.count == 2)
        workspace.selectionSource = { nil }
        workspace.copySource = { nil }
        var snapshots = 0
        workspace.clipboardSource = { snapshots += 1; return ("The yellow bicycle. Bring the blue umbrella.", false) }
        trigger("Read selection")
        precondition(reader.isVisible && workspace.reader.reading == nil && snapshots == 0)
        precondition(children(reader.body).contains { ($0 as? NSTextField)?.stringValue.contains("Copy the passage") == true && !$0.isHidden })
        markers.removeAll()
        trigger("Read clipboard")
        precondition(snapshots == 1 && workspace.reader.reading != nil)
        let tabs = children(reader.body).compactMap { $0 as? NSSegmentedControl }.first!
        for _ in 0..<160 where !tabs.isEnabled(forSegment: 1) || markers.count < 3 { try await Task.sleep(for: .milliseconds(30)) }
        guard let reading = workspace.reader.reading else { throw WorkspaceError("Reader ended before toggle") }
        workspace.perform(.switchReading)
        precondition(tabs.selectedSegment == 1 && workspace.reader.reading == reading)
        let views = children(reader.body).compactMap { $0 as? NSTextView }
        let spokenView = views.first { !$0.isHiddenOrHasHiddenAncestor && $0 !== editor }!
        precondition(spokenView.string.contains("yellow bicycle"))
        try snapshot(reader)
        workspace.perform(.switchReading)
        precondition(tabs.selectedSegment == 0 && workspace.reader.reading == reading)
        precondition(editor.string == "The yellow bicycle. Bring the blue umbrella.")
        for _ in 0..<160 where workspace.reader.reading != nil { try await Task.sleep(for: .milliseconds(60)) }
        precondition(workspace.reader.reading == nil && spokenView.string.contains("blue umbrella"))
        workspace.selectionSource = { ("Bring the yellow bicycle.", "Fixture") }
        trigger("Read selection")
        precondition(snapshots == 1 && workspace.reader.reading != nil && editor.string == "Bring the yellow bicycle.")
        workspace.perform(.stop)
        let modes = children(reader.body).compactMap { $0 as? NSPopUpButton }
        guard modes.contains(where: { $0.itemTitles.contains("Claude · Abridged") }) else {
            throw WorkspaceError("No abridged choice in Reader")
        }
        let library = UserDefaults.standard.data(forKey:TakePresets.key)
        defer { UserDefaults.standard.set(library,forKey:TakePresets.key) }
        let selector = modes.first!
        precondition(selector.itemTitles.contains("Claude · Walk through"))
        var task = TakeRule(name:"Trial read",system:"Read for a visitor.",scope:.reader)
        TakePresets.save(task,replacing:nil)
        selector.selectItem(withTitle:"Claude · Trial read")
        task.name = "Renamed visitor"
        TakePresets.save(task,replacing:"Trial read")
        precondition(selector.titleOfSelectedItem == "Claude · Renamed visitor")
        TakePresets.remove(task.name)
        precondition(selector.indexOfSelectedItem == 0)
        log("Reader updates on add, follows identity on rename and selects local on deletion")
        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }
        board.setString("stale", forType: .string)
        let stale = await SelectionCopy(board: board, name: "Fixture", stillCurrent: { true }, press: { true }).capture()
        precondition(stale == nil)
        for type in ["ConcealedType", "TransientType", "AutoGeneratedType"] {
            let protected = await SelectionCopy(board: board, name: "Fixture", stillCurrent: { true }, press: {
                board.clearContents()
                board.setString("private", forType: .string)
                return board.setString("1", forType: .init("org.nspasteboard." + type))
            }).capture()
            precondition(protected == nil)
        }
        var active = true
        let switched = await SelectionCopy(board: board, name: "Fixture", stillCurrent: { active }, press: {
            active = false
            board.clearContents()
            return board.setString("other", forType: .string)
        }).capture()
        precondition(switched == nil)
        let rich = "# A morning ride 🚲\n\nTake the **yellow bicycle** past the *garden*.\n\n## Before leaving\n- Bring the umbrella\n- Check the \u{60}route\u{60}\n\n> A little separate material.\n\n| Stage | Time | Distance |\n| --- | ---: | ---: |\n| **Start** | 09:00 | 0 km |\n| Gardens | 10:30 | 12 km |\n| Beach | 11:00 | 18 km |\n\n### Arrival\nEnjoy the view."
        workspace.selectionSource = { nil }
        workspace.copySource = {
            SelectionCopy(board: board, name: "Fixture", stillCurrent: { true }, press: {
                board.clearContents()
                return board.setString(rich, forType: .string)
            })
        }
        trigger("Add selection")
        for _ in 0..<100 where !editor.string.hasPrefix("A morning") { try await Task.sleep(for: .milliseconds(10)) }
        let display = editor.string
        guard display.hasPrefix("A morning"), !display.contains("|"), !display.contains("##"), let storage = editor.textStorage else { throw WorkspaceError("Fresh copy failed") }
        let yellow = (display as NSString).range(of: "yellow bicycle")
        precondition((storage.attribute(.font, at: 2, effectiveRange: nil) as! NSFont).pointSize > 20)
        precondition(NSFontManager.shared.traits(of: storage.attribute(.font, at: yellow.location, effectiveRange: nil) as! NSFont).contains(.boldFontMask))
        precondition((storage.attribute(.font, at: (display as NSString).range(of: "route").location, effectiveRange: nil) as! NSFont).isFixedPitch)
        let garden = (display as NSString).range(of: "Gardens")
        let style = storage.attribute(.paragraphStyle, at: garden.location, effectiveRange: nil) as! NSParagraphStyle
        guard let cell = style.textBlocks.first as? NSTextTableBlock, cell.startingRow == 2 && cell.startingColumn == 0 else { throw WorkspaceError("No table cell") }
        let mapped = ReaderMarkdown.style(rich)
        precondition(mapped.source(garden) == (rich as NSString).range(of: "Gardens"))
        precondition(mapped.display(mapped.source(garden)) == garden)
        reader.dockAt(5)
        guard let screen = reader.screen?.visibleFrame else { throw WorkspaceError("No display") }
        precondition(reader.frame.minX == screen.minX && reader.frame.height == screen.height)
        reader.dockAt(6)
        precondition(reader.frame.maxX == screen.maxX && reader.frame.height == screen.height)
        try await Task.sleep(for: .milliseconds(255))
        try snapshot(reader, name: "Markdown")
        guard ProcessInfo.processInfo.environment["KKS_REWRITE_CMD"]?.hasSuffix("/research/context-rewrite.sh") == true else {
            throw WorkspaceError("Requires the synthetic rewrite adapter")
        }
        editor.setSelectedRange(yellow)
        let picker = modes.first!
        workspace.perform(.play)
        for (index, expected) in [(1, "A complete reading."), (2, "A shorter reading."), (3, "Important points."), (0, "yellow bicycle")] {
            picker.selectItem(at: index)
            precondition(NSApp.sendAction(picker.action!, to: picker.target, from: picker))
            for _ in 0..<400 where !spokenView.string.contains(expected) && workspace.reader.reading != nil {
                try await Task.sleep(for: .milliseconds(25))
            }
            guard spokenView.string.contains(expected), editor.string == display else { throw WorkspaceError("Mode \(index) failed") }
            precondition(editor.selectedRange() == yellow)
            // An explicit Reader menu choice becomes the default. Shortcut overrides below must leave it intact.
            precondition(ReadingMode.preferred == ReadingMode.allCases[index])
            if index != 0 {
                precondition((editor as! CopyingTextView).citations.contains(integersIn: yellow.location..<NSMaxRange(yellow)))
                precondition(!(editor as! CopyingTextView).citations.contains(garden.location))
            }
            if index == 1 {
                tabs.selectedSegment = 2
                precondition(NSApp.sendAction(tabs.action!, to: tabs.target, from: tabs))
                precondition(!spokenView.isHiddenOrHasHiddenAncestor && !editor.isHiddenOrHasHiddenAncestor)
                try await Task.sleep(for: .milliseconds(150))
                try snapshot(reader, name: "Paired")
                let id = workspace.reader.reading
                workspace.perform(.reader)
                try await Task.sleep(for: .milliseconds(200))
                precondition(!reader.isVisible && workspace.reader.reading == id && id != nil)
                workspace.perform(.reader)
                precondition(reader.isVisible && workspace.reader.reading == id)
            }
            log("Changed active reading to \(index), source and scope intact")
        }
        workspace.perform(.stop)
        for _ in 0..<80 where !store.saved.contains(where: { $0.text == rich }) { try await Task.sleep(for: .milliseconds(20)) }
        let reopened = Contexts(root: store.root)
        reopened.load()
        for _ in 0..<80 where !reopened.ready { try await Task.sleep(for: .milliseconds(20)) }
        precondition(reopened.saved.filter { $0.text == rich }.count == 1)
        workspace.clipboardSource = { ("Private sample", true) }
        trigger("Read clipboard")
        workspace.perform(.stop)
        try await Task.sleep(for: .milliseconds(150))
        precondition(!store.saved.contains { $0.text == "Private sample" })
        UserDefaults.standard.set(false, forKey: "keepReadings")
        let temporary = Material("Unsaved text", from: "Fixture")
        store.add(temporary)
        store.keepOnRead(temporary)
        try await Task.sleep(for: .milliseconds(120))
        precondition(!store.saved.contains { $0.id == temporary.id })
        UserDefaults.standard.removeObject(forKey: "keepReadings")
        log("Tables, source mapping, sheet at both edges, hide during playback, original saved once and opt-out passed")
        let route = "The **ferry** 🛥 leaves at eight.\n\nThe harbour trial ends Friday.\n\nThe **bus** leaves at ten."
        workspace.clipboardSource = { (route, false) }
        func starts() throws -> Int {
            try String(contentsOfFile: ProcessInfo.processInfo.environment["KKS_TRIAL_CALLS"]!, encoding: .utf8)
                .split(separator: "\n").count
        }
        for mode in ["summary", "key-points", "full"] {
            let before = try starts()
            switch mode {
            case "summary":
                workspace.readClipboard(mode:.summary)
                precondition(ReadingMode.preferred == .direct)
            case "key-points":
                workspace.selectionSource = { (route, "Selection fixture") }
                workspace.selection(read:true,mode:.points)
                precondition(ReadingMode.preferred == .direct)
            default:
                UserDefaults.standard.set(mode, forKey: "speechMode")
                trigger("Read clipboard")
            }
            let source = editor as! CopyingTextView
            let ranges = ["ferry", "harbour", "bus"].map { (source.string as NSString).range(of: $0) }
            func lit() -> [Bool] {
                ranges.map { sourceRange in
                    originalLight.passages.contains { NSIntersectionRange($0, sourceRange).length > 0 }
                }
            }
            var played = Set<Int>()
            var timedSpoken = false
            let spokenLight = spokenView.layoutManager as! ReadingLight
            var inspectedWhilePlaying = false
            let expected = [[true,false,false], [true,false,true], [false,false,true]]
            workspace.reader.position = { event, span in
                previous?(event, span)
                precondition(originalLight.word == nil)
                if let word = spokenLight.word {
                    precondition(event.exactWord == true)
                    precondition(spokenLight.temporaryAttribute(.foregroundColor, atCharacterIndex: word.location,
                        effectiveRange: nil) as? NSColor == NSColor.controlAccentColor)
                    timedSpoken = true
                }
                if let i = event.sentence, expected.indices.contains(i), lit() == expected[i] { played.insert(i) }
            }
            for _ in 0..<480 where workspace.reader.reading != nil {
                try await Task.sleep(for: .milliseconds(40))
                if mode != "full" && !inspectedWhilePlaying && played.contains(1) && lit() == expected[1] {
                    tabs.selectedSegment = 1
                    precondition(NSApp.sendAction(tabs.action!, to: tabs.target, from: tabs))
                    let id = workspace.reader.reading
                    (spokenView as! CopyingTextView).clickedCharacter?(2)
                    guard tabs.selectedSegment == 2 && lit() == expected[0] else {
                        throw WorkspaceError("Spoken did not reveal the first source")
                    }
                    try await Task.sleep(for: .milliseconds(260))
                    guard lit() == expected[0] && id == workspace.reader.reading else {
                        throw WorkspaceError("Playback displaced the inspected passage")
                    }
                    workspace.perform(.follow)
                    guard lit() == expected[1] else { throw WorkspaceError("Follow lost current references") }
                    inspectedWhilePlaying = true
                }
            }
            workspace.reader.position = previous
            guard timedSpoken, (mode == "full" || inspectedWhilePlaying), workspace.reader.reading == nil, played == [0,1,2] else {
                throw WorkspaceError("\(mode) source highlights followed only \(played.sorted())")
            }
            tabs.selectedSegment = 2
            precondition(NSApp.sendAction(tabs.action!, to: tabs.target, from: tabs))
            for (i, phrase) in ["ferry", "Both routes", "bus"].enumerated() where mode != "full" {
                let r = (spokenView.string as NSString).range(of: phrase)
                guard r.location != NSNotFound else { throw WorkspaceError("Missing point") }
                spokenView.setSelectedRange(r)
                try await Task.sleep(for: .milliseconds(40))
                guard lit() == expected[i] && editor.selectedRange().length == 0 else {
                    throw WorkspaceError("\(mode) lost the reference for \(phrase) after playback")
                }
                guard let ref = workspace.references().first, ref.origin.hasPrefix("reader-spoken:"),
                      ref.text == phrase, ref.offset == r.location, ref.length == r.length else {
                    throw WorkspaceError("Reply resolved to the wrong side of the paired reading")
                }
                if i == 1 { try snapshot(reader, name: "Linked-" + mode) }
            }
            log("\(mode) single and disjoint source highlights passed")
            let calls = try starts()
            guard calls == before + 1 else { throw WorkspaceError("Expected one rewrite per reading") }
            var replayed = [ReadPosition]()
            workspace.reader.position = { event, span in
                previous?(event, span)
                if event.sentence != nil { replayed.append(event) }
            }
            workspace.perform(.play)
            for _ in 0..<240 where replayed.isEmpty { try await Task.sleep(for: .milliseconds(25)) }
            guard try starts() == calls, replayed.first?.sentence == 0 else {
                throw WorkspaceError("Replay started another rewrite or missed the first sentence")
            }
            log("\(mode) replay without a second rewrite")
            workspace.reader.control("pause")
            for _ in 0..<120 where replayed.last?.paused != true { try await Task.sleep(for: .milliseconds(20)) }
            guard replayed.last?.paused == true else { throw WorkspaceError("Pause failed") }
            replayed.removeAll()
            try click("later", in: spokenView)
            for _ in 0..<120 where replayed.isEmpty { try await Task.sleep(for: .milliseconds(20)) }
            guard let landed = replayed.first, landed.sentence == 2, !landed.paused,
                  landed.spokenOffset == "The bus leaves ".utf8.count else {
                throw WorkspaceError("Spoken click did not resume at later. \(String(describing: replayed.first))")
            }
            workspace.perform(.stop)
            for _ in 0..<120 where workspace.reader.reading != nil { try await Task.sleep(for: .milliseconds(20)) }
            replayed.removeAll()
            try click("bus", in: editor)
            for _ in 0..<120 where replayed.isEmpty { try await Task.sleep(for: .milliseconds(20)) }
            guard replayed.first?.sentence == 2, try starts() == calls else {
                throw WorkspaceError("Original click missed the specific bus citation. \(String(describing: replayed.first))")
            }
            workspace.perform(.stop)
            for _ in 0..<120 where workspace.reader.reading != nil { try await Task.sleep(for: .milliseconds(20)) }
            replayed.removeAll()
            try click("harbour", in: editor)
            try await Task.sleep(for: .milliseconds(200))
            guard replayed.isEmpty, workspace.reader.reading == nil, try starts() == calls else {
                throw WorkspaceError("An omitted passage must not jump into other audio")
            }
            log("\(mode) paused word click, stopped source click and omitted passage passed")
            workspace.reader.position = previous
        }
        UserDefaults.standard.set("direct", forKey: "speechMode")
        workspace.clipboardSource = { ("# Mainland 🐟\n\nThe red bicycle goes to the **station**.", false) }
        let onEnd = workspace.reader.ended
        let onNotice = workspace.reader.notice
        workspace.reader.ended = { message in
            self.log("Direct end \(message ?? "ok")")
            onEnd?(message)
        }
        workspace.reader.notice = { message in
            self.log("Direct notice \(message)")
            onNotice?(message)
        }
        trigger("Read clipboard")
        for _ in 0..<300 where workspace.reader.reading != nil { try await Task.sleep(for: .milliseconds(40)) }
        guard workspace.reader.reading == nil, workspace.reader.loaded != nil else {
            throw WorkspaceError("Direct reading did not reach replayable end")
        }
        let onClick = (editor as! CopyingTextView).listenAtCharacter
        (editor as! CopyingTextView).listenAtCharacter = { i in
            self.log("Direct click at \(i)")
            onClick?(i)
        }
        let expectedWord = ("# Mainland 🐟\n\nThe red bicycle goes to the **station**." as NSString).range(of: "station")
        editor.setSelectedRange((editor.string as NSString).range(of: "station"))
        trigger("Dictate a reply to selection")
        precondition(replies.count == 2 && replies[1].text == "station")
        precondition(replies[1].offset == expectedWord.location && replies[1].length == expectedWord.length)
        editor.setSelectedRange(NSRange(location: 0, length: 0))
        for attempt in 1...5 {
            var direct: NSRange?
            workspace.reader.position = { event, span in
                if direct == nil {
                    self.log("Direct position \(event.ms) offset \(event.offset) length \(event.length)")
                    direct = span
                }
                previous?(event, span)
            }
            try click("station", in: editor)
            for _ in 0..<100 where direct == nil { try await Task.sleep(for: .milliseconds(30)) }
            guard direct?.location == expectedWord.location else {
                throw WorkspaceError("Direct click \(attempt) landed at \(String(describing: direct)), expected \(expectedWord)")
            }
            for _ in 0..<150 where workspace.reader.reading != nil { try await Task.sleep(for: .milliseconds(30)) }
            guard workspace.reader.reading == nil, workspace.reader.loaded != nil else {
                throw WorkspaceError("Direct reading lost after click \(attempt)")
            }
        }
        workspace.reader.ended = onEnd
        workspace.reader.notice = onNotice
        (editor as! CopyingTextView).listenAtCharacter = onClick
        log("Direct source click through Markdown and UTF-16 passed")
        workspace.reader.position = previous
        let version = "# Update\n\nFirst stop. Last stop."
        workspace.readVersion(version, origin: "Dictation · revised")
        guard let versionID = workspace.reader.reading else { throw WorkspaceError("Version did not start") }
        for _ in 0..<200 where workspace.reader.reading != nil { try await Task.sleep(for: .milliseconds(30)) }
        precondition(workspace.reader.reading == nil && workspace.reader.loaded == versionID)
        precondition(workspace.references().contains { $0.text == version && $0.origin == "reader:\(versionID)" })
        workspace.readVersion(version, origin: "Dictation · revised")
        precondition(workspace.reader.reading == versionID)
        log("Selected passage replies, Markdown source ranges and dictation version replay passed")
        workspace.close()
        log("Missing selection, single clipboard read, live toggle and new selection passed")
        guard !tookFocus else { throw WorkspaceError("Trial activated") }
        guard foreground == NSWorkspace.shared.frontmostApplication?.processIdentifier else {
            throw WorkspaceError("Foreground changed during run, trial never activated")
        }
        log("Selection, annotation, tag, linked reload, speech ranges, app focus and dismiss / hide / restore passed")
    }
}
