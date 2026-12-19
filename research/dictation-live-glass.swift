// Opt-in integration trial. No permission prompt, desktop file or app settings.
// A separate process draws an opaque test card because LiveGlass excludes its own app.
import AppKit

private final class Card: NSView {
    override func draw(_ dirtyRect: NSRect) {
        NSColor(calibratedRed:0.04,green:0.16,blue:0.35,alpha:1).setFill()
        bounds.fill()
        NSColor.white.setFill()
        for x in stride(from:8,to:Int(bounds.width),by:17) {
            for y in stride(from:8,to:Int(bounds.height),by:23) {
                NSRect(x:x,y:y,width:5,height:5).fill()
            }
        }
    }
}

@main @MainActor
struct LiveTrial {
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        Task { @MainActor in
            do { try await run(); exit(0) } catch { print("Failed",error); exit(1) }
        }
        app.run()
    }
    static func run() async throws {
        guard Bundle.main.bundleIdentifier != "au.ablative.kks.dictate" else { exit(2) }
        if CommandLine.arguments.count == 2 {
            let rect = NSRectFromString(CommandLine.arguments[1])
            let card = NSWindow(contentRect:rect,styleMask:.borderless,backing:.buffered,defer:false)
            card.contentView = Card(frame:NSRect(origin:.zero,size:rect.size))
            card.level = .floating
            card.ignoresMouseEvents = true
            card.orderFrontRegardless()
            card.display()
            guard card.frame == rect else { exit(2) }
            FileHandle.standardOutput.write(Data([1]))
            try await Task.sleep(for:.seconds(24))
            card.orderOut(nil)
            return
        }
        guard CGPreflightScreenCaptureAccess(), let screen = NSScreen.main,
              !NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency else {
            print("Skipped. Screen access or transparency unavailable.")
            exit(2)
        }
        let area = screen.visibleFrame
        let rect = NSRect(x:floor(area.midX)-186,y:floor(area.midY)-119,width:372,height:238)
        let cover = rect.insetBy(dx:-24,dy:-24)
        guard area.contains(cover) else { exit(2) }
        let child = Process(), signal = Pipe()
        child.executableURL = Bundle.main.executableURL
        child.arguments = [NSStringFromRect(cover)]
        child.standardOutput = signal
        try child.run()
        defer { if child.isRunning { child.terminate() } }
        guard try signal.fileHandleForReading.read(upToCount:1) == Data([1]) else { throw Failure.card }
        try await Task.sleep(for:.milliseconds(180))
        let prefs = UserDefaults.standard
        var book = GlassBook()
        for side in GlassSide.allCases {
            let key = side == .reader ? "reader" : "floatingDictation"
            let base = "workspace." + key
            prefs.removeVolatileDomain(forName:UserDefaults.argumentDomain)
            prefs.setVolatileDomain([base:NSStringFromRect(rect),base+".dock":0,"readerEdge":"floating",
                                     GlassBook.liveKey:false], forName:UserDefaults.argumentDomain)
            let panel = WorkspacePanel(key,"Trial","book",rect.size,0)
            panel.ignoresMouseEvents = true
            defer { panel.dismiss() }
            panel.add(caption("Generated optics trial"))
            panel.show()
            try await Task.sleep(for:.milliseconds(200))
            guard panel.frame == rect && panel.screen === screen && child.isRunning else { throw Failure.card }
            func image() -> CGImage? {
                panel.contentView!.subviews.compactMap { view -> CGImage? in
                    guard !view.isHidden, view.layer?.mask != nil else { return nil }
                    guard let contents = view.layer?.contents, CFGetTypeID(contents as CFTypeRef) == CGImage.typeID else { return nil }
                    return (contents as! CGImage)
                }.first
            }
            func apply(_ look:GlassLook, live:Bool = true) throws {
                guard panel.frame == rect && child.isRunning else { throw Failure.card }
                book.set(look,for:side)
                var values = prefs.volatileDomain(forName:UserDefaults.argumentDomain)
                values[GlassBook.key] = try PropertyListEncoder().encode(book)
                values[GlassBook.liveKey] = live
                prefs.removeVolatileDomain(forName:UserDefaults.argumentDomain)
                prefs.setVolatileDomain(values,forName:UserDefaults.argumentDomain)
                panel.applyBackdrop(reduceTransparency:false)
            }
            // Compare actual luminance, never image identity or padding bytes.
            func luminance(_ image: CGImage) -> Data {
                let context = CGContext(data:nil,width:372,height:238,bitsPerComponent:8,bytesPerRow:372,
                    space:CGColorSpaceCreateDeviceGray(),bitmapInfo:CGImageAlphaInfo.none.rawValue)!
                context.draw(image,in:CGRect(x:0,y:0,width:372,height:238))
                return Data(bytes:context.data!,count:372*238)
            }
            func contrast(_ pixels: Data) -> Double {
                let mean = Double(pixels.reduce(0) { $0 + Int($1) })/Double(pixels.count)
                return sqrt(pixels.reduce(0.0) { $0 + pow(Double($1)-mean,2) }/Double(pixels.count))
            }
            func pixels(_ look: GlassLook) async throws -> Data {
                let prior = image()
                let baseline = prior.map { luminance($0) }
                try apply(look)
                for _ in 0..<150 {
                    try await Task.sleep(for:.milliseconds(20))
                    if let result = image(), result !== prior, result.width == 372, result.height == 238 {
                        let bytes = luminance(result)
                        if bytes != baseline { return bytes }
                    }
                }
                print("No filtered frame",side,look.style,GlassActivity.shared.active)
                throw Failure.frame
            }
            var frost = GlassStyle.frost.initial
            frost.radius = 2
            let clear = try await pixels(frost)
            let start = ContinuousClock.now
            let prior = image()
            var responded = false
            for r in 3...24 {
                frost.radius = Double(r)
                try apply(frost)
                try await Task.sleep(for:.milliseconds(13))
                if !responded, let shown = image(), shown !== prior, luminance(shown) != clear {
                    responded = true
                    print(side,"first update during drag",start.duration(to:.now))
                }
            }
            guard responded else { throw Failure.effect }
            try await Task.sleep(for:.milliseconds(200))
            frost.radius = 38
            let soft = try await pixels(frost)
            print(side,"contrast at 2 and 38 pt",contrast(clear),contrast(soft))
            guard contrast(clear) > 8, contrast(soft) < contrast(clear)*0.8 else { throw Failure.effect }
            for style in [GlassStyle.bokeh,.liquid] {
                var look = style.initial
                look.accent = 0
                let low = try await pixels(look)
                look.accent = 100
                let high = try await pixels(look)
                let changed = zip(low,high).filter { abs(Int($0.0)-Int($0.1)) >= 2 }.count
                print(side,style,"changed by at least two levels",changed)
                guard changed > 100 && high != soft else { throw Failure.effect }
            }
            try apply(frost,live:false)
            guard image() == nil && !GlassActivity.shared.active.contains(side) else { throw Failure.stop }
            print(side,"live pixels changed for Defocus, Bloom, Bend. Off cleared.")
        }
    }
    enum Failure: Error { case card, frame, effect, stop }
}
