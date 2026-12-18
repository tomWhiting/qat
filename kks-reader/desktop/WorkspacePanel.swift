import AppKit

// The accessory app has no Edit menu to dispatch the usual copy command.
final class CopyingTextView: NSTextView {
    var clickedCharacter: ((Int) -> Void)?
    var listenAtCharacter: ((Int) -> Void)?

    override func mouseDown(with event: NSEvent) {
        super.mouseDown(with: event)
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
            default: break
            }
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

/// Each panel owns only its own window. The rest of the desktop remains
/// directly clickable, including gaps between panels on another Space.
@MainActor
final class WorkspacePanel: NSPanel, NSWindowDelegate {
    let body = NSStackView()
    private let key: String
    private let heading = Grip()
    private var sheetEdge: String {
        key == "workspace.reader" ? UserDefaults.standard.string(forKey: "readerEdge") ?? "right" : "floating"
    }
    var usesEdge: Bool { ["left", "right"].contains(sheetEdge) }
    private var closing: Task<Void, Never>?
    var presented: Bool { isVisible && closing == nil }
    var arrange: ((Bool) -> Void)?
    private var arrangedForEdge: Bool?
    func toolbarButton(_ button: NSButton) { heading.insertArrangedSubview(button, at: 2) }
    @objc private func changedEdge() { if presented { show() } }
    private let place: Int
    private let initial: NSSize
    private var dock: Int
    var dismissed: (() -> Void)?
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }

    init(_ id: String, _ name: String, _ symbol: String, _ size: NSSize, _ place: Int) {
        self.key = "workspace.\(id)"
        self.place = place
        self.initial = size
        self.dock = UserDefaults.standard.object(forKey: "workspace.\(id).dock") as? Int ?? place
        super.init(contentRect: NSRect(origin: .zero, size: size),
                   styleMask: [.borderless, .nonactivatingPanel, .resizable],
                   backing: .buffered, defer: false)
        title = name
        minSize = NSSize(width: min(300, size.width), height: min(size.height, 210))
        isReleasedWhenClosed = false
        level = .floating
        isFloatingPanel = true
        hidesOnDeactivate = false
        becomesKeyOnlyIfNeeded = true
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        sharingType = .none
        backgroundColor = .clear
        hasShadow = true
        isOpaque = false
        let effect = NSVisualEffectView(frame: NSRect(origin: .zero, size: size))
        effect.blendingMode = .behindWindow
        effect.material = .popover
        effect.state = .active
        effect.wantsLayer = true
        effect.layer?.cornerRadius = 15
        effect.layer?.masksToBounds = true
        effect.layer?.borderWidth = 1
        effect.layer?.borderColor = NSColor.white.withAlphaComponent(0.16).cgColor
        contentView = effect
        body.translatesAutoresizingMaskIntoConstraints = false
        body.orientation = .vertical
        body.spacing = 8
        body.alignment = .leading
        effect.addSubview(body)
        NSLayoutConstraint.activate([
            body.leftAnchor.constraint(equalTo: effect.leftAnchor, constant: 12),
            body.rightAnchor.constraint(equalTo: effect.rightAnchor, constant: -12),
            body.topAnchor.constraint(equalTo: effect.topAnchor, constant: 9),
            body.bottomAnchor.constraint(equalTo: effect.bottomAnchor, constant: -11)
        ])
        if id == "reader" { NotificationCenter.default.addObserver(self, selector: #selector(changedEdge), name: .readerEdgeChanged, object: nil) }
        heading.orientation = .horizontal
        heading.distribution = .fill
        heading.alignment = .centerY
        heading.spacing = 5
        let icon = NSImageView(image: NSImage(systemSymbolName: symbol, accessibilityDescription: nil) ?? NSImage())
        icon.contentTintColor = .systemTeal
        icon.widthAnchor.constraint(equalToConstant: 18).isActive = true
        icon.imageScaling = .scaleProportionallyDown
        heading.addArrangedSubview(icon)
        heading.addArrangedSubview(caption(name, strong: true))
        heading.addArrangedSubview(ActionButton("Dock panel", "rectangle.split.2x1") { [weak self] in self?.chooseDock() })
        heading.addArrangedSubview(ActionButton("Hide panel", "xmark") { [weak self] in self?.dismiss(slide: true) })
        add(heading)
        delegate = self
    }

    func add(_ view: NSView) {
        body.addArrangedSubview(view)
        view.widthAnchor.constraint(equalTo: body.widthAnchor).isActive = true
    }

    func show() {
        let screen = NSScreen.screens.first(where: { $0.frame.contains(NSEvent.mouseLocation) }) ?? NSScreen.main
        guard let area = screen?.visibleFrame.insetBy(dx: 12, dy: 12) else { return }
        let entering = !presented
        closing?.cancel()
        closing = nil
        contentView?.layer?.removeAnimation(forKey: "slide")
        (contentView as? NSVisualEffectView)?.material = usesEdge ? .hudWindow : .popover
        if arrangedForEdge != usesEdge {
            arrangedForEdge = usesEdge
            arrange?(usesEdge)
        }
        if usesEdge, let screen {
            let edge = screen.visibleFrame
            let width = min(edge.width, max(380, CGFloat(UserDefaults.standard.object(forKey: "readerSheetWidth") as? Double ?? 464)))
            let x = sheetEdge == "left" ? edge.minX : edge.maxX - width
            restoring = true
            setFrame(NSRect(x: x, y: edge.minY, width: width, height: edge.height), display: true)
            restoring = false
            orderFrontRegardless()
            if entering { slideIn(true) }
            return
        }
        let stored = UserDefaults.standard.string(forKey: key).map(NSRectFromString)
        var rect = stored ?? NSRect(origin: .zero, size: initial)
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

    func dismiss(slide: Bool = false) {
        closing?.cancel()
        closing = nil
        dismissed?()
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
    func windowDidMove(_ notification: Notification) {
        if !usesEdge && !restoring && !inLiveResize && isVisible { placed() }
    }

    func placed() {
        dock = 0
        UserDefaults.standard.set(0, forKey: key + ".dock")
        UserDefaults.standard.set(NSStringFromRect(frame), forKey: key)
    }

    func windowDidEndLiveResize(_ notification: Notification) {
        if usesEdge { UserDefaults.standard.set(Double(frame.width), forKey: "readerSheetWidth"); show(); return }
        UserDefaults.standard.set(NSStringFromRect(frame), forKey: key)
        if dock != 0 { show() }
    }

    private func chooseDock() {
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
        for (id, label) in ["Float here", "Top left", "Top right", "Bottom left", "Bottom right"].enumerated() {
            let item = menu.addItem(withTitle: label, action: #selector(attach(_:)), keyEquivalent: "")
            item.tag = id
            item.target = self
            item.state = !usesEdge && dock == id ? .on : .off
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
        if corner == 0 { placed(); return }
        dock = corner
        UserDefaults.standard.set(dock, forKey: key + ".dock")
        show()
    }
}

extension Notification.Name {
    static let readerEdgeChanged = Notification.Name("KKSReaderEdgeChanged")
}
