import AppKit
import SwiftUI

private final class DraftText: NSTextView {
    var drop: ((NSPasteboard) -> Bool)?
    var touched: (() -> Void)?
    var restore: ((Bool) -> Void)?
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var needsPanelToBecomeKey: Bool { true }
    override func mouseDown(with event: NSEvent) { touched?(); super.mouseDown(with: event) }
    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        sender.draggingPasteboard.types?.contains(.fileURL) == true ? .copy : super.draggingEntered(sender)
    }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        if sender.draggingPasteboard.types?.contains(.fileURL) == true { return drop?(sender.draggingPasteboard) == true }
        return super.performDragOperation(sender)
    }
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let mask = event.modifierFlags.intersection([.command, .shift, .option, .control])
        if window?.firstResponder === self, event.type == .keyDown,
           mask == .command || mask == [.shift,.command] {
            switch event.charactersIgnoringModifiers?.lowercased() {
            case "z": restore?(mask.contains(.shift))
            case "a": selectAll(nil)
            case "c": copy(nil)
            case "x": cut(nil)
            case "v": pasteAsPlainText(nil)
            default: return super.performKeyEquivalent(with: event)
            }
            return true
        }
        return super.performKeyEquivalent(with: event)
    }
}

@MainActor
final class TakePanel: NSObject, NSTextViewDelegate {
    let window = WorkspacePanel("floatingDictation", "Dictation", "waveform", NSSize(width: 458, height: 158), 4)
    let attachments = TakeAttachments()
    private weak var owner: TakeEditor?
    private let editor = DraftText()
    private let rendered = CopyingTextView()
    private let light = ReadingLight()
    private var ink = OverlayInk.read(.draft)
    private var work: (pass: TakePass, scope: NSRange)?
    private var incoming = ""
    private var pendingPreview = ""
    private var previewHeight:CGFloat = 0
    private var previewTick:Task<Void,Never>?
    private var showingPartial = false
    private var flash: NSRange?
    private var fade: Task<Void,Never>?
    private(set) var settings: NSPopover?
    private var output = Output.combined
    private enum Output: Equatable { case combined, text, original, result(UUID) }
    private let views = NSButton()
    private let messageLabel = caption("")
    private let instruction = NSTextField()
    private let rewriteSwitch = NSButton(), appendSwitch = NSButton()
    private let rewrite = NSButton()
    private let options = NSButton()
    private var rich = false
    private var textHeights = [NSLayoutConstraint]()
    var isInteracting: Bool {
        editingByHand && window.firstResponder === editor || settings?.isShown == true || !commandRow.isHidden
    }
    var openSettings: (() -> Void)?
    private var editingResult: UUID?
    private var insertOnlyView = false
    private var updating = false
    private var document: ReaderMarkdown?
    private var selected: (NSRange,String)?
    private var resize: Task<Void,Never>?
    private var commandRow: NSStackView!
    private let mic = NSButton()
    private var dictating = false
    private var editingByHand = false
    private var live: String {
        guard let take = owner?.take else { return "" }
        switch output {
        case .combined: return take.combined
        case .text: return take.text
        case .original: return take.original
        case .result(let id): return owner?.passes.first { $0.id == id }?.result ?? take.text
        }
    }
    var insertion: String { insertOnlyView ? live : owner?.take.combined ?? live }
    var copy: ((String) -> Bool)?
    var visible: Bool { window.presented }
    private var renderedMode: Bool { rich || (editingResult == nil && output != .text && (output != .combined || owner?.take.combined != owner?.take.text)) }
    private var current: NSTextView { renderedMode ? rendered : editor }

