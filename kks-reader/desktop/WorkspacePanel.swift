import AppKit

// The accessory app has no Edit menu to dispatch the usual copy command.
final class CopyingTextView: NSTextView {
    var droppedFiles: ((NSPasteboard) -> Bool)?
    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        if droppedFiles != nil && sender.draggingPasteboard.types?.contains(.fileURL) == true { return .copy }
        return super.draggingEntered(sender)
    }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        if let droppedFiles, sender.draggingPasteboard.types?.contains(.fileURL) == true {
            return droppedFiles(sender.draggingPasteboard)
        }
        return super.performDragOperation(sender)
    }
    var editAtCaret: ((NSRange) -> Void)?
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { editAtCaret != nil || super.acceptsFirstMouse(for:event) }
    override func keyDown(with event: NSEvent) {
        if let editAtCaret, !event.modifierFlags.contains(.command),
           !event.modifierFlags.contains(.control), !event.isARepeat,
           event.keyCode == 51 || event.characters?.unicodeScalars.first.map({ $0.value >= 32 && $0.value < 0xF700 }) == true {
            editAtCaret(selectedRange())
            if let editor = window?.firstResponder as? NSTextView, editor !== self, editor.isEditable {
                editor.keyDown(with:event)
                return
            }
        }
        super.keyDown(with:event)
    }
    var beganSelection: (() -> Void)?
    var copyMarkdown: ((NSRange) -> Void)?
    override func copy(_ sender: Any?) {
        if let copyMarkdown { copyMarkdown(selectedRange()) }
        else { super.copy(sender) }
    }
    var clickedCharacter: ((Int) -> Void)?
    var listenAtCharacter: ((Int) -> Void)?
    override var needsPanelToBecomeKey: Bool { isEditable || editAtCaret != nil || super.needsPanelToBecomeKey }

    override func mouseDown(with event: NSEvent) {
        beganSelection?()
        super.mouseDown(with: event)
        if let editAtCaret, event.clickCount == 1, selectedRange().length == 0 {
            editAtCaret(selectedRange())
            return
        }
        guard event.clickCount == 1, selectedRange().length == 0,
              let action = event.modifierFlags.contains(.option) ? clickedCharacter : listenAtCharacter,
              let layoutManager, let textContainer else { return }
        let location = convert(event.locationInWindow, from: nil)
        let point = NSPoint(x: location.x - textContainerOrigin.x, y: location.y - textContainerOrigin.y)
        let glyph = layoutManager.glyphIndex(for: point, in: textContainer)
        guard glyph < layoutManager.numberOfGlyphs,
              layoutManager.boundingRect(forGlyphRange: NSRange(location: glyph, length: 1),
                                         in: textContainer).contains(point) else { return }
        let index = layoutManager.characterIndexForGlyph(at: glyph)
        let text = string as NSString
        guard index < text.length else { return }
        let character = text.rangeOfComposedCharacterSequence(at: index)
        if !text.substring(with: character).trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            action(character.location)
        }
    }

    // The rail records only cited source, so omitted blocks stay unmarked.
    private(set) var citations = IndexSet()
    func cite(_ ranges: [NSRange]) {
        for r in ranges { citations.insert(integersIn: r.location..<NSMaxRange(r)) }
        if !ranges.isEmpty { setNeedsDisplay(visibleRect) }
    }
    func clearCitations() {
        citations.removeAll()
        setNeedsDisplay(visibleRect)
    }
    override func draw(_ dirtyRect: NSRect) {
        NSGraphicsContext.saveGraphicsState()
        super.draw(dirtyRect)
        NSGraphicsContext.restoreGraphicsState()
        guard !citations.isEmpty, let layoutManager, let textContainer else { return }
        let origin = textContainerOrigin
        let local = dirtyRect.offsetBy(dx: -origin.x, dy: -origin.y)
        let visible = layoutManager.glyphRange(forBoundingRect: local, in: textContainer)
        layoutManager.enumerateLineFragments(forGlyphRange: visible) { [self] _, used, _, glyphs, _ in
            let span = layoutManager.characterRange(forGlyphRange: glyphs, actualGlyphRange: nil)
            if citations.intersects(integersIn: span.location..<NSMaxRange(span)) {
                let bar = NSRect(x: 1, y: used.minY + origin.y, width: 3, height: used.height + 2)
                NSColor.systemTeal.setFill()
                bar.fill()
            }
        }
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if window?.firstResponder === self, event.type == .keyDown,
           event.modifierFlags.intersection([.control, .command, .option, .shift]) == .command {
            switch event.charactersIgnoringModifiers?.lowercased() {
            case "a": selectAll(nil); return true
            case "c" where selectedRange().length > 0: copy(nil); return true
            case "x" where isEditable: cut(nil); return true
            case "v" where isEditable: paste(nil); return true
            case "z" where isEditable && allowsUndo: undoManager?.undo(); return true
            default: break
            }
        } else if window?.firstResponder === self, isEditable, allowsUndo,
                  event.type == .keyDown, event.charactersIgnoringModifiers?.lowercased() == "z",
                  event.modifierFlags.intersection([.control, .command, .option, .shift]) == [.command, .shift] {
            undoManager?.redo()
            return true
        }
        return super.performKeyEquivalent(with: event)
    }
}

