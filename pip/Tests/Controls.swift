import AppKit

// Only the practice-window view is linked. No Pip delegate, camera or capture.
@main struct Controls {
    @MainActor static func main() throws {
        NSApplication.shared.setActivationPolicy(.accessory)
        let p = Practice()
        p.message("Camera off  ·  Reopen Pip to bring this window back.")
        precondition(p.outlinePermission.isHidden && p.outlines.isHidden)
        func hasLabel(_ text:String) -> Bool {
            p.window.contentView!.subviews.contains { ($0 as? NSTextField)?.stringValue == text && !$0.isHidden }
        }
        p.showOutside(true,canTrace:false)
        p.traceResult("Traced")
        precondition(hasLabel("Estimated only"))
        precondition(!p.outlinePermission.isHidden && p.outlines.isHidden)
        p.showOutside(true,canTrace:true)
        precondition(p.outlinePermission.isHidden && !p.outlines.isHidden && p.outlines.state == .on)
        p.traceResult("Traced")
        precondition(hasLabel("Traced"))
        let page = p.window.contentView!
        page.layoutSubtreeIfNeeded()
        let image = page.bitmapImageRepForCachingDisplay(in:page.bounds)!
        page.cacheDisplay(in:page.bounds,to:image)
        try image.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:"target/controls.png"))
        p.showOutside(true,canTrace:true,automatic:false)
        precondition(!p.outlines.isHidden && p.outlines.state == .off)
        precondition(hasLabel("Estimated only"))
        p.showOutside(false,canTrace:true)
        precondition(p.outlinePermission.isHidden && p.outlines.isHidden)
        print("Window passed with simulated permission missing, automatic, paused and Other apps off.")
    }
}
