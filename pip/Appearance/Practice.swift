import AppKit

private let quiet = NSColor(srgbRed:0.67,green:0.73,blue:0.82,alpha:1)
private let chalk = NSColor(srgbRed:0.94,green:0.97,blue:1,alpha:1)

@MainActor
private final class Sky: NSView {
    override func draw(_ dirtyRect: NSRect) {
        NSGradient(colors:[NSColor(srgbRed:0.075,green:0.105,blue:0.18,alpha:1),
                           NSColor(srgbRed:0.045,green:0.061,blue:0.105,alpha:1)])?.draw(in:bounds,angle:-90)
        for n in 0..<50 {
            let x = CGFloat((n*103+7) % 570)
            let y = CGFloat((n*n*43+17*n) % 112) + 290
            let d: CGFloat = n % 6 == 0 ? 2 : 1
            chalk.withAlphaComponent(n % 6 == 0 ? 0.58 : 0.28).setFill()
            NSBezierPath(ovalIn:CGRect(x:x,y:y,width:d,height:d)).fill()
        }
        let orbit = NSBezierPath()
        orbit.move(to:CGPoint(x:0,y:289))
        orbit.curve(to:CGPoint(x:580,y:289),controlPoint1:CGPoint(x:170,y:402),controlPoint2:CGPoint(x:410,y:402))
        quiet.withAlphaComponent(0.28).setStroke()
        orbit.stroke()
        for y in [202,65] {
            NSBezierPath.strokeLine(from:NSPoint(x:28,y:y),to:NSPoint(x:552,y:y))
        }
    }
}

@MainActor
private final class Swatch: NSButton {
    let tone: Palette
    var chosen = false { didSet { needsDisplay = true } }
    init(_ tone: Palette, at point: CGPoint) {
        self.tone = tone
        super.init(frame:CGRect(origin:point,size:CGSize(width:106,height:44)))
        title = tone.name
        isBordered = false
        setAccessibilityLabel("Use " + tone.name + " colour")
    }
    required init?(coder: NSCoder) { nil }
    override func draw(_ dirtyRect: NSRect) {
        let color = tone.color
        let radius: CGFloat = tone == .dawn ? 10 : 21
        let body = NSBezierPath(roundedRect:bounds.insetBy(dx:1,dy:1),xRadius:radius,yRadius:radius)
        NSColor(srgbRed:0.09,green:0.125,blue:0.20,alpha:1).setFill()
        body.fill()
        color.withAlphaComponent(isHighlighted ? 0.32 : chosen ? 0.13 : 0.04).setFill()
        body.fill()
        color.withAlphaComponent(chosen ? 0.84 : 0.36).setStroke()
        body.stroke()
        let image = NSImage(systemSymbolName:tone.symbol,accessibilityDescription:nil)?
            .withSymbolConfiguration(.init(paletteColors:[color]))
        image?.draw(in:CGRect(x:10,y:13,width:17,height:18))
        (title as NSString).draw(at:CGPoint(x:32,y:13),withAttributes:[
            .font:NSFont.systemFont(ofSize:14,weight:.medium),.foregroundColor:chalk])
    }
}

