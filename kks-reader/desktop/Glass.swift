import AppKit
import CoreImage
import Combine

enum GlassSide: String, CaseIterable, Codable, Sendable {
    case reader = "Reader", draft = "Dictation"
    var other: Self { self == .reader ? .draft : .reader }
}

@MainActor
final class GlassActivity: ObservableObject {
    static let shared = GlassActivity()
    @Published private(set) var active = Set<GlassSide>()
    func report(_ side: GlassSide, showing: Bool) {
        guard active.contains(side) != showing else { return }
        if showing { active.insert(side) } else { active.remove(side) }
    }
}

enum GlassStyle: String, CaseIterable, Codable, Sendable {
    case frost = "Frost", bokeh = "Bokeh", liquid = "Liquid", veil = "Veil"

    var initial: GlassLook {
        switch self {
        case .frost:  GlassLook(style:self, radius:17, feather:82, strength:90, tint:11)
        case .bokeh:  GlassLook(style:self, radius:29, feather:142, strength:99, tint:5)
        case .liquid: GlassLook(style:self, radius:14, feather:84, strength:95, tint:5)
        case .veil:   GlassLook(style:self, radius:23, feather:76, strength:98, tint:7)
        }
    }
}

struct GlassLook: Equatable, Codable, Sendable {
    var style: GlassStyle
    var radius, feather, strength, tint: Double
    var accent = 50.0

    var bounded: Self {
        Self(style:style, radius:min(60,max(0,radius)), feather:min(240,max(0,feather)),
             strength:min(100,max(0,strength)), tint:min(70,max(0,tint)), accent:min(100,max(0,accent)))
    }
}

// A change to one side never replaces the other side's last choices.
struct GlassBook: Codable {
    static let key = "kks.glass.v1"
    static let liveKey = "kks.glass.desktop"
    private var selected = [String:GlassStyle]()
    private var saved = [String:GlassLook]()

    static func read(_ defaults: UserDefaults = .standard) -> Self {
        guard let data = defaults.data(forKey:key),
              let book = try? PropertyListDecoder().decode(Self.self,from:data) else { return Self() }
        return book
    }
    func store(_ defaults: UserDefaults = .standard) {
        guard let data = try? PropertyListEncoder().encode(self) else { return }
        defaults.set(data,forKey:Self.key)
        if defaults === UserDefaults.standard {
            NotificationCenter.default.post(name:.overlayTintChanged,object:nil)
        }
    }
    func hasChoice(_ side: GlassSide) -> Bool { selected[side.rawValue] != nil }
    func look(_ side: GlassSide, style: GlassStyle? = nil) -> GlassLook {
        let name = style ?? selected[side.rawValue] ?? .frost
        if let value = saved[side.rawValue + name.rawValue] { return value.bounded }
        if style != nil { return name.initial }
        // Preserve the old material until the user makes an explicit choice.
        let prefs = UserDefaults.standard
        let blur = prefs.object(forKey:"overlayBlur") as? Double ?? 0.18
        let legacy = prefs.object(forKey:"dictationShade") as? Double
        let dim = prefs.object(forKey:"overlayDim") as? Double ?? legacy.map { 0.18 * min(0.95,max(0.15,$0)) } ?? 0
        return GlassLook(style:.frost,radius:17,feather:64,strength:blur*100,tint:min(55,dim*100)).bounded
    }
    mutating func set(_ value: GlassLook, for side: GlassSide) {
        if !hasChoice(side) && value.style != .frost {
            saved[side.rawValue + GlassStyle.frost.rawValue] = look(side)
        }
        selected[side.rawValue] = value.style
        saved[side.rawValue + value.style.rawValue] = value.bounded
    }
}

/// The preview and the opt-in display stream use the same Core Image path.
/// Inputs use top-left display coordinates for placement and bottom-left
/// Core Image coordinates for pixels. Positive y therefore points up.
struct GlassFilter: Sendable {
    let look: GlassLook
    let scale: Double
    private static let context = CIContext(options:[.cacheIntermediates:false])
    private let displacement: CIImage?
    private let depth: CIImage?

    init(_ look: GlassLook, placement: Int, size: CGSize, scale: Double) {
        self.look = look.bounded
        self.scale = scale
        displacement = look.style == .liquid && look.accent > 0
            ? Self.field(placement, size, max(42,look.feather)*scale, lens:true) : nil
        depth = look.style == .bokeh && look.feather > 0
            ? Self.field(placement, size, look.feather*scale, lens:false) : nil
    }

    static func edges(_ placement: Int, _ width: Double) -> NSEdgeInsets {
        NSEdgeInsets(top:[0,3,4].contains(placement) ? width : 0,
                     left:[0,2,4,6].contains(placement) ? width : 0,
                     bottom:[0,1,2].contains(placement) ? width : 0,
                     right:[0,1,3,5].contains(placement) ? width : 0)
    }

