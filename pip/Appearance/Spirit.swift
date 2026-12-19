import AppKit

extension PipPoint {
    var point: CGPoint { CGPoint(x:x,y:y) }
}

enum Palette: Int, CaseIterable {
    case tide, dawn, dusk
    var color: NSColor {
        switch self {
        case .tide: .init(srgbRed:0.28, green:0.91, blue:0.87, alpha:1)
        case .dawn: .init(srgbRed:1, green:0.66, blue:0.39, alpha:1)
        case .dusk: .init(srgbRed:0.74, green:0.62, blue:1, alpha:1)
        }
    }
    var name: String { ["Tide","Dawn","Dusk"][rawValue] }
    var symbol: String { ["water.waves","sun.max.fill","moon.stars.fill"][rawValue] }
}

@MainActor
final class Spirit: NSView {
    var pose = PipPose()
    private static let pigment = Palette.tide.color.cgColor
    var curl = 0.0
    var thumbSide = -1.0
    var peek = 0.0
    var outline = Contour(left:12,right:12)
    var above = true
    // Lorien folds the two corners into the face at rest. As they
    // separate, the same silhouette grows past the edges of the control.
    var body: CGRect {
        let pad = 17 * (1-pose.open)
        return CGRect(x:pose.lo.x-pad,y:pose.lo.y-pad,
                      width:pose.hi.x-pose.lo.x+2*pad,height:pose.hi.y-pose.lo.y+2*pad)
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext, pose.valid == 1 else { return }
        ctx.saveGState()
        defer { ctx.restoreGState() }
        if let window {
            ctx.translateBy(x: -window.frame.minX, y: -window.frame.minY)
        }
        let open = pose.open
        let face = pose.face.point
        let rect = body.offsetBy(dx:-face.x,dy:-face.y)
        ctx.translateBy(x:face.x,y:face.y)
        let path = curl > 0 && open == 0 ? smile(curl) : outline.path(in:rect.insetBy(dx:-6*open,dy:-6*open),open:open,padding:6*open)
        let dx = outline.thumb == nil ? 0 : thumbSide * max(0,(rect.width-rect.height)/2)
        let sign: CGFloat = above ? 1 : -1
        let center = CGPoint(x:dx*open,y:sign*(rect.height/2+10)*open-5*curl)

        // Composite the whole silhouette once, including where the fold
        // carrying the eyes meets the body. Only the geometry changes.
        ctx.saveGState()
        ctx.setAlpha(0.65)
        ctx.beginTransparencyLayer(auxiliaryInfo:nil)
        ctx.setFillColor(Self.pigment)
        ctx.addPath(path)
        ctx.fillPath()
        if open > 0 {
            ctx.saveGState()
            ctx.translateBy(x:center.x,y:center.y)
            ctx.scaleBy(x:open,y:sign*open)
            let brow = CGMutablePath()
            brow.move(to:CGPoint(x:-23,y:-6))
            brow.addCurve(to:CGPoint(x:0,y:11),control1:CGPoint(x:-14,y:-6),control2:CGPoint(x:-16,y:11))
            brow.addCurve(to:CGPoint(x:23,y:-6),control1:CGPoint(x:16,y:11),control2:CGPoint(x:14,y:-6))
            brow.addLine(to:CGPoint(x:0,y:-15))
            brow.closeSubpath()
            ctx.addPath(brow)
            ctx.fillPath()
            ctx.restoreGState()
        }
        ctx.endTransparencyLayer()
        ctx.restoreGState()
        for eye in [pose.left,pose.right] {
            let w = 4.35, h = 7.2
            let ex = center.x + eye.x-face.x + peek
            let ey = center.y + eye.y-face.y
            let hole = CGRect(x:ex-w/2,y:ey-h/2,width:w,height:h)
            ctx.addPath(CGPath(roundedRect:hole,cornerWidth:w/2,cornerHeight:w/2,transform:nil))
            ctx.setFillColor(NSColor(srgbRed:0.035,green:0.073,blue:0.114,alpha:0.96).cgColor)
            ctx.fillPath()
        }
    }

    // Four cubic arcs interpolate from a circle to a crescent. The upper
    // edge becomes concave. There is no separate mouth or second layer.
    private func smile(_ t: CGFloat) -> CGPath {
        let path = CGMutablePath()
        func mix(_ a: CGFloat,_ b: CGFloat) -> CGFloat { a+(b-a)*t }
        func p(_ x: CGFloat, _ y: CGFloat, _ u: CGFloat, _ v: CGFloat) -> CGPoint {
            CGPoint(x:mix(x,u),y:mix(y,v))
        }
        let right = p(17,0,25,15)
        path.move(to:right)
        path.addCurve(to:p(0,17,0,0),control1:p(17,9.39,24,18),control2:p(9.39,17,14,0))
        path.addCurve(to:p(-17,0,-25,15),control1:p(-9.39,17,-14,0),control2:p(-17,9.39,-24,18))
        path.addCurve(to:p(0,-17,0,-14),control1:p(-17,-9.39,-26,-3),control2:p(-9.39,-17,-14,-14))
        path.addCurve(to:right,control1:p(9.39,-17,14,-14),control2:p(17,-9.39,26,-3))
        return path
    }
}