@MainActor
final class Practice: NSObject, NSWindowDelegate {
    let window = NSWindow(contentRect:NSRect(x:0,y:0,width:580,height:528),
                          styleMask:[.titled,.closable,.miniaturizable,.fullSizeContentView],backing:.buffered,defer:false)
    let modes = NSSegmentedControl(labels:["Pointer","Head","Lean"],trackingMode:.selectOne,target:nil,action:nil)
    let center = NSButton(title:"Centre",target:nil,action:nil)
    let sensitivity = NSSlider(value:1,minValue:0.4,maxValue:2.8,target:nil,action:nil)
    let radius = NSSlider(value:42,minValue:0,maxValue:90,target:nil,action:nil)
    let flipX = NSButton(checkboxWithTitle:"Flip X",target:nil,action:nil)
    let flipY = NSButton(checkboxWithTitle:"Flip Y",target:nil,action:nil)
    let snap = NSButton(checkboxWithTitle:"Snap",target:nil,action:nil)
    let outlinePermission = NSButton(title:"Allow Screen Recording for outlines…",target:nil,action:nil)
    let outlines = NSButton(checkboxWithTitle:"Trace outlines automatically",target:nil,action:nil)
    private let traceLabel = NSTextField(labelWithString:"")
    var requestOutlines: (() -> Void)?
    let access = NSButton(title:"Other apps…",target:nil,action:nil)
    private let sky = Sky()
    private var swatches = [Swatch]()
    private var extras = [StudyButton]()
    private var contours = [Contour]()
    private var chosen: Palette = .tide
    var quick: Bool { extras.last?.state == .on }
    private let status = NSTextField(labelWithString:"")
    private let readout = NSTextField(labelWithString:"")
    var paletteChanged: ((Palette) -> Void)?
    var changed: (() -> Void)?
    var recenter: (() -> Void)?
    var permission: (() -> Void)?
    var quit: (() -> Void)?