    private static func field(_ dock: Int, _ size: CGSize, _ feather: Double, lens: Bool) -> CIImage {
        let e = edges(dock,feather)
        // Like the study, ease from a smaller disc at the exposed edge to
        // full defocus in the interior. Calculate the map once per setting.
        let w = max(2,Int(size.width/3)), h = max(2,Int(size.height/3))
        var bytes = [UInt8](repeating:255,count:w*h*4)
        func slope(_ distance: Double, _ span: Double) -> Double {
            guard span > 0, distance < span else { return 0 }
            let t = distance/span
            return sin(.pi*t)*(1-t)
        }
        for row in 0..<h {
            let y = (Double(row)+0.5)*size.height/Double(h)
            let dy = slope(size.height-y,e.bottom)-slope(y,e.top)
            for col in 0..<w {
                let x = (Double(col)+0.5)*size.width/Double(w)
                let dx = slope(x,e.left)-slope(size.width-x,e.right)
                let i = (row*w+col)*4
                if !lens {
                    let d = min(e.left > 0 ? x : .infinity, e.right > 0 ? size.width-x : .infinity,
                                e.top > 0 ? y : .infinity, e.bottom > 0 ? size.height-y : .infinity)
                    let t = min(1,max(0,d/feather*1.45-0.22))
                    let value = UInt8((255*t*t*(3-2*t)).rounded())
                    bytes[i] = value
                    bytes[i+1] = value
                    bytes[i+2] = value
                    continue
                }
                bytes[i] = UInt8(clamping:Int((127.5+127*dx).rounded()))
                bytes[i+1] = UInt8(clamping:Int((127.5+127*dy).rounded()))
            }
        }
        return CIImage(bitmapData:Data(bytes),bytesPerRow:w*4,size:CGSize(width:w,height:h),format:.RGBA8,colorSpace:nil)
            .transformed(by:CGAffineTransform(scaleX:size.width/Double(w),y:size.height/Double(h)))
    }

    func render(_ source: CIImage) -> CGImage? {
        let bounds = source.extent
        let radius = look.radius*scale
        var image = source.clampedToExtent()
        if radius > 0 {
            if look.style == .bokeh {
                let bloom = look.accent/100
                let power = 1 + bloom*2
                let weighted = image.applyingFilter("CIGammaAdjust",parameters:["inputPower":power])
                func disc(_ r: Double) -> CIImage {
                    weighted.applyingFilter("CIBokehBlur",parameters:[kCIInputRadiusKey:r,
                        "inputRingAmount":bloom*0.45,"inputRingSize":0.15,"inputSoftness":0.5])
                        .applyingFilter("CIGammaAdjust",parameters:["inputPower":1/power])
                }
                image = disc(radius)
                if let depth {
                    image = image.applyingFilter("CIBlendWithMask",parameters:[
                        kCIInputBackgroundImageKey:disc(radius*0.32),kCIInputMaskImageKey:depth])
                }
            } else {
                image = image.applyingGaussianBlur(sigma:radius*0.46)
            }
            if let displacement {
                image = image.applyingFilter("CIDisplacementDistortion",parameters:[
                    "inputDisplacementImage":displacement,kCIInputScaleKey:look.accent*scale])
            }
        }
        return Self.context.createCGImage(image.cropped(to:bounds),from:bounds)
    }
}


// Measure only laid-out lines in visible text panes. The text never enters
// the image pipeline. Controls and media retain a continuous backdrop.
@MainActor
enum LineVeil {
    static func make(in root: NSView, stack: NSStackView, feather: Double, edge: NSImage,
                     draftDock: Int = 0) -> NSImage {
        let size = root.bounds.size
        var rects = [CGRect]()
        for view in stack.arrangedSubviews where !view.isHiddenOrHasHiddenAncestor {
            let area = view.convert(view.bounds,to:root)
            if let scroll = view as? NSScrollView, let text = scroll.documentView as? NSTextView,
               let manager = text.layoutManager, let container = text.textContainer {
                let origin = text.textContainerOrigin
                let glyphs = manager.glyphRange(forBoundingRect:text.visibleRect.offsetBy(dx:-origin.x,dy:-origin.y),
                                                in:container)
                manager.enumerateLineFragments(forGlyphRange:glyphs) { _, used, _, _, _ in
                    let box = text.convert(used.offsetBy(dx:origin.x,dy:origin.y),to:root).intersection(area)
                    if !box.isEmpty { rects.append(box) }
                }
            } else if view is NSStackView || view is NSControl {
                rects.append(area)
            }
        }
        // Carry the line backing through the docked margin. Only bridge
        // the small control and grip insets, leaving blank rows clear.
        if draftDock != 0 {
            let right = draftDock == 2 || draftDock == 4 || draftDock == 6
            for i in rects.indices {
                let r = rects[i]
                let x = right ? r.minX : -12
                let y = r.minY <= 16 ? -12 : r.minY
                let end = right ? size.width + 12 : r.maxX
                let top = r.maxY >= size.height - 24 ? size.height + 12 : r.maxY
                rects[i] = CGRect(x:x,y:y,width:end-x,height:top-y)
            }
        }
        return mask(size,rects:rects,feather:feather,edge:edge)
    }

    static func mask(_ size: CGSize, rects: [CGRect], feather: Double, edge: NSImage) -> NSImage {
        let blur = min(96,feather*0.48)
        return NSImage(size:size,flipped:false) { frame in
            guard let c = NSGraphicsContext.current?.cgContext else { return false }
            c.saveGState()
            defer { c.restoreGState() }
            c.setBlendMode(.darken)
            for level in (0...12).reversed() {
                let d = Double(level)/12
                c.setFillColor(gray:0,alpha:1-d)
                for r in rects {
                    let box = r.insetBy(dx:-(5+blur*d),dy:-(1+blur*d*0.55))
                    let curve = min(box.height/2,box.width/2,4+blur*d)
                    c.addPath(CGPath(roundedRect:box,cornerWidth:curve,cornerHeight:curve,transform:nil))
                }
                c.fillPath()
            }
            edge.draw(in:frame,from:.zero,operation:.destinationIn,fraction:1)
            return true
        }
    }
}