@MainActor
final class Companion: NSObject {
    private let panel = NSPanel(contentRect:CGRect(x:0,y:0,width:100,height:100),
                                styleMask:[.borderless,.nonactivatingPanel], backing:.buffered,defer:false)
    let view = Spirit()
    private var link: CADisplayLink?
    private var arrival = Arrival()
    var quick = false
    private var held: CGRect?
    private var pending: (rect:CGRect, deadline:Double, screen:CGRect, contour:Contour)?
    private var nextContour: Contour?
    private var nextAbove = true
    private var lastSide = 0.0
    private var thumbStart = -1.0
    private var lastTick = 0.0

    override init() {
        super.init()
        panel.level = .floating
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.ignoresMouseEvents = true
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces,.fullScreenAuxiliary,.ignoresCycle]
        panel.contentView = view
        view.setAccessibilityElement(false)
        panel.setAccessibilityElement(false)
    }

    func hide() {
        link?.invalidate()
        link = nil
        arrival = Arrival()
        held = nil
        nextContour = nil
        pending = nil
        lastTick = 0
        view.peek = 0
        panel.orderOut(nil)
    }

    func aim(_ p: CGPoint, target: CGRect?, screen: CGRect, contour: Contour? = nil) {
        let now = CACurrentMediaTime()
        if let target {
            let style = contour ?? .fallback(target)
            if let held, held.nearlyEquals(target) {
                pending = nil
                if nextContour != nil { nextContour = style; return }
                if view.outline.edge != style.edge {
                    view.outline.edge = style.edge
                    wake()
                }
                if let state = style.thumb, view.outline.thumb != state {
                    lastSide = view.thumbSide
                    view.outline.thumb = state
                    thumbStart = now
                    wake()
                }
                return
            }
            if pending?.rect.nearlyEquals(target) == true { pending?.contour = style; return }
            // A passing target gets a glance before the body commits.
            pending = (target,now + (quick ? 0.045 : 0.125),screen,style)
            if panel.isVisible {
                wake()
                return
            }
        } else {
            pending = nil
            held = nil
            nextContour = nil
        }
        if arrival.aim(p,target:nil,screen:screen,now:now) || view.peek != 0 {
            wake()
        }
    }

    func celebrate(on screen: CGRect) {
        if !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion,
           arrival.celebrate(at:CACurrentMediaTime(),screen:screen) { wake() }
    }

    private func wake() {
        if link == nil {
            let display = panel.displayLink(target:self,selector:#selector(tick))
            display.add(to:.main, forMode:.common)
            link = display
        }
        if !panel.isVisible { tick(); panel.orderFrontRegardless() }
    }

    @objc private func tick() {
        let now = CACurrentMediaTime()
        let reduced = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        let dt = min(0.05,max(0,now-lastTick))
        lastTick = now
        if let request = pending, now >= request.deadline || reduced {
            pending = nil
            held = request.rect
            nextAbove = request.rect.maxY + 24 <= request.screen.maxY
            nextContour = request.contour
            arrival.quick = quick
            _ = arrival.aim(request.rect.origin,target:request.rect,screen:request.screen,now:now)
        }
        let glance = pending.map { $0.rect.midX > view.pose.face.x ? 2.5 : -2.5 } ?? 0
        view.peek += (glance-view.peek) * (1-exp(-dt*32))
        if reduced || abs(view.peek-glance) < 0.03 { view.peek = glance }
        let (pose, done) = arrival.frame(at:now,reduced:reduced)
        guard pose.valid == 1 else { link?.invalidate(); link = nil; return }
        if let nextContour, pose.open < 0.001 || reduced || done {
            view.above = nextAbove
            view.outline = nextContour
            view.thumbSide = nextContour.thumb == true ? 1 : -1
            self.nextContour = nil
        }
        let slide = reduced ? 1 : min(1,(now-thumbStart)/0.2)
        if let on = view.outline.thumb, thumbStart >= 0 {
            view.thumbSide = lastSide + ((on ? 1.0 : -1.0)-lastSide)*slide*slide*(3-2*slide)
        }
        view.curl = arrival.curl
        view.pose = pose
        let rect = view.body.insetBy(dx:-12,dy:-24).integral
        if panel.frame != rect {
            panel.setFrame(rect,display:false)
        }
        view.display()
        if done && pending == nil && view.peek == 0 && slide == 1 { link?.invalidate(); link = nil }
    }
}

extension CGRect {
    func nearlyEquals(_ other: CGRect) -> Bool {
        abs(minX-other.minX) < 2 && abs(minY-other.minY) < 2 &&
        abs(maxX-other.maxX) < 2 && abs(maxY-other.maxY) < 2
    }
}
