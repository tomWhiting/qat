// Isolated AppKit settings and filter trial. Never requests screen access.
import AppKit
import SwiftUI
import CoreImage

@main @MainActor
struct OpticsTrial {
    static func main() async {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let prefs = UserDefaults.standard
        guard Bundle.main.bundleIdentifier != "au.ablative.kks.dictate",
              !prefs.bool(forKey:GlassBook.liveKey) else { exit(1) }
        let saved = prefs.data(forKey:GlassBook.key)
        defer { prefs.set(saved,forKey:GlassBook.key) }
        var book = GlassBook()
        let crop = GlassCrop(display:1,screen:CGRect(x:-1600,y:-20,width:1600,height:1000),
                             panel:CGRect(x:-460,y:0,width:460,height:210))!
        let config = crop.configuration()
        precondition(config.sourceRect == CGRect(x:1140,y:770,width:460,height:210))
        precondition(!config.capturesAudio && !config.showsCursor && config.width == 460 && config.height == 210)
        precondition(GlassCrop(display:1,screen:CGRect(x:0,y:0,width:800,height:600),
                               panel:CGRect(x:-1,y:0,width:400,height:300)) == nil)
        let large = GlassCrop(display:1,screen:CGRect(x:0,y:0,width:3840,height:2160),
                              panel:CGRect(x:0,y:0,width:3000,height:2000))!
        precondition(large.size.width*large.size.height <= 480000)

        let base = CIImage(color:CIColor(red:0.16,green:0.23,blue:0.42)).cropped(to:CGRect(x:0,y:0,width:340,height:198))
        var scene = base
        for i in 1...25 {
            let tile = CGRect(x:i*13,y:20+(i%3)*55,width:5,height:9)
            scene = CIImage(color:.white).cropped(to:tile).composited(over:scene)
        }
        func pixels(_ choice: GlassLook) -> Data {
            let filter = GlassFilter(choice,placement:5,size:scene.extent.size,scale:1)
            let image = filter.render(scene)!
            precondition(image.width == 340 && image.height == 198)
            return image.dataProvider!.data! as Data
        }
        let plain = pixels(GlassLook(style:.frost,radius:0,feather:0,strength:100,tint:0))
        let frost = pixels(GlassStyle.frost.initial)
        precondition(frost != plain)
        for style in [GlassStyle.bokeh,.liquid] {
            var choice = style.initial
            choice.accent = 0
            let minimum = pixels(choice)
            choice.accent = 100
            let maximum = pixels(choice)
            precondition(maximum != minimum && maximum != frost && maximum != plain)
        }
        print("Crop, bounds, Gaussian, bokeh light and liquid displacement passed")

        let panel = WorkspacePanel("reader","Trial","book",NSSize(width:390,height:300),2)
        panel.alphaValue = 0
        panel.ignoresMouseEvents = true
        let view = CopyingTextView()
        view.string = "First line\n\nLast line"
        panel.add(textPane(view))
        panel.show()
        panel.contentView?.layoutSubtreeIfNeeded()
        let effect = panel.contentView!.subviews.compactMap { $0 as? NSVisualEffectView }.first!
        var custom = GlassStyle.bokeh.initial
        custom.accent = 83
        book.set(custom,for:.reader)
        book.set(GlassStyle.liquid.initial,for:.draft)
        book.store()
        precondition(effect.material == .underWindowBackground && effect.alphaValue == 0.99)
        book.set(GlassStyle.liquid.initial,for:.reader)
        book.store()
        if #available(macOS 26.0,*) {
            precondition(panel.contentView!.subviews.contains { $0 is NSGlassEffectView })
        }
        book.set(GlassStyle.veil.initial,for:.reader)
        book.store()
        let restored = GlassBook.read()
        precondition(restored.look(.reader,style:.bokeh) == custom && restored.look(.draft) == GlassStyle.liquid.initial)
        precondition(effect.maskImage?.size == panel.contentView!.bounds.size)
        let size = NSSize(width:140,height:120)
        let edge = NSImage(size:size,flipped:false) { rect in
            NSColor.black.setFill();rect.fill();return true
        }
        let mask = LineVeil.mask(size,rects:[CGRect(x:10,y:50,width:100,height:20)],feather:32,edge:edge)
        let data = NSBitmapImageRep(data:mask.tiffRepresentation!)!
        precondition(data.colorAt(x:data.pixelsWide/2,y:data.pixelsHigh/2)!.alphaComponent > 0.95)
        precondition(data.colorAt(x:data.pixelsWide/2,y:1)!.alphaComponent < 0.01)
        panel.applyBackdrop(reduceTransparency:true)
        precondition(effect.isHidden)
        panel.dismiss()
        print("Side and preset recall, native switches, Veil and reduced transparency passed")

        let controller = NSHostingController(rootView:GlassSettings().padding(20).frame(width:555))
        let window = NSWindow(contentViewController:controller)
        window.isReleasedWhenClosed = false
        window.alphaValue = 0
        window.ignoresMouseEvents = true
        window.orderFrontRegardless()
        try? await Task.sleep(for:.milliseconds(750))
        let host = controller.view
        host.layoutSubtreeIfNeeded()
        let bitmap = host.bitmapImageRepForCachingDisplay(in:host.bounds)!
        host.cacheDisplay(in:host.bounds,to:bitmap)
        let url = URL(fileURLWithPath:CommandLine.arguments[0]).deletingLastPathComponent().appendingPathComponent("appearance.png")
        try! bitmap.representation(using:.png,properties:[:])!.write(to:url)
        precondition(!prefs.bool(forKey:GlassBook.liveKey))
        window.orderOut(nil)
        print("Appearance view rendered",host.bounds)
    }
}