@MainActor
final class ActionButton: NSButton {
    private let perform: () -> Void

    init(_ title: String, _ symbol: String? = nil, _ perform: @escaping () -> Void) {
        self.perform = perform
        super.init(frame: .zero)
        target = self
        action = #selector(invoke)
        refusesFirstResponder = true
        bezelStyle = .rounded
        controlSize = .small
        if let symbol {
            image = NSImage(systemSymbolName: symbol, accessibilityDescription: title)
            imagePosition = .imageOnly
            isBordered = false
            contentTintColor = .labelColor
            toolTip = title
            widthAnchor.constraint(equalToConstant: 25).isActive = true
            heightAnchor.constraint(equalToConstant: 24).isActive = true
        } else { self.title = title }
    }
    required init?(coder: NSCoder) { nil }
    @objc private func invoke() { perform() }
}

@MainActor
func caption(_ text: String, strong: Bool = false) -> NSTextField {
    let label = NSTextField(labelWithString: text)
    label.font = .systemFont(ofSize: strong ? 13 : 11, weight: strong ? .semibold : .regular)
    label.textColor = strong ? .labelColor : .secondaryLabelColor
    label.lineBreakMode = .byTruncatingTail
    label.maximumNumberOfLines = 1
    label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    label.setContentHuggingPriority(.defaultLow, for: .horizontal)
    return label
}

@MainActor
func row(_ parts: NSView...) -> NSStackView {
    let stack = NSStackView(views: parts)
    stack.orientation = .horizontal
    stack.distribution = .fill
    stack.alignment = .centerY
    stack.spacing = 6
    return stack
}

@MainActor
func textPane(_ view: NSTextView) -> NSScrollView {
    let scroll = NSScrollView()
    scroll.drawsBackground = false
    scroll.hasVerticalScroller = true
    scroll.autohidesScrollers = true
    view.drawsBackground = false
    view.isEditable = false
    view.isSelectable = true
    view.isRichText = false
    view.font = .systemFont(ofSize: 14)
    view.textColor = .labelColor
    view.isVerticallyResizable = true
    view.isHorizontallyResizable = false
    view.autoresizingMask = [.width]
    view.textContainer?.widthTracksTextView = true
    view.textContainerInset = NSSize(width: 3, height: 5)
    view.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
    scroll.documentView = view
    return scroll
}

private final class Grip: NSStackView {
    override func mouseDown(with event: NSEvent) {
        if (window as? WorkspacePanel)?.usesEdge != true { window?.performDrag(with: event) }
    }
    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let match = super.hitTest(point) else { return nil }
        return match is NSButton ? match : self
    }
    override var acceptsFirstResponder: Bool { false }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

/// The centre of the upper edge resizes from the bottom. Either side moves
/// the panel. The transcript retains its own selection and scrolling surface.
private final class DraftGrip: NSView {
    private var dragging: (y: CGFloat, height: CGFloat)?
    private var hovered = false
    private var handle: NSRect { NSRect(x: bounds.midX - 32, y: 0, width: 64, height: bounds.height) }

    override init(frame: NSRect) {
        super.init(frame: frame)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.inVisibleRect, .activeAlways, .mouseEnteredAndExited],
                                       owner: self, userInfo: nil))
    }
    required init?(coder: NSCoder) { nil }
    override func mouseEntered(with event: NSEvent) { hovered = true; needsDisplay = true }
    override func mouseExited(with event: NSEvent) { hovered = false; needsDisplay = true }
    override func draw(_ dirtyRect: NSRect) {
        guard hovered || dragging != nil else { return }
        NSColor.white.withAlphaComponent(0.48).setFill()
        NSBezierPath(roundedRect: handle.insetBy(dx: 10, dy: (bounds.height - 3) / 2),
                     xRadius: 1.5, yRadius: 1.5).fill()
    }
    override func resetCursorRects() {
        if (window as? WorkspacePanel)?.usesEdge == true { return }
        addCursorRect(handle, cursor: .resizeUpDown)
        addCursorRect(NSRect(x: 0, y: 0, width: handle.minX, height: bounds.height), cursor: .openHand)
        addCursorRect(NSRect(x: handle.maxX, y: 0, width: handle.minX, height: bounds.height), cursor: .openHand)
    }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseDown(with event: NSEvent) {
        guard let panel = window as? WorkspacePanel else { return }
        if panel.usesEdge { panel.chooseDock(); return }
        if event.clickCount == 2 { panel.sizeDraft(manual: nil); return }
        if handle.contains(convert(event.locationInWindow, from: nil)) {
            dragging = (panel.convertPoint(toScreen: event.locationInWindow).y, panel.frame.height)
        } else { panel.performDrag(with: event) }
    }
    override func mouseDragged(with event: NSEvent) {
        guard let panel = window as? WorkspacePanel, let dragging else { return }
        let delta = panel.convertPoint(toScreen: event.locationInWindow).y - dragging.y
        panel.sizeDraft(manual: dragging.height + delta)
    }
    override func mouseUp(with event: NSEvent) {
        if dragging != nil { (window as? WorkspacePanel)?.saveDraftHeight() }
        dragging = nil
        needsDisplay = true
    }
    override func rightMouseDown(with event: NSEvent) { (window as? WorkspacePanel)?.chooseDock() }
}

