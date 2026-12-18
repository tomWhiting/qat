// Hidden AppKit views, application callbacks only. No devices, external fields,
// playback, system clipboard or writes to the user's library.
import AppKit

@main @MainActor
struct VoicePanelTrial {
    static func main() async throws {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.accessory)
        let view = VoicePanel()
        let history = VoiceHistory(minutes: 1, rolling: true)
        let decoder = JSONDecoder()
        var sent = [VoiceClip]()
        var copied = ""
        view.copyText = { copied = $0 }
        view.send = { clip, _ in sent.append(clip) }
        func children(_ v: NSView) -> [NSView] { [v] + v.subviews.flatMap(children) }
        let views = children(view.panel.body)
        let text = views.compactMap { $0 as? CopyingTextView }.first!
        let bars = views.compactMap { $0 as? NSStepper }
        precondition(bars.count == 2)
        let modes = views.compactMap { $0 as? NSSegmentedControl }.first!
        func button(_ label: String) -> ActionButton {
            views.compactMap { $0 as? ActionButton }.first { $0.title == label || $0.toolTip == label }!
        }
        var staged = false
        while let line = readLine() {
            let e = try decoder.decode(Reading.self, from: Data(line.utf8))
            try history.accept(e)
            if e.kind == "listening" { view.add(history) }
            if e.kind == "draft" && !e.original.isEmpty && !staged {
                view.reload()
                button("Copy live draft").performClick(nil)
                precondition(copied == e.original)
                staged = true
            }
        }
        precondition(staged && !view.panel.isVisible)
        history.close()
        view.reload()
        precondition(text.string.contains("station"))
        let page = view.panel.contentView!
        page.layoutSubtreeIfNeeded()
        if let bitmap = page.bitmapImageRepForCachingDisplay(in: page.bounds) {
            page.cacheDisplay(in: page.bounds, to: bitmap)
            try bitmap.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "GeneratedTimeline.png"))
        }
        let original = text.string
        button("Copy").performClick(nil)
        precondition(copied == original)
        for (index, expected) in [(1, "Speaker"), (2, "emotions"), (3, "garden")] {
            modes.selectedSegment = index
            precondition(NSApp.sendAction(modes.action!, to: modes.target, from: modes))
            precondition(text.string.contains(expected))
        }
        let scale = views.compactMap { $0 as? ClipScale }.first!
        func mouse(_ type: NSEvent.EventType, _ x: CGFloat) -> NSEvent {
            let point = scale.convert(NSPoint(x: x, y: 12), to: nil)
            return NSEvent.mouseEvent(with: type, location: point, modifierFlags: [], timestamp: 0,
                windowNumber: view.panel.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
        }
        scale.mouseDown(with: mouse(.leftMouseDown, 5))
        scale.mouseDragged(with: mouse(.leftMouseDragged, scale.bounds.width / 4))
        scale.mouseUp(with: mouse(.leftMouseUp, scale.bounds.width / 4))
        precondition(bars[0].integerValue > history.end / 5 && bars[0].integerValue < history.end / 3)
        scale.mouseDown(with: mouse(.leftMouseDown, scale.bounds.width - 5))
        scale.mouseDragged(with: mouse(.leftMouseDragged, scale.bounds.width * 0.75))
        scale.mouseUp(with: mouse(.leftMouseUp, scale.bounds.width * 0.75))
        precondition(bars[1].integerValue > history.end * 2 / 3 && bars[1].integerValue < history.end * 4 / 5)
        button("Dismiss emotion estimates for this take").performClick(nil)
        for (bar, value) in zip(bars, [2000, 80000]) {
            bar.integerValue = value
            precondition(NSApp.sendAction(bar.action!, to: bar.target, from: bar))
        }
        button("Open in Reader").performClick(nil)
        precondition(sent.count == 1 && sent[0].samples.count == 156000)
        precondition(!sent[0].marks.contains(where: \.inferred))
        button("Last 30s").performClick(nil)
        button("Read aloud").performClick(nil)
        precondition(sent.count == 2 && sent[1].raw == original)
        button("Forget this take").performClick(nil)
        view.reload()
        precondition(!button("Copy").isEnabled && !button("Read aloud").isEnabled)
        let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
            .appendingPathComponent("voice-trial-" + UUID().uuidString)
        func store() async throws -> Contexts {
            let c = Contexts(root: root)
            c.load()
            for _ in 0..<100 where !c.ready { try await Task.sleep(for: .milliseconds(20)) }
            precondition(c.ready)
            return c
        }
        let first = try await store()
        var item = Material(sent[1].raw, from: "Generated clip")
        item.voice = sent[1]
        first.add(item)
        precondition(!FileManager.default.fileExists(atPath: root.path))
        first.save([item])
        for _ in 0..<100 where first.saved.isEmpty { try await Task.sleep(for: .milliseconds(20)) }
        let second = try await store()
        let loaded = second.saved.first!
        precondition(loaded.text == original && loaded.voice!.samples == sent[1].samples)
        precondition(loaded.voice!.marks.count == sent[1].marks.count)
        precondition(!loaded.voice!.marks.contains(where: \.inferred))
        print("Reader library stored only after Keep and reloaded the original, timing and samples.")
        print("Live draft, original, signals, speakers, timing, dismissal, trim, Reader payload and forget passed")
    }
}
