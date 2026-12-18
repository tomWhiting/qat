// Generated notices. No Accessibility, microphone or field activity.
import AppKit

@main @MainActor
struct CheckNotices {
    static func main() throws {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let chip = Chip()
        let area = NSScreen.main!.visibleFrame
        let anchor = NSRect(x: area.maxX - 12, y: area.minY + 12, width: 0, height: 15)
        let panel = app.windows.compactMap { $0 as? NSPanel }.first { $0.ignoresMouseEvents }!
        let view = panel.contentView!
        let labels = view.subviews.compactMap { $0 as? NSTextField }
        for small in [false, true] {
            chip.resize(small: small)
            chip.follow(anchor)
            for text in ["Copy the full text from Recent dictations.",
                         "Check mute or input device",
                         "Choose Transcribe microphone in background again",
                         "No accessible selection. Copy it and choose Use Clipboard."] {
                chip.notice("Typing stopped", text, alert: true)
                view.layoutSubtreeIfNeeded()
                let label = labels.first { !$0.isHidden }!
                precondition(label.stringValue == "Typing stopped\n" + text)
                let required = label.cell!.cellSize(forBounds: NSRect(x: 0, y: 0, width: label.bounds.width, height: 10000))
                precondition(label.bounds.height >= required.height && area.contains(panel.frame))
                let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds)!
                view.cacheDisplay(in: view.bounds, to: rep)
                try rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "Notice-\(small).png"))
                chip.show("", "live transcript")
                precondition(panel.frame.width == (small ? 172 : 212))
                precondition(labels.first(where: { !$0.isHidden })?.stringValue == "live transcript")
                chip.show("", "")
                precondition(panel.frame.width == 52)
            }
        }
        chip.hide()
        print("8 notices, two sizes, edge placement, transcript and meter restoration passed")
    }
}
