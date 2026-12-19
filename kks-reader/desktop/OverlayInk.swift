import SwiftUI

// Keep dynamic system colours until the user picks an explicit sRGB colour.
struct OverlayInk: Codable, Equatable {
    struct RGB: Codable, Equatable {
        var r, g, b: Double
        init?(_ color: Color) {
            guard let c = NSColor(color).usingColorSpace(.sRGB) else { return nil }
            r = c.redComponent
            g = c.greenComponent
            b = c.blueComponent
        }
        var color: NSColor { NSColor(srgbRed:r,green:g,blue:b,alpha:1) }
    }
    var bodyColor, accentColor, voiceColor, backingColor, passageColor: RGB?
    var fill = 0.0
    var glow = 0.072
    var feather = 5.0
    var shadow = 0.0
    var underline = false
    var changeWord = true

    var body: NSColor { bodyColor?.color ?? .labelColor }
    var accent: NSColor { accentColor?.color ?? .systemTeal }
    var word: NSColor { voiceColor?.color ?? .controlAccentColor }
    var backing: NSColor { backingColor?.color ?? .black }
    var passage: NSColor { passageColor?.color ?? .systemTeal }

    static func initial(_ side:GlassSide) -> Self { Self(shadow:side == .draft ? 0.8 : 0) }
    static func key(_ side:GlassSide) -> String { "overlay.ink.v1." + side.rawValue }
    static func read(_ side:GlassSide) -> Self {
        guard let data = UserDefaults.standard.data(forKey:key(side)),
              let value = try? JSONDecoder().decode(Self.self,from:data),
              (0...1).contains(value.fill), (0...1).contains(value.glow),
              (0...1).contains(value.shadow), (0...12).contains(value.feather) else { return initial(side) }
        return value
    }
    @MainActor func save(_ side:GlassSide) {
        guard let data = try? JSONEncoder().encode(self) else { return }
        UserDefaults.standard.set(data,forKey:Self.key(side))
        NotificationCenter.default.post(name:.readerTypographyChanged,object:side.rawValue)
    }
    @MainActor func applyShadow(_ view:NSView?) {
        guard let view else { return }
        view.wantsLayer = true
        view.layer?.shadowColor = NSColor.black.cgColor
        view.layer?.shadowOffset = CGSize(width:0,height:-1)
        view.layer?.shadowRadius = 2
        view.layer?.shadowOpacity = Float(shadow)
    }
}

struct InkControls: View {
    let side: GlassSide
    @SwiftUI.Binding var ink: OverlayInk

    private func colour(_ name:String,_ slot:WritableKeyPath<OverlayInk,OverlayInk.RGB?>,_ current:NSColor) -> some View {
        ColorPicker(name,selection:SwiftUI.Binding(get:{ Color(nsColor:current) },set:{
            ink[keyPath:slot] = OverlayInk.RGB($0)
        }),supportsOpacity:false)
    }
    private func amount(_ name:String,_ value:SwiftUI.Binding<Double>,_ max:Double = 1) -> some View {
        HStack {
            Text(name).frame(width:105,alignment:.leading)
            Slider(value:value,in:0...max,step:max == 1 ? 0.01 : 1).accessibilityLabel(name)
            Text(max == 1 ? "\(Int((100*value.wrappedValue).rounded()))%" : "\(Int(value.wrappedValue)) pt")
                .monospacedDigit().frame(width:52,alignment:.trailing)
        }
    }
    var body: some View {
        VStack(alignment:.leading,spacing:8) {
            HStack {
                Text(side == .reader ? "Text & spoken words" : "Text & live edits").bold()
                Spacer()
                Button("Reset text") { ink = .initial(side) }
            }
            HStack(spacing:14) {
                colour("Text",\.bodyColor,ink.body)
                colour("Accent",\.accentColor,ink.accent)
                colour(side == .reader ? "Passage" : "Edit",\.passageColor,ink.passage)
            }
            amount("Text shadow",$ink.shadow)
            amount(side == .reader ? "Passage glow" : "Edit glow",$ink.glow)
            amount("Soft edge",$ink.feather,12)
            if side == .reader {
                HStack {
                    Toggle("Colour word",isOn:$ink.changeWord)
                    colour("Word",\.voiceColor,ink.word).labelsHidden().disabled(!ink.changeWord)
                    Toggle("Underline",isOn:$ink.underline)
                    Spacer()
                    colour("Behind word",\.backingColor,ink.backing)
                }
                amount("Word fill",$ink.fill)
                Button("High contrast") {
                    ink.changeWord = true
                    ink.voiceColor = .init(.white)
                    ink.backingColor = .init(.black)
                    ink.fill = 0.94
                    ink.underline = true
                    ink.shadow = 0.85
                    ink.glow = 0.25
                }
                Text("Exact word timing lights the current word. A linked paraphrase highlights the source passage.").font(.caption)
            }
        }
    }
}

// Use the same layout manager for the sample and both overlays.
struct InkSample: NSViewRepresentable {
    let side: GlassSide
    let ink: OverlayInk
    let size: Double
    let family: String
    func makeNSView(context:Context) -> NSTextView {
        let view = NSTextView()
        view.isEditable = false
        view.isSelectable = false
        view.drawsBackground = false
        view.appearance = NSAppearance(named:.darkAqua)
        view.textContainer?.widthTracksTextView = true
        view.textContainerInset = NSSize(width:4,height:8)
        ReadingLight().install(on:view)
        return view
    }
    func updateNSView(_ view:NSTextView, context:Context) {
        guard let light = view.layoutManager as? ReadingLight else { return }
        light.show([])
        let text = side == .reader ? "The blue hour\nLights on the water" : "I’d like to keep the light\nbehind the words."
        view.string = text
        view.font = family == "System" ? .systemFont(ofSize:size) : NSFont(name:family,size:size) ?? ReaderTypography.font(size)
        view.textColor = ink.body
        view.alignment = side == .reader ? .left : .right
        ink.applyShadow(view)
        light.configure(ink)
        light.show([(text as NSString).range(of:side == .reader ? "Lights on the water" : "behind the words.")],
                   word:side == .reader ? (text as NSString).range(of:"water") : nil)
    }
}