private final class SheetWidthGrip: NSView {
    var leftSheet = false
    private var start: (width: CGFloat, x: CGFloat)?
    private var hovered = false
    override init(frame:NSRect) {
        super.init(frame:frame)
        addTrackingArea(NSTrackingArea(rect:.zero, options:[.activeAlways,.inVisibleRect,.mouseEnteredAndExited],
                                      owner:self,userInfo:nil))
    }
    required init?(coder:NSCoder) { nil }
    override func mouseEntered(with event:NSEvent) { hovered = true; needsDisplay = true }
    override func mouseExited(with event:NSEvent) { hovered = false; needsDisplay = true }
    override func draw(_ dirtyRect:NSRect) {
        let active = hovered || start != nil
        let bar = NSRect(x:bounds.midX-2,y:bounds.midY-25,width:4,height:50)
        NSColor.black.withAlphaComponent(0.22).setFill()
        NSBezierPath(roundedRect:bar.insetBy(dx:-1,dy:-1),xRadius:3,yRadius:3).fill()
        NSColor.white.withAlphaComponent(active ? 0.84 : 0.42).setFill()
        NSBezierPath(roundedRect:bar,xRadius:2,yRadius:2).fill()
    }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .resizeLeftRight) }
    override func mouseDown(with event: NSEvent) {
        guard let panel = window as? WorkspacePanel else { return }
        if event.clickCount == 2 { panel.resetSidebarWidth(); return }
        start = (panel.frame.width, panel.convertPoint(toScreen:event.locationInWindow).x)
        panel.beginWidthDrag()
        needsDisplay = true
    }
    override func mouseDragged(with event: NSEvent) {
        guard let start, let panel = window as? WorkspacePanel else { return }
        let x = panel.convertPoint(toScreen:event.locationInWindow).x
        panel.dragWidth(start.width + (x - start.x) * (leftSheet ? 1 : -1))
    }
    override func mouseUp(with event: NSEvent) {
        guard start != nil else { return }
        start = nil
        needsDisplay = true
        (window as? WorkspacePanel)?.endWidthDrag()
    }
    override func rightMouseDown(with event:NSEvent) { (window as? WorkspacePanel)?.chooseDock() }
}

extension Notification.Name {
    static let sheetBehaviourChanged = Notification.Name("KKS.sheetBehaviourChanged")
}

/// Each panel owns only its own window. The rest of the desktop remains
/// directly clickable, including gaps between panels on another Space.
@MainActor
final class WorkspacePanel: NSPanel, NSWindowDelegate {
    let body = NSStackView()
    private let key: String
    private let heading = Grip()
    private var sheetEdge: String {
        if isReader { return UserDefaults.standard.string(forKey: "readerEdge") ?? "left" }
        guard isDraft else { return "floating" }
        return dock == 5 ? "left" : dock == 6 ? "right" : "floating"
    }
    var usesEdge: Bool { ["left", "right"].contains(sheetEdge) }
    private let widthGrip = SheetWidthGrip()
    private var outsideMonitors: [Any] = []
    private func removeMonitors() {
        for token in outsideMonitors { NSEvent.removeMonitor(token) }
        outsideMonitors.removeAll()
    }
    @objc private func configureSheet() {
        guard isDraft || isReader else { return }
        removeMonitors()
        let mode = UserDefaults.standard.string(forKey:isDraft ? "draftBehaviour" : "readerBehaviour")
        if mode == "desktop" { collectionBehavior.remove(.canJoinAllSpaces) }
        else { collectionBehavior.insert(.canJoinAllSpaces) }
        guard presented else { return }
        widthGrip.isHidden = !usesEdge
        if usesEdge, let host = contentView {
            let left = sheetEdge == "left"
            widthGrip.leftSheet = left
            widthGrip.autoresizingMask = [.height,left ? .minXMargin : .maxXMargin]
            widthGrip.frame = NSRect(x:left ? host.bounds.width-14 : 0,y:0,width:14,height:host.bounds.height)
            if widthGrip.superview == nil {
                widthGrip.toolTip = "Drag to resize"
                host.addSubview(widthGrip)
            }
        }
        guard mode == "away" else { return }
        let clicks: NSEvent.EventTypeMask = [.leftMouseDown,.rightMouseDown,.otherMouseDown]
        if let token = NSEvent.addGlobalMonitorForEvents(matching:clicks, handler:{ [weak self] _ in
            MainActor.assumeIsolated { self?.hideOnOutsideClick() }
        }) { outsideMonitors.append(token) }
        if let token = NSEvent.addLocalMonitorForEvents(matching:clicks, handler:{ [weak self] event in
            MainActor.assumeIsolated {
                if let self, let other = event.window, other !== self, other.parent !== self,
                   other.level.rawValue <= self.level.rawValue, NSApp.modalWindow == nil {
                    self.hideOnOutsideClick()
                }
            }
            return event
        }) { outsideMonitors.append(token) }
    }
    private func hideOnOutsideClick() {
        if presented { dismiss(slide:true,notify:false) }
    }
    override func orderOut(_ sender: Any?) {
        removeMonitors()
        super.orderOut(sender)
    }
    private var closing: Task<Void, Never>?
    var presented: Bool { isVisible && closing == nil }
    // Two activities may share a screen edge. Keep their views, selections,
    // audio and lifetimes independent. Only the visible one owns the space.
    private weak var companion: WorkspacePanel?
    private weak var lastScreen: NSScreen?
    lazy var swapSidebar: ActionButton = {
        let button = ActionButton(isReader ? "Show Dictation" : "Show Reader",
                                  isReader ? "waveform" : "book") { [weak self] in
            guard let self, let companion else { return }
            companion.show(on:screen)
        }
        button.isHidden = true
        return button
    }()
    func pair(with other: WorkspacePanel?) {
        companion?.companion = nil
        companion?.swapSidebar.isHidden = true
        companion = other
        other?.companion = self
        updateSwitch()
    }
    private var sharesEdge: Bool {
        guard usesEdge, let companion, companion.sheetEdge == sheetEdge else { return false }
        let here = presented ? screen : lastScreen
        let there = companion.presented ? companion.screen : companion.lastScreen
        return here == nil || there == nil || here == there
    }
    private func updateSwitch() {
        guard isReader || isDraft else { return }
        let hidden = !sharesEdge
        swapSidebar.isHidden = hidden
        companion?.swapSidebar.isHidden = hidden
    }
    func hideButton() -> NSButton {
        ActionButton(isReader ? "Hide Reader" : "Hide Dictation","xmark") { [weak self] in
            self?.dismiss(slide:true)
        }
    }
    var arrange: ((Bool) -> Void)?
    private var arrangedForEdge: Bool?
    func toolbarButton(_ button: NSButton) { heading.insertArrangedSubview(button, at: isReader ? 1 : 2) }
    func showPanelTools(_ visible: Bool) { heading.isHidden = !visible }
    // Only the sides facing the desktop fade. A stretched centre keeps the
    // falloff constant while a long draft grows, with no screen sampling.
    private static func veil(_ edges: NSEdgeInsets) -> NSImage {
        let size = NSSize(width: edges.left + 1 + edges.right, height: edges.top + 1 + edges.bottom)
        let image = NSImage(size: size, flipped: false) { rect in
            guard let context = NSGraphicsContext.current?.cgContext else { return false }
            context.saveGState()
            defer { context.restoreGState() }
            context.setBlendMode(.copy)
            for step in 1...64 {
                let t = CGFloat(step) / 64
                context.setFillColor(gray: 0, alpha: t * t * (3 - 2 * t))
                context.fill(CGRect(x: rect.minX + t * edges.left, y: rect.minY + t * edges.bottom,
                                    width: rect.width - t * (edges.left + edges.right),
                                    height: rect.height - t * (edges.top + edges.bottom)))
            }
            return true
        }
        image.capInsets = edges
        image.resizingMode = .stretch
        return image
    }

