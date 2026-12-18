// Exercise the shipping display link with a synthetic mouse on this screen.
// No user input, audio, AX client, shortcuts, writes or screen capture.
import AppKit
import QuartzCore

@main @MainActor
final class Frames: NSObject, NSApplicationDelegate {
    private var ticks: [CFTimeInterval] = []
    private var chip: Chip?
    private var start = 0.0
    private var origin = NSPoint.zero

    static func main() {
        let app = NSApplication.shared
        let delegate = Frames()
        app.delegate = delegate
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        guard let screen = NSScreen.main else { fatalError("No display") }
        let area = screen.visibleFrame
        print("display", screen.maximumFramesPerSecond, "Hz maximum")
        origin = NSPoint(x: area.maxX - 404, y: area.minY + 80)
        ticks.reserveCapacity(600)
        start = CACurrentMediaTime()
        let chip = Chip(mouseLocation: { [unowned self] in
            let t = CACurrentMediaTime() - self.start
            self.ticks.append(t)
            return NSPoint(x: self.origin.x + 72 + 72 * sin(t * 5), y: self.origin.y)
        })
        self.chip = chip
        chip.track(nil)
        chip.show("Chip timing", "Mic off")
        Task { @MainActor in
            try await Task.sleep(for: .seconds(3))
            chip.stopTracking()
            let n = ticks.count
            let d = zip(ticks.dropFirst(), ticks).compactMap { later, earlier in
                earlier > 0.25 ? (later - earlier) * 1000 : nil
            }.sorted()
            chip.hide()
            try await Task.sleep(for: .milliseconds(200))
            print("pointer calls", n, "steady intervals", d.count, "after stop", ticks.count - n)
            guard d.count > 2, n == ticks.count else { fatalError("Display link did not start or stop") }
            print("milliseconds median", d[d.count / 2], "p95", d[d.count * 95 / 100], "max", d.last!)
            NSApp.stop(nil)
            NSApp.postEvent(NSEvent.otherEvent(with: .applicationDefined, location: .zero, modifierFlags: [],
                timestamp: 0, windowNumber: 0, context: nil, subtype: 0, data1: 0, data2: 0)!, atStart: false)
        }
    }
}