    init(_ owner: TakeEditor) {
        self.owner = owner
        super.init()
        editor.delegate = self
        editor.drawsBackground = false
        editor.isRichText = false
        editor.font = ReaderTypography.font(ReaderTypography.size)
        editor.textColor = ink.body
        editor.isAutomaticQuoteSubstitutionEnabled = false
        editor.isAutomaticDashSubstitutionEnabled = false
        editor.isAutomaticTextReplacementEnabled = false
        editor.isAutomaticSpellingCorrectionEnabled = false
        editor.textContainerInset = NSSize(width: 4, height: 5)
        editor.isVerticallyResizable = true
        editor.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        editor.autoresizingMask = [.width]
        editor.textContainer?.widthTracksTextView = true
        editor.registerForDraggedTypes([.fileURL])
        editor.restore = { [weak owner] in owner?.undo($0) }
        editor.touched = { [weak self, weak owner] in self?.beginTyping(); owner?.hold?() }
        editor.drop = { [weak self] in self?.attachments.drop($0) == true }
        let scroll = NSScrollView()
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.documentView = editor
        rendered.editAtCaret = { [weak self] range in self?.editAtCaret(range) }
        rendered.droppedFiles = editor.drop
        rendered.registerForDraggedTypes([.fileURL])
        rendered.beganSelection = { [weak owner] in owner?.hold?() }
        rendered.copyMarkdown = { [weak self] range in
            guard let self, range.length > 0 else { return }
            let words = self.displayed
            if range.length == self.rendered.string.utf16.count {
                _ = self.copy?(words)
            } else if let sourceRange = self.document?.source(range), let slice = Range(sourceRange, in: words) {
                _ = self.copy?(String(words[slice]))
            }
        }
        let pretty = textPane(rendered)
        light.install(on: rendered)
        light.configure(ink)
        pretty.isHidden = true
        // Any unused height is above the words, even after a manual resize.
        let air = NSView()
        window.add(air)
        air.heightAnchor.constraint(greaterThanOrEqualToConstant:0).isActive = true
        window.add(scroll)
        window.add(pretty)
        for pane in [scroll,pretty] {
            let h = pane.heightAnchor.constraint(equalToConstant:40)
            // A transcript may grow indefinitely. Never let its preferred
            // viewport enlarge a screen-constrained window.
            h.priority = .init(249)
            textHeights.append(h)
        }
        textHeights[0].isActive = true
        window.draftWidthChanged = { [weak self] in self?.fit() }
        NotificationCenter.default.addObserver(self, selector: #selector(changeFont), name: .readerTypographyChanged, object: nil)
        instruction.placeholderString = "How should this passage change?"
        instruction.target = self
        instruction.action = #selector(send)
        instruction.bezelStyle = .roundedBezel
        instruction.font = .systemFont(ofSize: 12)
        instruction.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        mic.title = ""
        mic.image = NSImage(systemSymbolName: "mic", accessibilityDescription: "Dictate an instruction")
        mic.toolTip = "Dictate an instruction"
        mic.target = self
        mic.action = #selector(speak)
        mic.isBordered = false
        commandRow = row(instruction, mic, ActionButton("Apply", "arrow.up.circle") { [weak self] in self?.send() })
        commandRow.isHidden = true
        window.add(commandRow)
        messageLabel.isHidden = true
        messageLabel.maximumNumberOfLines = 3
        messageLabel.lineBreakMode = .byWordWrapping
        window.add(messageLabel)

        views.toolTip = "View or copy a version. Dictate inserts the combined document by default."
        views.widthAnchor.constraint(lessThanOrEqualToConstant: 109).isActive = true
        for button in [rewrite,options,views] {
            button.isBordered = false
            button.font = .systemFont(ofSize: 12)
            button.target = self
            button.imagePosition = .imageLeading
            button.setContentHuggingPriority(.required, for: .horizontal)
            button.action = #selector(menu(_:))
        }
        views.image = NSImage(systemSymbolName:"chevron.down",accessibilityDescription:"Versions")
        views.imagePosition = .imageTrailing
        for button in [rewriteSwitch,appendSwitch] {
            button.title = ""
            button.isBordered = false
            button.target = self
            button.action = #selector(toggleGroup(_:))
            button.widthAnchor.constraint(equalToConstant:19).isActive = true
        }
        for button in [rewrite] {
            button.image = views.image
            button.imagePosition = .imageTrailing
        }
        options.title = ""
        options.image = NSImage(systemSymbolName:"ellipsis.circle", accessibilityDescription:"Versions and actions")
        options.toolTip = "Versions and actions"
        let spacer = caption("")
        spacer.setContentHuggingPriority(.init(1), for: .horizontal)
        window.minSize.width = 390
        let selection = ActionButton("Edit text or revise selection", "pencil.line") { [weak self] in self?.editOrRevise() }
        let controls = row(rewriteSwitch,appendSwitch,rewrite,attachments.button,spacer,views,selection,options,
                           window.swapSidebar,window.hideButton())
        controls.spacing = 5
        controls.setCustomSpacing(1,after:rewriteSwitch)
        controls.setCustomSpacing(1,after:appendSwitch)
        window.add(controls)
        for item in [scroll, pretty, controls, messageLabel] {
            item.wantsLayer = true
            item.layer?.shadowColor = NSColor.black.cgColor
            item.layer?.shadowOpacity = Float(ink.shadow)
            item.layer?.shadowOffset = CGSize(width:0,height:-1)
            item.layer?.shadowRadius = 2
            item.layer?.masksToBounds = false
        }
        attachments.display(owner.take.visibleRefs)
        attachments.interacting = { [weak owner] in owner?.hold?() }
        attachments.changed = { [weak owner] in owner?.attach($0) }
        // Hiding the view never runs the separate Save to history action.
        window.dismissed = { [weak self] in
            self?.hiddenScreen = self?.window.screen
            self?.settings?.close()
        }
        refresh()
    }

    private var hiddenScreen: NSScreen?
    func toggleVisibility() {
        if visible {
            hiddenScreen = window.screen
            settings?.close()
            window.dismiss(notify:false)
        } else {
            window.show(on:hiddenScreen)
            hiddenScreen = nil
            refresh()
        }
    }

    func show() {
        window.show()
        refresh()
    }
    func close() {
        window.pair(with:nil)
        window.dismissed = nil
        attachments.display([])
        resize?.cancel()
        fade?.cancel()
        settings?.close()
        window.dismiss()
    }
    func message(_ value: String) {
        messageLabel.stringValue = value
        messageLabel.toolTip = value
        messageLabel.isHidden = value.isEmpty
        fit()
    }

    @objc private func changeFont(_ notification:Notification) {
        if notification.object as? String == GlassSide.reader.rawValue { return }
        document = nil
        updating = true
        ink = .read(.draft)
        light.configure(ink)
        ink.applyShadow(editor.enclosingScrollView)
        ink.applyShadow(rendered.enclosingScrollView)
        editor.textColor = ink.body
        editor.font = ReaderTypography.font(ReaderTypography.size)
        updating = false
        refresh()
    }

    // Compose a transient replacement into the same document. Partial model
    // output never enters the saved draft, undo stack or insertion payload.
    private var renderedSource: String?
    private var displayed = ""
    private func projection() -> (String,NSRange?) {
        guard let owner else { return ("",nil) }
        let original = owner.take
        let lead = original.passes?.joined(at:.before) ?? ""
        var scope = work?.scope ?? flash
        var value = live
        if let work, work.pass.placement == .separate {
            if output == .result(work.pass.id) { return (assemble([work.pass.result,incoming]),nil) }
            if output == .original { return (value,scope) }
            return (value,nil)
        }
        guard output == .text || output == .combined else { return (value,nil) }
        if output == .combined && !lead.isEmpty { scope?.location += lead.utf16.count + 2 }
        guard let work, !incoming.isEmpty, !editingByHand else { return (value,scope) }
        if work.pass.placement.added {
            guard output == .combined, var list = original.passes,
                  let i = list.firstIndex(where: { $0.id == work.pass.id }) else { return (value,scope) }
            list[i].result = work.pass.rule.when == .whole ? incoming : assemble([list[i].result,incoming])
            let before = list.joined(at:.before)
            if work.pass.placement == .before {
                scope = NSRange(location:before.utf16.count+2+work.scope.location, length:work.scope.length)
            }
            return (assemble([before,original.text,list.joined(at:.after)]),scope)
        }
        if let target = scope, let span = Range(target,in:value) {
            // Keep the unvisited suffix in place as the replacement grows.
            // Partial output is presentation only. Commit the exact result once.
            let old = value[span]
            // Don't splice a partial word into the middle of a different word.
            var covered = old.prefix(incoming.count).endIndex
            if incoming.last?.isWhitespace == false {
                while covered < old.endIndex && !old[covered].isWhitespace {
                    old.formIndex(after:&covered)
                }
            }
            value.replaceSubrange(span.lowerBound..<covered,with:incoming)
            scope?.length = incoming.utf16.count
        }
        return (value,scope)
    }

    func beginPreview(_ pass: TakePass, scope: NSRange) {
        flash = nil
        previewHeight = textHeights[renderedMode ? 1 : 0].constant
        work = (pass,scope)
        if !editingByHand { rich = true }
        if pass.placement.added && output == .text && !editingByHand { output = .combined }
        message("")
        refresh()
    }
    func preview(_ value: String) {
        guard work != nil else { return }
        pendingPreview = value
        guard previewTick == nil, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        previewTick = Task { [weak self] in
            do { try await Task.sleep(for:.milliseconds(150)) } catch { return }
            guard let self, self.work != nil else { return }
            self.previewTick = nil
            self.incoming = self.pendingPreview
            self.refresh()
        }
    }
    func retarget(_ scope: NSRange) { work?.scope = scope }
    func clearPreview(redraw: Bool = true) {
        guard work != nil else { return }
        previewTick?.cancel()
        previewTick = nil
        pendingPreview = ""
        previewHeight = 0
        work = nil
        incoming = ""
        if showingPartial { message(""); showingPartial = false }
        if redraw { refresh() }
    }
    func applied(_ step: TakePass, scope: NSRange) {
        if !editingByHand { rich = true }
        if step.placement == .rewrite {
            flash = NSRange(location:scope.location, length:max(0,step.cursor-scope.location))
            fade?.cancel()
            fade = Task { [weak self] in
                do { try await Task.sleep(for:.milliseconds(850)) } catch { return }
                self?.flash = nil
                if self?.work == nil { self?.light.show([]) }
            }
        }
        refresh()
    }

    func refresh() {
        guard let owner else { return }
        let passes = owner.passes
        if let id = work?.pass.id, let revised = passes.first(where: { $0.id == id }) {
            work?.pass.placement = revised.placement
        }
        for adding in [false,true] {
            let active = passes.filter { $0.placement.added == adding && $0.rule.when != .off }
            let toggle = adding ? appendSwitch : rewriteSwitch
            let label = (active.isEmpty ? "Enable " : "Disable ") + (adding ? "additions" : "rewrites")
            toggle.image = NSImage(systemSymbolName:adding ? "text.badge.plus" : "wand.and.stars",accessibilityDescription:label)
            toggle.toolTip = label
            toggle.setAccessibilityLabel(label)
            toggle.contentTintColor = active.isEmpty ? .secondaryLabelColor : ink.accent
        }
        let active = passes.filter { $0.rule.when != .off }
        rewrite.title = active.isEmpty ? "Transform" : "Transform · \(active.count)"
        rewrite.toolTip = active.isEmpty ? "Configure transformations" : active.map { "\($0.rule.name) · \($0.rule.when.stage)" }.joined(separator:"\n")
        rewrite.setContentCompressionResistancePriority(.defaultLow,for:.horizontal)
        if case let .result(id) = output, !passes.contains(where: { $0.id == id }) {
            editingResult = nil
            editingByHand = false
            insertOnlyView = false
            output = .combined
            rich = true
        }
        switch output {
        case .combined: views.title = owner.take.combined == owner.take.text ? "Text" : "Combined"
        case .original: views.title = "Original"
        case .text: views.title = "Text"
        case .result(let id): views.title = String((passes.first { $0.id == id }?.rule.name ?? "Version").prefix(12))
        }
        // Keep the edited selection stable. A small live caption also
        // covers versions that are being generated out of view.
        if let work, !incoming.isEmpty {
            let inline = !editingByHand && (work.pass.placement == .separate
                ? output == .result(work.pass.id)
                : output == .combined || (output == .text && work.pass.placement == .rewrite))
            if !inline { message(String(incoming.suffix(90))) }
            else if showingPartial { message("") }
            showingPartial = !inline
        }
        let (value,marked) = projection()
        displayed = value
        updating = true
        defer { updating = false; fit() }
        textHeights[1].isActive = renderedMode
        textHeights[0].isActive = !renderedMode
        editor.enclosingScrollView?.isHidden = renderedMode
        rendered.enclosingScrollView?.isHidden = !renderedMode
        let selection = current.selectedRange()
        let follow = selection.length == 0 && !editingByHand && !current.hasMarkedText()
        if renderedMode {
            light.show([])
            // Preview, final result and countdown often display identical
            // Markdown. Keep the laid-out document and only update the marks.
            if document == nil || renderedSource?.utf8.elementsEqual(value.utf8) != true {
                renderedSource = value
                document = ReaderMarkdown.style(value,bodyColor:ink.body,accent:ink.accent)
                if let document, let storage = rendered.textStorage {
                    let next = document.attributed
                    // Preserve existing line layout outside the changed span.
                    // A Markdown delimiter can restyle either side of it.
                    let diff = DraftChange(storage.string,next.string)
                    let prefix = NSRange(location:0,length:diff.old.location)
                    let tail = NSRange(location:NSMaxRange(diff.old),length:storage.length-NSMaxRange(diff.old))
                    let after = NSRange(location:diff.end,length:tail.length)
                    if storage.attributedSubstring(from:prefix).isEqual(to:next.attributedSubstring(from:prefix)),
                       storage.attributedSubstring(from:tail).isEqual(to:next.attributedSubstring(from:after)) {
                        let added = NSRange(location:diff.old.location,length:diff.count)
                        storage.replaceCharacters(in:diff.old,with:next.attributedSubstring(from:added))
                    } else {
                        storage.setAttributedString(next)
                    }
                }
            }
            if let document {
                if let marked, NSMaxRange(marked) <= value.utf16.count, let range = document.display(marked) {
                    light.show([range])
                }
            }
            if selection.length > 0 && NSMaxRange(selection) <= rendered.string.utf16.count {
                rendered.setSelectedRange(selection)
            }
        } else if !editor.string.utf8.elementsEqual(value.utf8), !editor.hasMarkedText() {
            let old = editor.string
            let change = DraftChange(old,value)
            let changed = (value as NSString).substring(with:NSRange(location:change.old.location,length:change.count))
            let addition = NSAttributedString(string:changed, attributes:[
                .font:ReaderTypography.font(ReaderTypography.size), .foregroundColor:ink.body
            ])
            editor.textStorage?.replaceCharacters(in:change.old,with:addition)
            if !follow {
                let adjusted = change.selection(selection)
                if NSMaxRange(adjusted) <= value.utf16.count { editor.setSelectedRange(adjusted) }
            }
        }
        if follow {
            current.setSelectedRange(NSRange(location:current.string.utf16.count,length:0))
            followPreview()
        }
    }

    private func followPreview() {
        // Anchor the live tail instead of jumping up to the active edit.
        current.scrollToEndOfDocument(nil)
    }

    private func fit() {
        guard resize == nil else { return }
        resize = Task { [weak self] in
            do { try await Task.sleep(for:.milliseconds(35)) } catch { return }
            guard let self else { return }
            self.resize = nil
            guard self.visible else { return }
            self.window.contentView?.layoutSubtreeIfNeeded()
            guard let layout = self.current.layoutManager, let box = self.current.textContainer else { return }
            layout.ensureLayout(for:box)
            let measured = ceil(max(36,self.previewHeight,layout.usedRect(for:box).height + 13))
            var height = 57 + measured
            if !self.commandRow.isHidden { height += 30 }
            if !self.messageLabel.isHidden { height += max(24,self.messageLabel.frame.height + 5) }
            self.window.fitDictation(height:height)
            let room = max(1, self.window.frame.height - (height - measured))
            self.textHeights[self.renderedMode ? 1 : 0].constant = min(room, measured)
            self.window.contentView?.layoutSubtreeIfNeeded()
            if !self.editingByHand && self.current.selectedRange().length == 0 {
                self.followPreview()
            }
        }
    }

    private func beginTyping() {
        editingByHand = true
        if output == .combined { output = .text }
    }

    func textDidChange(_ notification: Notification) {
        guard !updating else { return }
        beginTyping()
        owner?.edit(editor.string, result:editingResult)
        fit()
    }
    func textDidEndEditing(_ notification: Notification) {
        guard !updating, editingByHand else { return }
        editingByHand = false
        if work != nil || owner?.speechActive == false || editingResult != nil { presentMarkdown() }
    }

    private func show(_ choice: Output) {
        output = choice
        insertOnlyView = false
        editingResult = nil
        editingByHand = false
        rich = true
        refresh()
    }
    func presentMarkdown() {
        guard !editingByHand || window.firstResponder !== editor else { return }
        editingResult = nil
        editingByHand = false
        if output == .text && owner?.take.combined != owner?.take.text { output = .combined }
        rich = true
        refresh()
    }

    private func editAtCaret(_ span: NSRange) {
        guard let owner, let document, !dictating else { return }
        owner.hold?()
        let source: NSRange
        if span.length > 0 { source = document.source(span) }
        else if span.location >= rendered.string.utf16.count { source = NSRange(location:displayed.utf16.count,length:0) }
        else { source = NSRange(location:document.source(NSRange(location:span.location,length:1)).location,length:0) }
        let r = displayed == live ? source : DraftChange(displayed,live).selection(source)
        var origin = 0
        editingResult = nil
        switch output {
        case .original: message("Original is preserved. Choose Transcript to edit."); return
        case .result(let id):
            guard owner.passes.contains(where: { $0.id == id && $0.placement != .rewrite }) else {
                message("Choose Transcript to edit this version."); return
            }
            editingResult = id
        case .combined:
            let t = owner.take
            var parts = owner.passes.filter { $0.placement == .before && !$0.result.isEmpty }.map { ($0.id as UUID?, $0.result) }
            if !t.text.isEmpty { parts.append((nil,t.text)) }
            parts += owner.passes.filter { $0.placement == .after && !$0.result.isEmpty }.map { ($0.id as UUID?, $0.result) }
            for (id,text) in parts {
                if r.location <= origin + text.utf16.count {
                    guard NSMaxRange(r) <= origin + text.utf16.count else { message("Edit one section at a time."); return }
                    editingResult = id
                    break
                }
                origin += text.utf16.count + 2
            }
        case .text: break
        }
        output = editingResult.map(Output.result) ?? .text
        rich = false
        editingByHand = true
        refresh()
        window.makeKey()
        window.makeFirstResponder(editor)
        let start = min(editor.string.utf16.count,max(0,r.location-origin))
        let selected = NSRange(location:start,length:min(r.length,editor.string.utf16.count-start))
        editor.setSelectedRange(selected)
        editor.scrollRangeToVisible(selected)
    }

    private func editOrRevise() {
        guard let owner else { return }
        owner.hold?()
        if current.selectedRange().length > 0 {
            requestSelection()
        } else {
            editingByHand = true
            if case .result(let id) = output, owner.passes.contains(where: { $0.id == id && $0.placement != .rewrite }) {
                editingResult = id
            } else {
                editingResult = nil
                output = .text
            }
            rich = false
            refresh()
            window.makeKey()
            window.makeFirstResponder(editor)
            editor.setSelectedRange(NSRange(location:editor.string.utf16.count,length:0))
        }
    }


    @objc private func toggleGroup(_ sender: NSButton) {
        settings?.close()
        owner?.toggleProcessing(adding:sender === appendSwitch)
    }

    @objc private func menu(_ sender: NSButton) {
        guard let owner else { return }
        owner.hold?()
        let menu = NSMenu()
        @discardableResult func choice(_ title: String, in list: NSMenu? = nil, _ action: @escaping () -> Void) -> NSMenuItem {
            let item = NSMenuItem(title:title,action:#selector(choose(_:)),keyEquivalent:"")
            item.target = self
            item.representedObject = action
            (list ?? menu).addItem(item)
            return item
        }
        func copySection(_ text:String) {
            message(copy?(text) == true ? "Copied" : "Couldn’t copy")
        }
        if sender === views {
            func version(_ label:String,_ view:Output) {
                let item = choice(label) {
                    self.show(view)
                    if case .result(let id) = view, owner.passes.contains(where:{ $0.id == id && $0.placement == .separate }) {
                        self.insertOnlyView = true
                    }
                }
                if output == view { item.state = .on }
            }
            let take = owner.take
            version("Combined",.combined)
            version("Transcript",.text)
            version("Original",.original)
            let available = owner.passes.filter { !$0.result.isEmpty }
            for pass in owner.passes where !pass.result.isEmpty || pass.id == work?.pass.id && pass.placement == .separate { version(pass.rule.name,.result(pass.id)) }
            if output != .combined {
                menu.addItem(.separator())
                choice("Insert only this view") { self.insertOnlyView.toggle() }.state = insertOnlyView ? .on : .off
            }
            menu.addItem(.separator())
            choice("Copy combined") { copySection(take.combined) }
            choice("Copy transcript") { copySection(take.text) }
            choice("Copy original") { copySection(take.original) }
            for pass in available { choice("Copy " + pass.rule.name) { copySection(pass.result) } }
        } else if sender === options {
            let models = NSMenu()
            menu.addItem(withTitle:"Model for this dictation",action:nil,keyEquivalent:"").submenu = models
            let preference = UserDefaults.standard.string(forKey:"rewriteModel") ?? ""
            let inherited = preference.isEmpty ? ProcessInfo.processInfo.environment["KKS_REWRITE_MODEL"] ?? "haiku" : preference
            choice("Default · " + inherited,in:models) { owner.chooseModel(nil) }.state = owner.take.modelOverride == nil ? .on : .off
            for model in TransformationSettings.models {
                choice(model.capitalized,in:models) { owner.chooseModel(model) }.state = owner.take.modelOverride == model ? .on : .off
            }
            menu.addItem(.separator())
            choice(renderedMode ? "Edit Markdown" : "Show formatted Markdown") {
                if self.renderedMode { self.current.setSelectedRange(NSRange()); self.editOrRevise() }
                else { self.show(.combined) }
            }
            choice("Revise selected text…") { self.requestSelection() }
            if owner.canUndo { choice("Undo") { owner.undo(false) } }
            if owner.canRedo { choice("Redo") { owner.undo(true) } }
            if owner.isBusy || owner.passes.contains(where:{ $0.rule.when != .off }) {
                choice("Turn off AI edits for this take") { owner.disableTransformations() }
            }
            if owner.isBusy { choice("Stop processing") { owner.stopProcessing() } }
            else { choice("Retry processing") { owner.retry() } }
            menu.addItem(.separator())
            choice("Copy Markdown") { copySection(self.live) }
            choice("Read this version") {
                owner.flushEdit()
                owner.read?(self.live, "Dictation \(owner.take.id) · \(owner.take.head?.uuidString ?? "draft")")
            }
            choice("Use these operations for new dictations") {
                TakePresets.use(owner.passes)
                self.message("Saved for new drafts · Manage in Floating draft settings")
            }
            choice("Save to history") { owner.dismiss?() }
        } else {
            showOperations()
            return
        }
        menu.popUp(positioning:nil,at:NSPoint(x:0,y:sender.bounds.maxY),in:sender)
    }

    func showOperations(document:Bool = false) {
        guard let owner else { return }
        let button = rewrite
        settings?.close()
        let popup = NSPopover()
        popup.behavior = .transient
        let controls = TakeControls(stage:document ? .whole : .chunks,owner:owner,run:{ [weak popup,weak owner] in
            popup?.close()
            owner?.retry()
        },edit:{ [weak self, weak popup] pass in
            popup?.close()
            self?.customise(pass,from:button)
        },settings:{ [weak self, weak popup] in
            popup?.close()
            self?.openSettings?()
        })
        // Keep one viewport for the life of the popover. SwiftUI's intrinsic
        // sizing would move the footer as active rows gained their pickers.
        let available = window.screen?.visibleFrame ?? window.frame
        let anchor = window.convertToScreen(button.convert(button.bounds,to:nil))
        let above = available.maxY - anchor.maxY
        let below = anchor.minY - available.minY
        let size = NSSize(width:min(475,available.width-32),
                          height:min(468,max(180,max(above,below)-36)))
        let host = NSHostingController(rootView:controls)
        host.sizingOptions = []
        host.view.setFrameSize(size)
        popup.contentViewController = host
        popup.contentSize = size
        settings = popup
        popup.show(relativeTo:button.bounds,of:button,preferredEdge:above >= below ? .maxY : .minY)
    }

    private func customise(_ pass:TakePass,from button:NSButton) {
        guard let owner else { return }
        let existing = owner.passes.first { $0.id == pass.id }
        let old = TakePresets.rules.first { $0.name == pass.rule.name }?.name
        let popup = NSPopover()
        popup.behavior = .transient
        popup.contentViewController = NSHostingController(rootView: Guidance(pass:existing ?? pass, old:old, done:{ [weak self, weak popup] updated in
            popup?.close()
            guard let self, let updated else { return }
            if !self.editingByHand { self.show(.combined) }
            self.owner?.setPass(updated.rule,placement:updated.placement,id:existing?.id,groupSize:updated.groupSize,deferRun:true)
        }))
        settings = popup
        popup.show(relativeTo:button.bounds,of:button,preferredEdge:.maxY)
    }

    @objc private func choose(_ item: NSMenuItem) { (item.representedObject as? () -> Void)?() }

    private var sourceAction = false
    func beginAction(_ task:String) {
        sourceAction = true
        commandRow.isHidden = false
        instruction.stringValue = task
        instruction.placeholderString = "Ask about the attached material…"
        message("Add files or clipboard context with the paperclip. Apply sends this to Claude.")
        window.makeKey()
        window.makeFirstResponder(instruction)
        (instruction.currentEditor() as? NSTextView)?.setSelectedRange(NSRange(location:task.utf16.count,length:0))
    }

    private func requestSelection() {
        guard let owner, output == .text || output == .combined, incoming.isEmpty else {
            message("Select a passage in the transcript after this change."); return
        }
        owner.hold?()
        var r = renderedMode ? document?.source(rendered.selectedRange()) ?? NSRange() : editor.selectedRange()
        let lead = owner.passes.joined(at:.before)
        if output == .combined && !lead.isEmpty { r.location -= lead.utf16.count + 2 }
        guard r.location >= 0, r.length > 0, let slice = Range(r,in:owner.take.text) else {
            message("Select a passage in the transcript."); return
        }
        selected = (r,String(owner.take.text[slice]))
        commandRow.isHidden = false
        instruction.stringValue = ""
        window.makeKey()
        window.makeFirstResponder(instruction)
        message("")
    }

    @objc private func speak() { owner?.dictateInstruction?() }
    func instructionRecording(_ active: Bool, words: String? = nil) {
        dictating = active
        mic.image = NSImage(systemSymbolName: active ? "stop.fill" : "mic", accessibilityDescription: active ? "Stop instruction" : "Dictate instruction")
        if let words { instruction.stringValue = words }
    }
    @objc private func send() {
        if sourceAction, !dictating, let owner {
            guard !attachments.isLoading else { message("Wait for attachments to finish loading."); return }
            let question = instruction.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
            guard !question.isEmpty, !owner.take.visibleRefs.isEmpty else { message("Add a source and a question."); return }
            sourceAction = false
            commandRow.isHidden = true
            instruction.placeholderString = "How should this passage change?"
            owner.act(question)
            return
        }
        guard !dictating, let owner, let (r,expected) = selected,
              let slice = Range(r, in:owner.take.text), owner.take.text[slice] == expected else {
            message("Stop the instruction and reselect if the text changed.")
            return
        }
        guard !instruction.stringValue.isEmpty else { return }
        commandRow.isHidden = true
        selected = nil
        owner.request(instruction.stringValue,range:r)
    }
}

private struct Guidance: View {
    @State var pass: TakePass
    let old:String?
    let done:(TakePass?) -> Void
    var body: some View {
        VStack(alignment:.leading,spacing:10) {
            TextField("Name",text:$pass.rule.name).disabled(old != nil)
            Text("System prompt").font(.headline)
            TextEditor(text:$pass.rule.system).frame(height:125)
            Text("Guidance · optional").font(.headline)
            TextEditor(text:$pass.rule.instruction).frame(height:65)
            Picker("Output",selection:$pass.placement) {
                ForEach(pass.rule.when.destinations,id:\.self) { Text($0.label).tag($0) }
            }
            Picker("When",selection:$pass.rule.when) {
                ForEach(Frequency.ordered,id:\.self) { Text($0.stage).tag($0) }
            }
            .onChange(of:pass.rule.when) {
                if !pass.rule.when.destinations.contains(pass.placement) { pass.placement = .rewrite }
            }
            if let problem = TakePresets.problem(pass.rule,replacing:old) {
                Text(problem).font(.caption).foregroundStyle(.secondary)
            }
            HStack {
                Button("Cancel") { done(nil) }
                Spacer()
                Button("Save and use") {
                    pass.rule.name = pass.rule.name.trimmingCharacters(in:.whitespacesAndNewlines)
                    TakePresets.save(pass.rule,replacing:old)
                    done(pass)
                }.disabled(TakePresets.problem(pass.rule,replacing:old) != nil)
            }
        }.frame(width:310).padding()
    }
}
