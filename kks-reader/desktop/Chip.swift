import AppKit
import QuartzCore

/// Never becomes key, intercepts a click or changes the insertion point.
@MainActor
final class Chip: NSObject {
    private let panel: NSPanel
    private let title = NSTextField(labelWithString: "")
    private let line = NSTextField(labelWithString: "")
    private let message = NSTextField(wrappingLabelWithString: "")
    private let bars = (0..<9).map { _ in NSView() }
    private let ink = NSColor(calibratedRed: 0.45, green: 0.91, blue: 0.81, alpha: 1)
    private var signal: [9 of CGFloat] = .init(repeating: 0)
    private var link: CADisplayLink?
    private var anchor: NSRect?
    private var pointer = false
    private var alerting = false
    private var small = false
    private var bounds = NSRect.zero
    private let mouseLocation: () -> NSPoint

    init(mouseLocation: @escaping () -> NSPoint = { NSEvent.mouseLocation }) {
        self.mouseLocation = mouseLocation
        let rect = NSRect(x: 0, y: 0, width: 212, height: 40)
        panel = NSPanel(contentRect: rect, styleMask: [.borderless, .nonactivatingPanel],
                        backing: .buffered, defer: false)
        super.init()
        panel.level = .floating
        panel.hidesOnDeactivate = false
        panel.ignoresMouseEvents = true
        panel.isOpaque = false
        panel.hasShadow = true
        panel.backgroundColor = .clear
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        panel.sharingType = .none
        let view = NSView(frame: rect)
        view.wantsLayer = true
        view.layer?.backgroundColor = NSColor(calibratedRed: 0.06, green: 0.1, blue: 0.13, alpha: 0.97).cgColor
        view.layer?.cornerRadius = 11
        view.layer?.borderColor = NSColor.white.withAlphaComponent(0.18).cgColor
        view.layer?.borderWidth = 1
        panel.contentView = view
        title.textColor = ink
        line.textColor = .white
        for label in [title, line] {
            label.maximumNumberOfLines = 1
            label.lineBreakMode = .byTruncatingHead
            view.addSubview(label)
        }
        message.isHidden = true
        message.lineBreakMode = .byWordWrapping
        message.maximumNumberOfLines = 0
        message.cell?.wraps = true
        message.cell?.isScrollable = false
        view.addSubview(message)
        for bar in bars {
            bar.wantsLayer = true
            bar.layer?.cornerRadius = 1
            bar.layer?.backgroundColor = ink.cgColor
            view.addSubview(bar)
        }
        resize(small: false)
        NotificationCenter.default.addObserver(self, selector: #selector(screensChanged),
            name: NSApplication.didChangeScreenParametersNotification, object: nil)
    }

    func resize(small: Bool) {
        if self.small == small && title.frame.width > 0 { return }
        self.small = small
        let width: CGFloat = small ? 172 : 212
        panel.setContentSize(NSSize(width: width, height: small ? 34 : 40))
        title.frame = NSRect(x: 50, y: small ? 17 : 21, width: width - 59, height: 14)
        title.font = .systemFont(ofSize: small ? 10 : 11, weight: .semibold)
        line.frame = NSRect(x: 50, y: small ? 2 : 3, width: width - 59, height: 17)
        line.font = .systemFont(ofSize: small ? 11 : 13, weight: .medium)
        let previous = anchor
        anchor = nil
        if pointer { follow(nil) } else if let previous { follow(previous) }
        level(0)
    }

    private var oneLine = false
    func level(_ value: Int) {
        for i in 0..<8 { signal[i] = signal[i + 1] }
        // One measured peak per worker interval. Expand conversational
        // levels and leave a quiet room close to the baseline.
        let db = 20 * log10(CGFloat(max(1, value)) / 32768)
        signal[8] = min(1, max(0, (db + 53) / 45))
        let middle = panel.frame.height / 2
        for i in 0..<9 {
            let h = 2 + min(middle * 2 - 10, 24) * signal[i]
            bars[i].alphaValue = 0.38 + 0.62 * signal[i]
            bars[i].frame = NSRect(x: CGFloat(9 + i * 4), y: middle - h / 2,
                                   width: 2.5, height: h)
        }
    }

