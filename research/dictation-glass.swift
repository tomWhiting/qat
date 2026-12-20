// Compile with desktop/{WorkspacePanel,Chip,Glass,LiveGlass}.swift. Disposable transparent
// panels only. No worker, system events, clipboard, app activation or capture.
import AppKit
import QuartzCore

@main @MainActor
struct GlassTrial {
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        guard Bundle.main.bundleIdentifier != "au.ablative.kks.dictate" else { fatalError() }
        let settings = UserDefaults.standard
        let keys = ["readerEdge", "workspace.floatingDictation", "workspace.floatingDictation.height",
                    "workspace.floatingDictation.dock", "workspace.reader.dock", "dictationShade", "overlayDim", "overlayBlur", GlassBook.key, GlassBook.liveKey]
        keys.forEach { settings.removeObject(forKey: $0) }
        defer { keys.forEach { settings.removeObject(forKey: $0) } }

        let size = NSSize(width: 390, height: 216)
        precondition(GlassBook.read().look(.draft).tint/100 == 0)
        settings.set(0.46, forKey: "dictationShade")
        precondition(abs(GlassBook.read().look(.draft).tint/100 - 0.0828) < 0.0001)
        settings.removeObject(forKey: "dictationShade")
        // Start with the saved bottom-right layout, then exercise the full-height sidebars.
        settings.set(4, forKey:"workspace.floatingDictation.dock")
        let draft = WorkspacePanel("floatingDictation", "Trial", "waveform", size, 2)
        let reader = WorkspacePanel("reader", "Trial", "book", size, 2)
        for panel in [draft, reader] {
            panel.alphaValue = 0
            panel.ignoresMouseEvents = true
            let glass = panel.contentView!.subviews.compactMap { $0 as? NSVisualEffectView }.first!
            precondition(glass.alphaValue == 0.18 && glass.blendingMode == .behindWindow)
            precondition(glass.material == .sidebar && glass.maskImage != nil)
            let tint = panel.contentView!.subviews.compactMap { $0 as? NSImageView }.first!
            precondition(tint.alphaValue == 0)
            panel.applyBackdrop(reduceTransparency: true)
            precondition(glass.isHidden && panel.body.alphaValue == 1)
            panel.applyBackdrop(reduceTransparency: false)
            precondition(!glass.isHidden)
            settings.set(0.8, forKey: "overlayDim")
            settings.set(0.35, forKey: "overlayBlur")
            NotificationCenter.default.post(name: .overlayTintChanged, object: nil)
            precondition(abs(tint.alphaValue - 0.55) < 0.0001 && abs(glass.alphaValue - 0.35) < 0.0001 && panel.body.alphaValue == 1)
            settings.set(0.0, forKey: "overlayBlur")
            settings.removeObject(forKey: "overlayDim")
            NotificationCenter.default.post(name: .overlayTintChanged, object: nil)
            precondition(glass.isHidden && tint.alphaValue == 0 && panel.body.alphaValue == 1)
            settings.removeObject(forKey: "overlayBlur")
            NotificationCenter.default.post(name: .overlayTintChanged, object: nil)
            precondition(panel.contentView!.layer?.borderWidth == 0 && !panel.hasShadow)
            precondition(panel.contentView!.layer?.cornerRadius == 0)
        }
        let text = CopyingTextView()
        draft.add(textPane(text))
        precondition(!draft.canBecomeKey && draft.body.arrangedSubviews.count == 1)
        text.isEditable = true
        precondition(draft.canBecomeKey && text.needsPanelToBecomeKey)
        draft.fitDictation(height: 142)
        draft.show()
        let area = draft.screen!.visibleFrame
        precondition(draft.presented && !draft.isKeyWindow)
        guard draft.frame.maxX == area.maxX && draft.frame.minY == area.minY else {
            print("FAIL right gap", area.maxX - draft.frame.maxX, "bottom gap", draft.frame.minY - area.minY)
            exit(1)
        }
        precondition(draft.frame.height == 142)
        let glass = draft.contentView!.subviews.compactMap { $0 as? NSVisualEffectView }.first!
        let fade = glass.maskImage!.capInsets
        precondition(fade.top > 0 && fade.left > 0 && fade.right == 0 && fade.bottom == 0)
        // Draw only the generated mask into memory, never the desktop. The
        // exposed sides fade towards zero and docked sides stay continuous.
        let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 320, pixelsHigh: 120,
                                      bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                      colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
        glass.maskImage!.draw(in: NSRect(x: 0, y: 0, width: 320, height: 120), from: .zero, operation: .copy, fraction: 1)
        NSGraphicsContext.restoreGraphicsState()
        func alpha(_ x: Int, _ y: Int) -> CGFloat { bitmap.colorAt(x: x, y: 119 - y)!.alphaComponent }
        print("Mask alpha, left-to-right", alpha(0, 4), alpha(32, 4), alpha(318, 4))
        print("Mask alpha, top-to-bottom", alpha(318, 119), alpha(318, 108), alpha(318, 0))
        guard alpha(0, 4) < 0.05, alpha(318, 119) < 0.05, alpha(318, 0) > 0.95,
              (0.3...0.7).contains(alpha(32, 4)), (0.3...0.7).contains(alpha(318, 108)) else { exit(1) }
        var book = GlassBook()
        var wide = GlassStyle.bokeh.initial
        wide.feather = 240
        book.set(wide,for:.draft)
        book.store()
        let short = glass.maskImage!.capInsets
        draft.fitDictation(height: 1e6)
        let full = glass.maskImage!.capInsets
        let fits = glass.frame == draft.contentView!.bounds
        print("Vertical fade at maximum feather, short and full", short.top, short.bottom, full.top, full.bottom, "fills",fits)
        guard short.top <= 24, short.bottom == 0, full.top == 0, full.bottom == 0, fits else { exit(1) }
        book.set(GlassStyle.liquid.initial,for:.draft)
        book.store()
        if #available(macOS 26.0,*) {
            let liquid = draft.contentView!.subviews.compactMap { $0 as? NSGlassEffectView }.first!
            precondition(liquid.cornerRadius == 0)
        }
        // A short footer must reach the corner even without help from blur.
        let root = NSView(frame:NSRect(x:0,y:0,width:140,height:120))
        let stack = NSStackView(frame:root.bounds)
        root.addSubview(stack)
        let footer = caption("Control")
        stack.addArrangedSubview(footer)
        footer.frame = NSRect(x:8,y:6,width:80,height:24)
        let opaque = NSImage(size:root.bounds.size,flipped:false) { rect in
            NSColor.black.setFill(); rect.fill(); return true
        }
        for dock in [0,4,6] {
            let veil = LineVeil.make(in:root,stack:stack,feather:0,edge:opaque,draftDock:dock)
            let pixels = NSBitmapImageRep(data:veil.tiffRepresentation!)!
            let corner = pixels.colorAt(x:pixels.pixelsWide-1,y:pixels.pixelsHigh-1)!.alphaComponent
            print("Veil, dock",dock,"corner",corner)
            guard corner == (dock == 0 ? 0 : 1) else { exit(1) }
        }
        book.set(GlassStyle.frost.initial,for:.draft)
        book.store()
        draft.fitDictation(height:142)
        draft.dockAt(1)
        let reverse = glass.maskImage!.capInsets
        precondition(reverse.top == 0 && reverse.left == 0 && reverse.right > 0 && reverse.bottom > 0)
        precondition(draft.frame.minX == area.minX && draft.frame.maxY == area.maxY)
        draft.dockAt(4)
        draft.fitDictation(height: 230)
        precondition(draft.frame.minY == area.minY && draft.frame.height == 230)
        var widthEvents = 0
        draft.draftWidthChanged = { widthEvents += 1 }
        draft.windowWillStartLiveResize(Notification(name: NSWindow.willStartLiveResizeNotification))
        draft.setContentSize(NSSize(width: 408, height: 230))
        draft.windowDidEndLiveResize(Notification(name: NSWindow.didEndLiveResizeNotification))
        draft.fitDictation(height: 245)
        precondition(draft.frame.width == 408 && draft.frame.height == 245 && widthEvents == 1)
        draft.fitDictation(height: 230)
        draft.contentView!.layoutSubtreeIfNeeded()
        let content = draft.contentView!
        let grip = content.hitTest(NSPoint(x: content.frame.midX, y: content.frame.maxY - 8))!
        func mouse(_ kind: NSEvent.EventType, dy: CGFloat = 0, clicks: Int = 1) -> NSEvent {
            let location = grip.convert(NSPoint(x: grip.bounds.midX, y: grip.bounds.midY + dy), to: nil)
            return NSEvent.mouseEvent(with: kind, location: location, modifierFlags: [], timestamp: 0,
                                      windowNumber: draft.windowNumber, context: nil, eventNumber: 1,
                                      clickCount: clicks, pressure: 1)!
        }
        grip.mouseDown(with: mouse(.leftMouseDown))
        grip.mouseDragged(with: mouse(.leftMouseDragged, dy: -20))
        grip.mouseUp(with: mouse(.leftMouseUp))
        draft.fitDictation(height: 142)
        precondition(draft.frame.height == 210)
        let reopened = WorkspacePanel("floatingDictation", "Reopened", "waveform", size, 4)
        reopened.alphaValue = 0
        reopened.ignoresMouseEvents = true
        reopened.fitDictation(height: 142)
        reopened.show()
        precondition(reopened.frame.height == 210)
        reopened.fitDictation(height: 260)
        precondition(reopened.frame.minY == area.minY && reopened.frame.height == 260)
        reopened.dismiss()
        draft.fitDictation(height: 1e6)
        precondition(draft.frame.minY == area.minY && draft.frame.maxY == area.maxY)
        draft.fitDictation(height: 142)
        precondition(draft.frame.height == 210)
        draft.contentView!.layoutSubtreeIfNeeded()
        grip.mouseDown(with: mouse(.leftMouseDown, clicks: 2))
        precondition(draft.frame.minY == area.minY && draft.frame.height == 142)
        // Switch a previously floating draft to Reader's right-hand counterpart.
        draft.dockAt(0)
        draft.setFrameOrigin(NSPoint(x:area.maxX-draft.frame.width-20,y:area.minY+22))
        draft.placed()
        draft.dockAt(6)
        draft.fitDictation(height: 112)
        let right = glass.maskImage!.capInsets
        guard draft.frame.minY == area.minY, draft.frame.maxY == area.maxY,
              draft.frame.maxX == area.maxX, right.left > 0, right.top == 0,
              right.bottom == 0, right.right == 0 else {
            print("FAIL right sheet gaps",area.maxX-draft.frame.maxX,area.maxY-draft.frame.maxY,draft.frame.minY-area.minY)
            exit(1)
        }
        let readerWidth = settings.double(forKey:"readerSheetWidth")
        draft.windowWillStartLiveResize(Notification(name:NSWindow.willStartLiveResizeNotification))
        draft.setContentSize(NSSize(width:430,height:area.height-50))
        draft.windowDidEndLiveResize(Notification(name:NSWindow.didEndLiveResizeNotification))
        precondition(draft.frame.width == 430 && draft.frame.maxX == area.maxX && draft.frame.height == area.height)
        precondition(settings.double(forKey:"readerSheetWidth") == readerWidth)
        draft.windowDidMove(Notification(name:NSWindow.didMoveNotification))
        let next = WorkspacePanel("floatingDictation","Next","waveform",size,4)
        next.alphaValue = 0
        next.ignoresMouseEvents = true
        next.show()
        precondition(next.frame == draft.frame && next.usesEdge)
        next.dismiss()
        draft.dockAt(4)
        precondition(draft.frame.height == 112 && draft.frame.maxX == area.maxX && draft.frame.minY == area.minY)
        print("Right sheet, relaunch and lower right growth passed")
        let more = ActionButton("More") {}
        reader.toolbarButton(more)
        reader.add(textPane(CopyingTextView()))
        reader.show()
        precondition(reader.usesEdge && reader.frame.minX == reader.screen!.visibleFrame.minX)
        precondition(more.isDescendant(of: reader.body.arrangedSubviews.last!))
        reader.dockAt(6)
        precondition(reader.frame.maxX == reader.screen!.visibleFrame.maxX)
        reader.dismiss()
        precondition(draft.presented && !reader.presented)
        draft.dismiss()

        let location = NSPoint(x: area.midX, y: area.midY)
        let chip = Chip(mouseLocation: { location })
        let panel = app.windows.compactMap { $0 as? NSPanel }.first { !($0 is WorkspacePanel) && $0.ignoresMouseEvents }!
        panel.alphaValue = 0
        let layers = panel.contentView!.layer!.sublayers!.compactMap { $0 as? CAShapeLayer }
        for small in [false, true] {
            chip.resize(small: small)
            chip.show("", "Trial")
            chip.countdown(0.75, paused: false)
            precondition(panel.frame.width == (small ? 26 : 32) && !panel.isKeyWindow)
            let ring = layers.first { !$0.isHidden && $0.strokeEnd == 0.75 }!
            precondition(ring.path!.boundingBox.width >= 16 && ring.path!.boundingBox.height >= 16)
            chip.countdown(0.25, paused: true)
            precondition(ring.strokeEnd == 0.25 && layers.filter { !$0.isHidden }.count == 3)
            chip.notice("Done", "Saved")
            precondition(layers.allSatisfy(\.isHidden))
            chip.countdown(1, paused: false)
            chip.show("", "")
            precondition(panel.frame.width == 52 && layers.allSatisfy(\.isHidden))
            chip.hide()
        }
        print("Glass passed. Edge contact, directional falloff, reduced transparency, dim and blur, draft growth, manual height, reset, keyboard eligibility, reader sides and footer, independent dismissal, countdown transitions in two sizes.")
    }
}