    override init() {
        super.init()
        window.title = "Pip"
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.appearance = NSAppearance(named:.darkAqua)
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.contentView = sky
        window.center()
        func label(_ text:String,_ x:Int,_ y:Int,_ size:CGFloat,_ weight:NSFont.Weight,_ color:NSColor) {
            let field = NSTextField(labelWithString:text)
            field.font = .systemFont(ofSize:size,weight:weight)
            field.textColor = color
            field.sizeToFit()
            field.setFrameOrigin(CGPoint(x:x,y:y))
            sky.addSubview(field)
        }
        func control(_ item:NSControl,_ x:Int,_ y:Int,_ w:Int,_ h:Int,_ action:Selector) {
            item.frame = NSRect(x:CGFloat(x),y:CGFloat(y),width:CGFloat(w),height:CGFloat(h))
            item.target = self
            item.action = action
            sky.addSubview(item)
        }
        label("Pip",28,446,34,.bold,chalk)
        label("L O R I E N    /    M O T I O N   S T U D Y",330,455,10,.semibold,Palette.tide.color)
        label("Pause by a colour. Watch Pip look back. Click to pick a colour.",30,432,14,.regular,quiet)
        for (tone,origin) in zip(Palette.allCases,[CGPoint(x:64,y:316),CGPoint(x:237,y:334),CGPoint(x:410,y:316)]) {
            let item = Swatch(tone,at:origin)
            item.chosen = tone == .tide
            item.target = self
            item.action = #selector(palette)
            sky.addSubview(item)
            swatches.append(item)
        }
        label("Palette",40,236,13,.medium,quiet)
        label("Quick snap",379,236,13,.medium,quiet)
        for item in StudyButton.Kind.allCases {
            let button = StudyButton(item)
            control(button,item.x,225,item.width,40,#selector(useStudyButton))
            extras.append(button)
        }
        control(modes,27,154,233,30,#selector(change))
        modes.selectedSegment = 0
        modes.setAccessibilityLabel("Aim with")
        control(center,271,153,84,32,#selector(calibrate))
        control(flipX,383,157,76,25,#selector(change))
        control(flipY,470,157,80,25,#selector(change))
        label("Sensitivity",30,119,13,.medium,chalk)
        sensitivity.setAccessibilityLabel("Sensitivity")
        control(sensitivity,128,116,196,23,#selector(change))
        snap.state = .on
        control(snap,29,79,80,24,#selector(change))
        radius.setAccessibilityLabel("Snap distance")
        control(radius,128,79,196,23,#selector(change))
        readout.font = .monospacedDigitSystemFont(ofSize:12,weight:.regular)
        readout.textColor = quiet
        readout.frame = NSRect(x:340,y:80,width:210,height:22)
        sky.addSubview(readout)
        status.frame = NSRect(x:29,y:19,width:391,height:23)
        status.textColor = Palette.tide.color
        status.lineBreakMode = .byTruncatingTail
        status.font = .systemFont(ofSize:12,weight:.medium)
        sky.addSubview(status)
        control(access,426,15,133,32,#selector(allow))
        access.toolTip = "Snap to controls using Accessibility. With Screen Recording access, Pip traces their outlines."
        outlines.controlSize = .small
        control(outlines,29,6,260,22,#selector(allowOutlines))
        outlinePermission.controlSize = .small
        control(outlinePermission,24,4,253,25,#selector(allowOutlines))
        traceLabel.font = .systemFont(ofSize:12,weight:.medium)
        traceLabel.textColor = quiet
        traceLabel.alignment = .right
        traceLabel.frame = NSRect(x:280,y:7,width:130,height:19)
        sky.addSubview(traceLabel)
        showOutside(false,canTrace:false)
        let close = NSButton(title:"Quit",target:self,action:#selector(exitPip))
        control(close,483,110,74,32,#selector(exitPip))
        refresh()
    }

    func showOutside(_ enabled:Bool, canTrace:Bool, automatic:Bool = true) {
        access.title = enabled ? "Other apps ✓" : "Other apps…"
        status.frame.origin.y = enabled ? 33 : 19
        outlinePermission.isHidden = !enabled || canTrace
        outlines.isHidden = !enabled || !canTrace
        outlines.state = automatic ? .on : .off
        traceLabel.isHidden = !enabled
        if !canTrace || !automatic { traceResult("Estimated only") }
        else if traceLabel.stringValue == "Estimated only" { traceResult("") }
    }

    func traceResult(_ label:String) {
        let text = outlines.isHidden || outlines.state == .off ? "Estimated only" : label
        if traceLabel.stringValue != text { traceLabel.stringValue = text }
    }

    @objc private func allowOutlines() { requestOutlines?() }

    func show() {
        NSApp.activate()
        window.makeKeyAndOrderFront(nil)
    }

    func message(_ text:String) {
        if status.stringValue != text { status.stringValue = text; status.toolTip = text }
    }

    func refresh() {
        for view in [center,flipX,flipY] { view.isEnabled = modes.selectedSegment != 0 }
        sensitivity.isEnabled = modes.selectedSegment != 0
        radius.isEnabled = snap.state == .on
        readout.stringValue = radius.isEnabled ? "Within \(Int(radius.doubleValue)) pt" : "Free movement"
    }

    var targets: [CGRect] {
        (swatches as [NSView] + extras).map { window.convertToScreen($0.convert($0.bounds,to:nil)) }
    }

    func contour(_ box: CGRect?) -> Contour? {
        guard let box, let index = targets.firstIndex(of:box) else { return nil }
        if contours.isEmpty {
            contours = (swatches as [NSView] + extras).map { Contour.measure($0) ?? .fallback($0.bounds) }
        }
        var shape = contours[index]
        if index == contours.count-1 { shape.thumb = quick }
        return shape
    }

    @objc private func useStudyButton(_ button: StudyButton) {
        let next: Int
        switch button.kind {
        case .previous: next = (chosen.rawValue + 2) % 3
        case .next: next = (chosen.rawValue + 1) % 3
        case .shuffle: next = (chosen.rawValue + Int.random(in:1...2)) % 3
        case .speed:
            button.needsDisplay = true
            changed?()
            return
        }
        palette(swatches[next])
    }
    @objc private func change() { refresh(); changed?() }
    @objc private func calibrate() { recenter?() }
    @objc private func exitPip() { quit?() }
    @objc private func allow() { permission?() }
    @objc private func palette(_ sender:Swatch) {
        guard sender.tone != chosen else { return }
        for item in swatches { item.chosen = item === sender }
        chosen = sender.tone
        paletteChanged?(sender.tone)
    }
}