    // Only the live transcript is a tail. Status and error text need the
    // whole panel. Measure the same cell AppKit draws, including wrapping.
    func notice(_ heading: String, _ text: String, alert: Bool = false) {
        let body = NSMutableAttributedString(string: heading, attributes: [
            .font: NSFont.systemFont(ofSize: small ? 11 : 12, weight: .semibold),
            .foregroundColor: alert ? NSColor.systemOrange : ink
        ])
        if !text.isEmpty {
            body.append(NSAttributedString(string: "\n" + text, attributes: [
                .font: NSFont.systemFont(ofSize: small ? 12 : 13),
                .foregroundColor: NSColor.white
            ]))
        }
        message.attributedStringValue = body
        let width = min(small ? 280 : 340, max(140, ceil(message.intrinsicContentSize.width) + 6))
        let area = NSRect(x: 0, y: 0, width: width, height: 10000)
        let height = min(200, ceil(message.cell?.cellSize(forBounds: area).height ?? 48) + 4)
        title.isHidden = true
        line.isHidden = true
        for bar in bars { bar.isHidden = true }
        message.isHidden = false
        panel.setContentSize(NSSize(width: width + 20, height: height + 12))
        message.frame = NSRect(x: 10, y: 6, width: width, height: height)
        let previous = anchor
        anchor = nil
        if pointer { follow(nil) } else if let previous { follow(previous) }
        if !panel.isVisible { panel.orderFrontRegardless() }
    }

    func show(_ heading: String, _ text: String, alert: Bool = false) {
        let restoring = !message.isHidden
        if restoring {
            message.isHidden = true
            message.stringValue = ""
            for bar in bars { bar.isHidden = false }
        }
        let simple = heading.isEmpty
        let width: CGFloat = simple && text.isEmpty ? 52 : (small ? 172 : 212)
        let height: CGFloat = simple ? (small ? 24 : 29) : (small ? 34 : 40)
        if restoring || oneLine != simple || panel.frame.size != NSSize(width: width, height: height) {
            oneLine = simple
            panel.setContentSize(NSSize(width: width, height: height))
            title.isHidden = simple
            line.isHidden = width == 52
            line.frame = NSRect(x: 50, y: simple ? (height - 17) / 2 : (small ? 2 : 3),
                                width: max(0, width - 59), height: 17)
            let previous = anchor
            anchor = nil
            if pointer { follow(nil) } else if let previous { follow(previous) }
        }
        if alerting != alert {
            alerting = alert
            title.textColor = alert ? .systemOrange : ink
            for bar in bars { bar.layer?.backgroundColor = title.textColor?.cgColor }
        }
        if title.stringValue != heading { title.stringValue = heading }
        let tail = text.suffix(180).replacingOccurrences(of: "\n", with: " ")
        if line.stringValue != tail { line.stringValue = tail }
        if !panel.isVisible { panel.orderFrontRegardless() }
    }

    /// Only the pointer needs frame-rate updates. Never call another app here.
    func track(_ caret: NSRect?) {
        if caret == nil, link == nil, let view = panel.contentView {
            link = view.displayLink(target: self, selector: #selector(frame(_:)))
            link?.add(to: .main, forMode: .common)
        } else if caret != nil { stopTracking() }
        follow(caret)
    }

    func stopTracking() {
        link?.invalidate()
        link = nil
    }

    @objc private func frame(_ sender: CADisplayLink) { follow(nil) }

    @objc private func screensChanged() {
        bounds = .zero
        anchor = nil
    }

    func follow(_ caret: NSRect?) {
        let rect = caret ?? NSRect(origin: mouseLocation(), size: .zero)
        guard rect != anchor || pointer != (caret == nil) else { return }
        let point = NSPoint(x: rect.midX, y: rect.midY)
        if !bounds.contains(point) {
            guard let screen = NSScreen.screens.first(where: { $0.frame.contains(point) }) ?? NSScreen.main else { return }
            bounds = screen.visibleFrame.insetBy(dx: 8, dy: 8)
        }
        anchor = rect
        pointer = caret == nil
        let size = panel.frame.size
        let x = min(max(rect.minX + (pointer ? 16 : -14), bounds.minX), bounds.maxX - size.width)
        var y = rect.minY - 12 - size.height
        if y < bounds.minY { y = rect.maxY + 12 }
        let origin = NSPoint(x: x, y: min(max(bounds.minY, y), bounds.maxY - size.height))
        if panel.frame.origin != origin { panel.setFrameOrigin(origin) }
    }

    func hide() {
        stopTracking()
        panel.orderOut(nil)
        line.stringValue = ""
        message.stringValue = ""
        title.stringValue = ""
        signal = .init(repeating: 0)
        level(0)
    }
}
