// Compile with one version of Chip.swift. No Dictate, worker, input field or mic.
import AppKit
import QuartzCore

@main @MainActor
struct Measure {
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let chip = Chip()
        guard let screen = NSScreen.main else { fatalError("A display is required") }
        let area = screen.visibleFrame
        let base = NSRect(x: area.midX - 80, y: area.midY, width: 0, height: 19)
        chip.follow(base)
        guard let panel = app.windows.compactMap({ $0 as? NSPanel }).first(where: {
            $0.ignoresMouseEvents && $0.level == .floating
        }) else { fatalError("No chip") }
        let origin = panel.frame.origin
        func sample(_ kind: String, _ count: Int) {
            chip.follow(base)
            CATransaction.flush()
            let cpu = clock_gettime_nsec_np(CLOCK_PROCESS_CPUTIME_ID)
            let start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW)
            for i in 0..<count {
                switch kind {
                case "still": chip.follow(base)
                case "move": chip.follow(base.offsetBy(dx: CGFloat(i % 120), dy: 0))
                default: chip.level((i * 107) % 30000)
                }
                if i % 100 == 99 { CATransaction.flush() }
            }
            CATransaction.flush()
            let wall = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start
            let used = clock_gettime_nsec_np(CLOCK_PROCESS_CPUTIME_ID) - cpu
            let shift = kind == "move" ? CGFloat((count - 1) % 120) : 0
            precondition(abs(panel.frame.minX - origin.x - shift) < 1 && !panel.isVisible)
            print(kind, count, "wall ns/op", wall / UInt64(count), "cpu ns/op", used / UInt64(count))
        }
        print("window", panel.frame.size, "screen", area.size)
        for count in [240, 6000, 6000, 6000, 6000, 6000] {
            for kind in ["still", "move", "level"] { sample(kind, count) }
        }
    }
}