    private var backdrop: GlassLook?
    private var optical: NSView?
    private var nativeGlass: NSView?
    private var live: LiveGlass?
    private var reduced = false
    private var lineRefresh: Task<Void,Never>?
    private var placement: Int {
        isReader && usesEdge ? (sheetEdge == "left" ? 5 : 6) : (isDraft ? dock : 0)
    }

    private func positionVeil() {
        guard let material, let look = backdrop else { return }
        let size = material.bounds.size
        guard size.width > 1, size.height > 1 else { return }
        let width = min(look.feather, size.width*0.48) / (look.style == .liquid ? 2.8 : 1)
        var edges = GlassFilter.edges(placement, width)
        // Keep a broad horizontal feather from eating a short draft. When
        // the draft grows to fill the work area, neither end is exposed.
        let vertical = min(size.height*0.45, width*0.625, isDraft ? 24 : .infinity)
        if edges.top > 0 { edges.top = vertical }
        if edges.bottom > 0 { edges.bottom = vertical }
        if isDraft, let area = screen?.visibleFrame {
            if frame.maxY >= area.maxY - 0.5 { edges.top = 0 }
            if frame.minY <= area.minY + 0.5 { edges.bottom = 0 }
            if frame.maxX >= area.maxX - 0.5 { edges.right = 0 }
            if frame.minX <= area.minX + 0.5 { edges.left = 0 }
        }
        if #available(macOS 26.0, *), let glass = nativeGlass as? NSGlassEffectView {
            glass.cornerRadius = isDraft && dock != 0 ? 0 : 22
        }
        let edge = Self.veil(edges)
        let image: NSImage
        if look.style == .veil, let root = contentView, !body.arrangedSubviews.isEmpty {
            image = LineVeil.make(in:root,stack:body,feather:look.feather,edge:edge,
                                  draftDock:isDraft ? dock : 0)
        } else { image = edge }
        material.maskImage = image
        tint?.image = image
        if optical != nil || nativeGlass != nil {
            let stretched = NSImage(size:size,flipped:false) { rect in
                image.draw(in:rect,from:.zero,operation:.copy,fraction:1)
                return true
            }
            let cg = stretched.cgImage(forProposedRect:nil,context:nil,hints:nil)
            for view in [optical,nativeGlass].compactMap({$0}) {
                let mask = CALayer()
                mask.frame = view.bounds
                mask.contents = cg
                view.layer?.mask = mask
            }
        }
    }

    @objc private func textMoved(_ note: Notification) {
        guard backdrop?.style == .veil, presented, lineRefresh == nil else { return }
        if let view = note.object as? NSView, view.window !== self || !view.isDescendant(of:body) { return }
        if let storage = note.object as? NSTextStorage,
           !storage.editedMask.contains(.editedCharacters) || !storage.layoutManagers.contains(where: { $0.firstTextView?.window === self }) { return }
        lineRefresh = Task { [weak self] in
            try? await Task.sleep(for:.milliseconds(28))
            guard let self else { return }
            self.lineRefresh = nil
            if self.presented && self.backdrop?.style == .veil { self.positionVeil() }
        }
    }

    private var tint: NSImageView?
    private var material: NSVisualEffectView?
    @objc private func updateTint() {
        applyBackdrop(reduceTransparency: NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency)
    }
    func applyBackdrop(reduceTransparency: Bool) {
        guard let material, let container = material.superview else { return }
        let book = GlassBook.read()
        let side: GlassSide = isReader ? .reader : .draft
        let look = book.look(side)
        backdrop = look
        reduced = reduceTransparency
        material.material = look.style == .bokeh ? .underWindowBackground : .sidebar
        material.alphaValue = look.strength/100
        optical?.alphaValue = look.strength/100
        tint?.alphaValue = look.tint/100
        if #available(macOS 26.0, *), look.style == .liquid, !reduced {
            let glass = nativeGlass as? NSGlassEffectView ?? NSGlassEffectView(frame:container.bounds)
            if nativeGlass == nil {
                glass.wantsLayer = true
                glass.autoresizingMask = [.height,.width]
                glass.style = .clear
                glass.contentView = NSView(frame:glass.bounds)
                container.addSubview(glass,positioned:.above,relativeTo:material)
                nativeGlass = glass
            }
            glass.alphaValue = look.strength/100
        } else {
            nativeGlass?.removeFromSuperview()
            nativeGlass = nil
        }
        if !reduced, UserDefaults.standard.bool(forKey:GlassBook.liveKey) {
            if optical == nil {
                let view = NSView(frame:container.bounds)
                view.layer = CALayer()
                view.wantsLayer = true
                view.autoresizingMask = [.height,.width]
                container.addSubview(view,positioned:.above,relativeTo:material)
                optical = view
                live = LiveGlass()
            }
        } else {
            endOptics()
            live = nil
            optical?.removeFromSuperview()
            optical = nil
        }
        positionVeil()
        if optical?.layer?.contents != nil {
            nativeGlass?.isHidden = true
        }
        updateOptics()
    }

    private func showPixels(_ image: CGImage?) {
        guard let look = backdrop else { return }
        let clear = reduced || look.strength <= 0 || look.radius <= 0
        material?.isHidden = clear || image != nil || nativeGlass != nil
        nativeGlass?.isHidden = clear || image != nil
        optical?.isHidden = clear || image == nil
        optical?.alphaValue = look.strength/100
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        optical?.layer?.contents = image
        CATransaction.commit()
        GlassActivity.shared.report(isReader ? .reader : .draft,showing:image != nil && !clear)
    }

    private func updateOptics() {
        guard !draggingWidth else { return }
        guard let live, let look = backdrop, presented else { endOptics(); return }
        live.update(look,placement:placement,window:self) { [weak self] in self?.showPixels($0) }
    }
    private func endOptics() {
        live?.stop()
        showPixels(nil)
    }
    func windowDidChangeOcclusionState(_ notification: Notification) { updateOptics() }
    func windowDidChangeScreen(_ notification: Notification) { updateOptics() }
    func windowWillClose(_ notification: Notification) { endOptics() }

    @objc private func changedEdge() { if presented { show() } else { updateSwitch() } }
    @objc private func changedDraftDock() {
        dock = UserDefaults.standard.object(forKey:key + ".dock") as? Int ?? place
        if presented { show() } else { updateSwitch() }
    }
    private let place: Int
    private let initial: NSSize
    private var dock: Int
    private var isReader: Bool { key == "workspace.reader" }
    private var isDraft: Bool { key == "workspace.floatingDictation" }
    private var desiredHeight: CGFloat?
    private var manualHeight: CGFloat?
    var draftWidthChanged: (() -> Void)?
    private var measuredWidth: CGFloat?
    var dismissed: (() -> Void)?
    override var canBecomeKey: Bool {
        // A read-only draft never takes the cursor. Editable drafts take
        // keyboard input only on an explicit click, via becomesKeyOnlyIfNeeded.
        func editable(_ view: NSView) -> Bool {
            if let rich = view as? CopyingTextView, rich.editAtCaret != nil { return true }
            if let editor = view as? NSTextView { return editor.isEditable }
            if let field = view as? NSTextField { return field.isEditable }
            return view.subviews.contains(where: editable)
        }
        return !isDraft || editable(body)
    }
    override var canBecomeMain: Bool { false }

    init(_ id: String, _ name: String, _ symbol: String, _ size: NSSize, _ place: Int) {
        self.key = "workspace.\(id)"
        let floatingDraft = id == "floatingDictation"
        self.place = floatingDraft ? Self.defaultDraftDock : place
        self.initial = size
        self.dock = UserDefaults.standard.object(forKey: "workspace.\(id).dock") as? Int ?? self.place
        if floatingDraft, let stored = UserDefaults.standard.object(forKey: "workspace.\(id).height") as? Double {
            manualHeight = CGFloat(stored)
        }
        super.init(contentRect: NSRect(origin: .zero, size: size),
                   styleMask: [.borderless, .nonactivatingPanel, .resizable],
                   backing: .buffered, defer: false)
        title = name
        minSize = NSSize(width: min(300, size.width), height: min(size.height, floatingDraft ? 106 : 210))
        isReleasedWhenClosed = false
        level = .floating
        isFloatingPanel = true
        hidesOnDeactivate = false
        becomesKeyOnlyIfNeeded = true
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        sharingType = .none
        backgroundColor = .clear
        let overlay = floatingDraft || isReader
        hasShadow = !overlay
        isOpaque = false
        let rect = NSRect(origin: .zero, size: size)
        let effect: NSView
        if overlay {
            NotificationCenter.default.addObserver(self,selector:#selector(configureSheet),name:.sheetBehaviourChanged,object:nil)
            appearance = NSAppearance(named: .darkAqua)
            effect = NSView(frame: rect)
            let blur = NSVisualEffectView(frame: rect)
            blur.autoresizingMask = [.width, .height]
            blur.blendingMode = .behindWindow
            blur.material = .sidebar
            blur.state = .active
            effect.addSubview(blur)
            material = blur
            let tint = NSImageView(frame: rect)
            tint.imageScaling = .scaleAxesIndependently
            tint.autoresizingMask = [.width, .height]
            effect.addSubview(tint)
            self.tint = tint
            updateTint()
            for notification in [NSView.boundsDidChangeNotification,NSView.frameDidChangeNotification,NSTextStorage.didProcessEditingNotification] {
                NotificationCenter.default.addObserver(self, selector:#selector(textMoved(_:)),name:notification,object:nil)
            }
            NotificationCenter.default.addObserver(self, selector: #selector(updateTint), name: .overlayTintChanged, object: nil)
            NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(updateTint),
                name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
        } else {
            let glass = NSVisualEffectView(frame: rect)
            glass.blendingMode = .behindWindow
            glass.material = .popover
            glass.state = .active
            effect = glass
        }
        effect.wantsLayer = true
        if !overlay {
            effect.layer?.cornerRadius = 15
            effect.layer?.masksToBounds = true
            effect.layer?.borderWidth = 1
            effect.layer?.borderColor = NSColor.white.withAlphaComponent(0.16).cgColor
        }
        contentView = effect
        body.translatesAutoresizingMaskIntoConstraints = false
        body.orientation = .vertical
        body.spacing = floatingDraft ? 4 : 8
        body.alignment = .leading
        effect.addSubview(body)
        let padding: CGFloat = overlay ? 14 : 12
        NSLayoutConstraint.activate([
            body.leftAnchor.constraint(equalTo: effect.leftAnchor, constant: padding),
            body.rightAnchor.constraint(equalTo: effect.rightAnchor, constant: -padding),
            body.topAnchor.constraint(equalTo: effect.topAnchor, constant: floatingDraft ? 16 : 9),
            body.bottomAnchor.constraint(equalTo: effect.bottomAnchor, constant: floatingDraft ? -6 : -11)
        ])
        delegate = self
        if floatingDraft {
            NotificationCenter.default.addObserver(self, selector: #selector(changedDraftDock),
                                                   name: .draftDockChanged, object: nil)
            let grip = DraftGrip()
            grip.translatesAutoresizingMaskIntoConstraints = false
            effect.addSubview(grip)
            NSLayoutConstraint.activate([
                grip.topAnchor.constraint(equalTo: effect.topAnchor),
                grip.bottomAnchor.constraint(equalTo: body.topAnchor),
                grip.leadingAnchor.constraint(equalTo: body.leadingAnchor),
                grip.trailingAnchor.constraint(equalTo: body.trailingAnchor)
            ])
            return
        }
        if isReader { NotificationCenter.default.addObserver(self, selector: #selector(changedEdge), name: .readerEdgeChanged, object: nil) }
        heading.orientation = .horizontal
        heading.distribution = .fill
        heading.alignment = .centerY
        heading.spacing = 5
        if isReader {
            heading.addArrangedSubview(caption(""))
        } else {
            let icon = NSImageView(image: NSImage(systemSymbolName: symbol, accessibilityDescription: nil) ?? NSImage())
            icon.contentTintColor = .systemTeal
            icon.widthAnchor.constraint(equalToConstant: 18).isActive = true
            icon.imageScaling = .scaleProportionallyDown
            heading.addArrangedSubview(icon)
            heading.addArrangedSubview(caption(name, strong: true))
        }
        heading.addArrangedSubview(ActionButton("Dock panel", "rectangle.split.2x1") { [weak self] in self?.chooseDock() })
        if !isReader {
            heading.addArrangedSubview(ActionButton("Hide panel", "xmark") { [weak self] in self?.dismiss(slide: true) })
        }
        add(heading)
    }

    func add(_ view: NSView) {
        if isReader, view !== heading {
            body.insertArrangedSubview(view, at: body.arrangedSubviews.count - 1)
        } else { body.addArrangedSubview(view) }
        view.widthAnchor.constraint(equalTo: body.widthAnchor).isActive = true
    }

    func show() { show(on:nil) }

    func show(on preferred: NSScreen?) {
        let entering = !presented
        if entering { configureSheet() }
        defer { configureSheet(); updateSwitch(); positionVeil(); updateOptics() }
        let active = entering ? NSScreen.screens.first { $0 == preferred } : self.screen
        guard let screen = active ?? NSScreen.screens.first(where: { $0.frame.contains(NSEvent.mouseLocation) }) ?? NSScreen.main else { return }
        lastScreen = screen
        let area = isDraft ? screen.visibleFrame : screen.visibleFrame.insetBy(dx: 12, dy: 12)
        positionVeil()
        closing?.cancel()
        closing = nil
        contentView?.layer?.removeAnimation(forKey: "slide")
        if arrangedForEdge != usesEdge {
            arrangedForEdge = usesEdge
            // Let the inward grip own the entire edge. The system's resize
            // border can otherwise take the drag and move the docked edge.
            if usesEdge { styleMask.remove(.resizable) }
            else if !styleMask.contains(.resizable) { styleMask.insert(.resizable) }
            if let grip = contentView?.subviews.first(where: { $0 is DraftGrip }) {
                grip.toolTip = usesEdge ? "Click to change position" :
                    "Drag centre to set a minimum height, double-click to fit, drag sides to move, right-click to dock"
                invalidateCursorRects(for: grip)
            }
            arrange?(usesEdge)
        }
        let stored = UserDefaults.standard.string(forKey: key).map(NSRectFromString)
        if usesEdge {
            let edge = screen.visibleFrame
            let requested = isDraft ? (stored?.width ?? initial.width)
                : CGFloat(UserDefaults.standard.object(forKey: "readerSheetWidth") as? Double ?? 464)
            if sharesEdge, let companion, companion.presented {
                setSidebarFrame(width:companion.frame.width, in:edge)
                companion.dismiss(notify:false)
            } else {
                setSidebarFrame(width:requested, in:edge)
            }
            orderFrontRegardless()
            if entering { slideIn(true) }
            return
        }
        var rect = stored ?? NSRect(origin: .zero, size: initial)
        if isDraft { rect.size.height = draftHeight }
        rect.size.width = min(area.width, max(minSize.width, rect.width))
        rect.size.height = min(area.height, max(minSize.height, rect.height))
        if dock != 0 || stored == nil {
            let corner = dock == 0 ? place : dock
            rect.origin.x = [1, 3].contains(corner) ? area.minX : area.maxX - rect.width
            rect.origin.y = corner <= 2 ? area.maxY - rect.height : area.minY
        }
        rect.origin.x = min(max(rect.minX, area.minX), area.maxX - rect.width)
        rect.origin.y = min(max(rect.minY, area.minY), area.maxY - rect.height)
        restoring = true
        setFrame(rect, display: true)
        restoring = false
        orderFrontRegardless()
    }

    private var draggingWidth = false
    private func setSidebarFrame(width: CGFloat, in area: NSRect) {
        let width = min(area.width, max(minSize.width, 380, width.rounded()))
        let x = sheetEdge == "left" ? area.minX : area.maxX - width
        restoring = true
        setFrame(NSRect(x:x, y:area.minY, width:width, height:area.height), display:true)
        restoring = false
    }
    fileprivate func beginWidthDrag() {
        draggingWidth = true
        endOptics()
    }
    fileprivate func dragWidth(_ width: CGFloat) {
        guard draggingWidth, usesEdge, let area = screen?.visibleFrame else { return }
        setSidebarFrame(width:width, in:area)
    }
    fileprivate func endWidthDrag() {
        guard draggingWidth else { return }
        draggingWidth = false
        if usesEdge { rememberSidebarWidth() }
        updateOptics()
    }
    fileprivate func resetSidebarWidth() {
        beginWidthDrag()
        dragWidth(isReader ? 464 : initial.width)
        endWidthDrag()
    }
    private func rememberSidebarWidth() {
        if isDraft {
            var saved = UserDefaults.standard.string(forKey:key).map(NSRectFromString) ?? frame
            saved.size.width = frame.width
            UserDefaults.standard.set(NSStringFromRect(saved), forKey:key)
        } else { UserDefaults.standard.set(Double(frame.width), forKey:"readerSheetWidth") }
    }

    /// Requested height includes the grip and padding (22 pt). Size changes
    /// leave the chosen screen and anchor alone, even as the cursor moves.
    func fitDictation(height: CGFloat) {
        guard isDraft, height.isFinite else { return }
        desiredHeight = ceil(height)
        if !inLiveResize { resizeDraft() }
    }

    // A manual height reserves space for short drafts. It cannot cap a
    // longer draft, including after a window has been closed and reopened.
    private var draftHeight: CGFloat {
        max(manualHeight ?? 0, desiredHeight ?? initial.height)
    }

    fileprivate func sizeDraft(manual: CGFloat?) {
        manualHeight = manual
        resizeDraft()
        if manual == nil { UserDefaults.standard.removeObject(forKey: key + ".height") }
    }

    private func resizeDraft() {
        guard !usesEdge, presented, let area = screen?.visibleFrame else { return }
        var rect = frame
        let top = dock == 1 || dock == 2
        if dock != 0 {
            rect.origin.x = [1,3].contains(dock) ? area.minX : area.maxX - rect.width
            rect.origin.y = top ? area.maxY - rect.height : area.minY
        }
        let room = top ? rect.maxY - area.minY : area.maxY - rect.minY
        let height = max(minSize.height, min(room, draftHeight))
        guard abs(rect.height - height) >= 0.5 || rect.origin != frame.origin else { return }
        if top { rect.origin.y = rect.maxY - height }
        rect.size.height = height
        restoring = true
        setFrame(rect, display: true)
        restoring = false
    }

    fileprivate func saveDraftHeight() {
        guard let requested = manualHeight else { return }
        let floor = max(minSize.height, min(requested, frame.height))
        manualHeight = floor
        UserDefaults.standard.set(Double(floor), forKey: key + ".height")
    }

    private func slideIn(_ entering: Bool) {
        guard !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        let movement = CABasicAnimation(keyPath: "transform.translation.x")
        let dx = (sheetEdge == "left" ? -1 : 1) * frame.width
        movement.fromValue = entering ? 0.95 * dx : 0
        movement.toValue = entering ? 0 : dx
        movement.timingFunction = CAMediaTimingFunction(name: entering ? .easeOut : .easeIn)
        movement.duration = entering ? 0.19 : 0.14
        movement.isRemovedOnCompletion = entering
        movement.fillMode = .forwards
        contentView?.layer?.add(movement, forKey: "slide")
    }

    func dismiss(slide: Bool = false, notify: Bool = true) {
        endWidthDrag()
        removeMonitors()
        closing?.cancel()
        closing = nil
        endOptics()
        if notify { dismissed?() }
        if slide, usesEdge, isVisible, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            slideIn(false)
            closing = Task { [weak self] in
                do { try await Task.sleep(for: .milliseconds(145)) } catch { return }
                self?.orderOut(nil)
                self?.closing = nil
            }
        } else { orderOut(nil) }
    }

    override func cancelOperation(_ sender: Any?) { dismiss() }

    private var restoring = false
    private var priorHeight: CGFloat?
    func windowWillStartLiveResize(_ notification: Notification) {
        endOptics()
        priorHeight = frame.height
    }
    func windowDidResize(_ notification: Notification) {
        if backdrop != nil { positionVeil(); updateOptics() }
        guard isDraft, !restoring || measuredWidth != frame.width else { return }
        measuredWidth = frame.width
        draftWidthChanged?()
    }
    func windowDidMove(_ notification: Notification) {
        defer { updateOptics() }
        if !usesEdge && !restoring && !inLiveResize && isVisible { placed() }
    }

    func placed() {
        dock = 0
        positionVeil()
        UserDefaults.standard.set(0, forKey: key + ".dock")
        UserDefaults.standard.set(NSStringFromRect(frame), forKey: key)
    }

    func windowDidEndLiveResize(_ notification: Notification) {
        defer { updateOptics() }
        if usesEdge {
            rememberSidebarWidth()
            show()
            return
        }
        // Changing only the column width should still let speech grow upwards.
        if isDraft {
            if frame.height != priorHeight {
                manualHeight = frame.height
                saveDraftHeight()
            }
            resizeDraft()
        }
        UserDefaults.standard.set(NSStringFromRect(frame), forKey: key)
        if dock != 0 { show() }
    }

    private static let corners = [(0,"Float here"), (1,"Top left"), (2,"Top right"), (3,"Bottom left"), (4,"Bottom right")]
    static let defaultDraftDock = 6
    private static let edges = [(5, "Left edge"), (6, "Right edge")]
    static let draftPositions = edges + corners
    static let readerPositions = edges + [(0, "Floating")]

    fileprivate func chooseDock() {
        let menu = NSMenu()
        if key == "workspace.reader" {
            for (i, side) in ["left","right"].enumerated() {
                let item = menu.addItem(withTitle: "Slide from " + side, action: #selector(attach(_:)), keyEquivalent: "")
                item.tag = 5 + i
                item.state = sheetEdge == side ? .on : .off
                item.target = self
            }
            menu.addItem(.separator())
        }
        for (id, label) in (isDraft ? Self.draftPositions : Self.corners) {
            let item = menu.addItem(withTitle: label, action: #selector(attach(_:)), keyEquivalent: "")
            item.tag = id
            item.target = self
            item.state = (isDraft || !usesEdge) && dock == id ? .on : .off
        }
        menu.popUp(positioning: nil, at: NSEvent.mouseLocation, in: nil)
    }

    @objc private func attach(_ item: NSMenuItem) {
        dockAt(item.tag)
    }

    func dockAt(_ corner: Int) {
        if key == "workspace.reader" {
            let wasSheet = usesEdge
            UserDefaults.standard.set(corner == 5 ? "left" : corner == 6 ? "right" : "floating", forKey: "readerEdge")
            if usesEdge { show(); return }
            if wasSheet && corner == 0 { show(); placed(); return }
        }
        if corner == 0 {
            let wasSheet = isDraft && usesEdge
            placed()
            if wasSheet { show() }
            return
        }
        dock = corner
        UserDefaults.standard.set(dock, forKey: key + ".dock")
        show()
    }
}

extension Notification.Name {
    static let readerTypographyChanged = Notification.Name("KKSReaderTypographyChanged")
    static let overlayTintChanged = Notification.Name("KKSOverlayTintChanged")
    static let readerEdgeChanged = Notification.Name("KKSReaderEdgeChanged")
    static let draftDockChanged = Notification.Name("KKSDraftDockChanged")
}
