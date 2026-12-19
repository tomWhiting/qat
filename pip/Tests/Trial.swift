import AppKit

// A separate app with a clipped upper-right corner and a bright centre.
@MainActor final class Beacon: NSButton {
    override var isFlipped: Bool { false }
    override func draw(_ dirtyRect:NSRect) {
        Self.paint(NSGraphicsContext.current!.cgContext)
    }
    static func paint(_ ctx:CGContext) {
        ctx.setFillColor(NSColor.darkGray.cgColor)
        ctx.fill(CGRect(x:-6,y:-6,width:120,height:60))
        ctx.move(to:CGPoint(x:1,y:1))
        for p in [CGPoint(x:105,y:1),CGPoint(x:105,y:22),CGPoint(x:84,y:43),CGPoint(x:1,y:43)] {
            ctx.addLine(to:p)
        }
        ctx.closePath()
        ctx.setFillColor(NSColor.orange.cgColor)
        ctx.fillPath()
        ctx.setFillColor(NSColor.white.cgColor)
        ctx.fillEllipse(in:CGRect(x:48,y:16,width:12,height:12))
    }
}

@main
struct Trial {
    static func verifyEdge(_ edge: [CGPoint]) {
        let shape = Contour(left:0,right:0,edge:edge)
        let path = shape.path(in:CGRect(x:0,y:0,width:108,height:46),open:1)
        let points = [CGPoint(x:99,y:7),CGPoint(x:7,y:39),CGPoint(x:99,y:39),CGPoint(x:88,y:33)]
        let inside = points.map { path.contains($0) }
        guard inside == [true,true,false,true] else { print("Unexpected bevel",inside); exit(1) }
    }

    @MainActor static func checkPixels() {
        let ctx = CGContext(data:nil,width:236,height:112,bitsPerComponent:8,bytesPerRow:0,
            space:CGColorSpaceCreateDeviceRGB(),bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
        ctx.scaleBy(x:2,y:2)
        ctx.translateBy(x:6,y:6)
        let box = CGSize(width:108,height:46)
        ctx.setFillColor(NSColor.darkGray.cgColor)
        ctx.fill(CGRect(x:-6,y:-6,width:118,height:56))
        precondition(EdgeTrace.trace(ctx.makeImage()!,box:box) == nil)
        Beacon.paint(ctx)
        let image = ctx.makeImage()!
        guard let edge = EdgeTrace.trace(image,box:box) else { print("No trace on generated bevel"); exit(1) }
        verifyEdge(edge)
        let view = Spirit()
        view.outline = Contour(left:0,right:0,edge:edge)
        var arrival = Arrival()
        let area = CGRect(x:24,y:16,width:108,height:46)
        precondition(arrival.aim(.zero,target:area,screen:CGRect(x:0,y:0,width:300,height:300),now:0))
        view.pose = arrival.frame(at:1,reduced:false).pose
        let sheet = NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:624,pixelsHigh:360,
            bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep:sheet)!
        let drawing = NSGraphicsContext.current!.cgContext
        drawing.scaleBy(x:4,y:4)
        drawing.setFillColor(NSColor.darkGray.cgColor)
        drawing.fill(CGRect(x:0,y:0,width:156,height:90))
        drawing.saveGState()
        drawing.translateBy(x:25,y:17)
        Beacon.paint(drawing)
        drawing.restoreGState()
        view.draw(view.body)
        NSGraphicsContext.restoreGraphicsState()
        try! sheet.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:"target/trace.png"))
        print("Generated bevel passed, blank image rejected.")
    }

    @MainActor static func checkExternalWindow() async throws {
        let child = Process()
        child.executableURL = Bundle.main.executableURL
        child.arguments = ["--fixture"]
        let frames = Pipe()
        child.standardOutput = frames
        try child.run()
        defer {
            if child.isRunning { child.terminate() }
            child.waitUntilExit()
        }
        let raw = frames.fileHandleForReading.availableData
        let boxes = try JSONDecoder().decode([CGRect].self,from:raw)
        let rect = boxes[0]
        let pid = child.processIdentifier
        let top = NSScreen.screens[0].frame.maxY
        let point = CGPoint(x:rect.midX,y:rect.midY)
        // Cold AX processes can still be registering when their window lands.
        // Exercise the same repeated probes as the app, reporting any miss.
        var hit = Targets.nearby(pid,point,top:top,radius:42)
        for attempt in 1...3 where hit.isEmpty {
            print("Direct probe was empty, retry", attempt)
            try await Task.sleep(for:.milliseconds(90))
            hit = Targets.nearby(pid,point,top:top,radius:42)
        }
        let beside = Targets.nearby(pid,CGPoint(x:point.x,y:rect.minY-12),top:top,radius:42)
        // AppKit expands the accessibility frame by one point on each edge.
        guard let target = hit.first?.rect, hit.count == 1, beside.contains(where:{ $0.rect == target }),
              target.contains(rect), rect.insetBy(dx:-2,dy:-2).contains(target) else {
            print("Expected \(rect), direct \(hit), nearby \(beside)")
            exit(1)
        }
        print("Separate fixture AX hit and nearby match \(target)")
        if CGPreflightScreenCaptureAccess() {
            let ambiguous = try await EdgeTrace.capture(pid:pid,box:target,top:top)
            guard ambiguous == nil else { print("Chose between overlapping windows without owner"); exit(1) }
            let start = CACurrentMediaTime()
            guard let edge = try await EdgeTrace.capture(pid:pid,box:target,top:top,owner:hit[0].window) else {
                print("No edge from the separate fixture"); exit(1)
            }
            verifyEdge(edge)
            print("Separate process cropped trace passed in", (CACurrentMediaTime()-start)*1000, "ms")
            let native = boxes[1]
            let aim = CGPoint(x:native.midX,y:native.midY)
            guard let control = Targets.nearby(pid,aim,top:top,radius:42).first,
                  let points = try await EdgeTrace.capture(pid:pid,box:control.rect,top:top,owner:control.window) else {
                print("No edge for ordinary AppKit button"); exit(1)
            }
            let nativePath = Contour(left:0,right:0,edge:points).path(in:control.rect,open:1)
            guard nativePath.contains(aim),
                  !nativePath.contains(CGPoint(x:aim.x,y:control.rect.maxY-1)),
                  !nativePath.contains(CGPoint(x:aim.x,y:control.rect.minY+1)) else {
                print("Traced hit box instead of inset face",nativePath.boundingBoxOfPath.size)
                exit(1)
            }
            let pip = Companion()
            defer { pip.hide() }
            var shape = control.contour
            pip.aim(aim,target:control.rect,screen:NSScreen.screens[0].frame,contour:shape)
            try await Task.sleep(for:.milliseconds(240))
            shape.edge = points
            pip.aim(aim,target:control.rect,screen:NSScreen.screens[0].frame,contour:shape)
            for _ in 0..<40 where pip.view.pose.open < 1 { try await Task.sleep(for:.milliseconds(40)) }
            precondition(pip.view.pose.open == 1 && pip.view.outline.edge == points)
            print("Native button reached the settled drawing with",points.count,"edge points",control.rect.size)
        } else { print("Skipped cross-process capture, no existing Screen Recording access.") }
    }

    // Draw only the overlay into an empty bitmap. No desktop capture.
    @MainActor static func pixel(_ view: Spirit, at point: CGPoint) -> NSColor {
        let image = NSBitmapImageRep(bitmapDataPlanes:nil, pixelsWide:1, pixelsHigh:1,
                                    bitsPerSample:8, samplesPerPixel:4, hasAlpha:true,
                                    isPlanar:false, colorSpaceName:.deviceRGB, bytesPerRow:0, bitsPerPixel:0)!
        let context = NSGraphicsContext(bitmapImageRep:image)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = context
        defer { NSGraphicsContext.restoreGraphicsState() }
        let offset = view.window!.frame.origin
        context.cgContext.clear(CGRect(x:0,y:0,width:1,height:1))
        context.cgContext.translateBy(x:offset.x-point.x,y:offset.y-point.y)
        view.draw(view.bounds)
        return image.colorAt(x:0,y:0)!
    }

    // Sample the actual renderer at the pauses, during the reach and at rest.
    @MainActor static func checkArrival(_ window: NSWindow, box: CGRect, contour: Contour) throws {
        let p = CGPoint(x:box.midX,y:box.midY)
        let screen = window.screen!.frame
        let view = Spirit()
        let sheet = NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:824,pixelsHigh:488,
                                      bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,
                                      isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
        let context = NSGraphicsContext(bitmapImageRep:sheet)!
        let page = window.contentView!
        let background = page.bitmapImageRepForCachingDisplay(in:page.bounds)!
        page.cacheDisplay(in:page.bounds,to:background)
        view.outline = contour
        var arrival = Arrival()
        precondition(arrival.aim(p,target:box,screen:screen,now:0))
        precondition(!arrival.celebrate(at:0.05,screen:screen))
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = context
        let ctx = context.cgContext
        ctx.setFillColor(NSColor(srgbRed:0.05,green:0.065,blue:0.11,alpha:1).cgColor)
        ctx.fill(CGRect(x:0,y:0,width:824,height:488))
        for (i,time) in [0.24,0.44,0.65,0.86,1.35,1.90].enumerated() {
            if i == 4 { precondition(arrival.celebrate(at:0.88,screen:screen)) }
            let sample = arrival.frame(at:time,reduced:false)
            let pose = sample.pose
            let gaze = (pose.left.x+pose.right.x)/2-pose.face.x
            precondition(pose.valid == 1 && sample.done == (i == 3))
            if i == 0 { precondition(gaze < -5 && pose.open == 0) }
            if i == 1 { precondition(abs(gaze) < 0.01 && pose.open == 0) }
            if i < 4 { precondition(arrival.curl == 0) }
            if i == 2 { precondition(abs(pose.open-0.5) < 0.001) }
            if i == 3 { precondition(pose.open == 1) }
            if i >= 4 { precondition(arrival.curl > 0.99 && pose.open == 0 && pose.face.y > box.maxY+34) }
            view.curl = arrival.curl
            view.pose = pose
            ctx.saveGState()
            ctx.translateBy(x:8+CGFloat(i%2)*408, y:328-CGFloat(i/2)*160)
            ctx.clip(to:CGRect(x:0,y:0,width:400,height:152))
            ctx.scaleBy(x:2,y:2)
            ctx.translateBy(x:84-p.x,y:(i >= 4 ? -12 : 30)-p.y)
            background.draw(in:window.frame)
            view.draw(view.body)
            ctx.restoreGState()
            // Small changes in the aim or in the control must not restart the glance.
            precondition(!arrival.aim(CGPoint(x:p.x+7,y:p.y),target:box.offsetBy(dx:1,dy:0),screen:screen,now:time))
        }
        NSGraphicsContext.restoreGraphicsState()
        try sheet.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:"target/gesture.png"))

        precondition(arrival.frame(at:2.5,reduced:false).done)
        precondition(!arrival.celebrate(at:2.51,screen:screen))
        // Turn away halfway through the reach. Start again without a jump.
        let away = CGPoint(x:p.x-160,y:p.y-90)
        precondition(arrival.aim(away,target:nil,screen:screen,now:2.6))
        _ = arrival.frame(at:2.7,reduced:false)
        precondition(arrival.aim(p,target:box,screen:screen,now:3))
        let mid = arrival.frame(at:3.634,reduced:false).pose
        precondition(mid.open > 0.4 && mid.open < 0.6)
        precondition(arrival.aim(away,target:nil,screen:screen,now:3.634))
        let reversed = arrival.frame(at:3.634,reduced:false).pose
        precondition(reversed.open == mid.open && reversed.lo.x == mid.lo.x)
        precondition(arrival.frame(at:3.9,reduced:false).pose.open == 0)
        precondition(arrival.aim(p,target:box,screen:screen,now:4))
        let still = arrival.frame(at:4,reduced:true)
        precondition(still.done && still.pose.open == 1)
        print("Passed glance, return, morph, held target, interrupted reach and reduced motion.")
    }

    @MainActor static func shapes(_ practice: Practice, _ companion: Companion) {
        let boxes = practice.targets
        let fits = boxes.map { practice.contour($0)! }
        precondition(fits[0].left > 18 && fits[1].left < 12)
        precondition(fits[3].left > 16 && fits[3].right < 2)
        precondition(fits[4].left < 2 && fits[4].right > 16)
        precondition(fits[5].left >= 18 && fits[5].right >= 18)
        let box = boxes[6], screen = practice.window.screen!.frame
        let p = CGPoint(x:box.midX,y:box.midY)
        precondition(fits[6].thumb == false)
        let page = practice.window.contentView!
        let click = practice.window.convertPoint(fromScreen:p)
        companion.quick = true
        companion.aim(p,target:box,screen:screen,contour:fits[6])
        RunLoop.main.run(until:Date(timeIntervalSinceNow:0.85))
        precondition(companion.view.pose.open == 1 && companion.view.thumbSide == -1)
        (page.hitTest(click) as? NSButton)?.performClick(nil)
        guard practice.quick else { print("Switch didn't turn on"); exit(1) }
        companion.aim(p,target:box,screen:screen,contour:practice.contour(box))
        RunLoop.main.run(until:Date(timeIntervalSinceNow:0.3))
        precondition(companion.view.pose.open == 1 && companion.view.thumbSide == 1)
        (page.hitTest(click) as? NSButton)?.performClick(nil)
        precondition(!practice.quick)
        companion.hide()
        print("Passed asymmetric ends, capsule, circle, Quick snap and both switch positions.")
    }

    @MainActor static func main() async throws {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        if CommandLine.arguments.contains("--fixture") {
            let fixture = Practice()
            let button = Beacon(frame: NSRect(x:236,y:270,width:106,height:44))
            button.isBordered = false
            button.setAccessibilityLabel("Bevel")
            fixture.window.contentView!.addSubview(button)
            let native = NSButton(title:"Continue",target:nil,action:nil)
            native.frame = CGRect(x:36,y:270,width:124,height:36)
            native.bezelStyle = .rounded
            native.keyEquivalent = "\r"
            fixture.window.contentView!.addSubview(native)
            let backing = NSWindow(contentRect:fixture.window.frame.insetBy(dx:-15,dy:-12),
                                   styleMask:.borderless,backing:.buffered,defer:false)
            backing.backgroundColor = .black
            backing.orderFrontRegardless()
            fixture.window.orderFrontRegardless()
            DispatchQueue.main.asyncAfter(deadline:.now()+0.15) {
                FileHandle.standardOutput.write(try! JSONEncoder().encode([button,native].map { fixture.window.convertToScreen($0.frame) }))
            }
            DispatchQueue.main.asyncAfter(deadline:.now()+5) { exit(0) }
            withExtendedLifetime((fixture,backing)) { app.run() }
            return
        }
        checkPixels()
        if AXIsProcessTrusted() { do { try await checkExternalWindow() } catch { print(error); exit(1) } }
        else { print("Skipped separate AX fixture, permission unavailable.") }
        try runPractice()
    }

    @MainActor static func runPractice() throws {
        var tracker = Tracker()
        let screen = CGRect(x:-1000,y:200,width:1000,height:600)
        let still = Head(turn:.zero,lean:.zero)
        for _ in 0..<10 { precondition(tracker.point(still,on:screen) == nil) }
        precondition(tracker.point(still,on:screen) == CGPoint(x:-500,y:500))
        for delta in [-0.003,0.003,-0.002,0.001] {
            let noise = Head(turn:CGPoint(x:delta,y:-delta),lean:.zero)
            precondition(tracker.point(noise,on:screen) == CGPoint(x:-500,y:500))
        }
        var drift = tracker
        var priorX = -500.0
        for i in 1...40 {
            let turn = Head(turn:CGPoint(x:Double(i)*0.00065,y:0),lean:.zero)
            let x = drift.point(turn,on:screen)!.x
            precondition(x >= priorX && x-priorX < 2)
            priorX = x
        }
        precondition(priorX > -480)
        let high = Head(turn:CGPoint(x:0.2,y:0.1),lean:CGPoint(x:-0.1,y:-0.1))
        let q = tracker.point(high,on:screen)!
        precondition(q.x > -300 && q.y > 550)
        tracker.lean = true
        tracker.reset()
        for _ in 0..<10 { precondition(tracker.point(still,on:screen) == nil) }
        let r = tracker.point(high,on:screen)!
        precondition(r.x < -800 && r.y < 300)
        let p = Practice()
        p.message("Camera off  ·  Reopen Pip to bring this window back.")
        let companion = Companion()
        let window = p.window
        window.orderFrontRegardless()
        window.displayIfNeeded()
        let controls = p.targets
        precondition(controls.count == 7 && controls[0].maxX < controls[1].minX)
        var snap = Magnet()
        print("Measured ends", controls.compactMap(p.contour).map { [$0.left,$0.right] })
        let a = controls[0]
        let near = CGPoint(x:a.minX-35,y:a.midY)
        precondition(snap.pick(near,among:controls) == a)
        precondition(snap.pick(CGPoint(x:a.minX-47,y:a.midY),among:controls) == a)
        precondition(snap.pick(CGPoint(x:a.minX-65,y:a.midY),among:controls) == nil)
        precondition(snap.pick(near,among:[]) == nil)
        let b = controls[1]
        let centre = CGPoint(x:b.midX,y:b.midY)
        precondition(snap.pick(centre,among:controls) == b)
        companion.aim(near,target:nil,screen:window.screen!.frame)
        let start = companion.view.pose.face.x
        let reference = pixel(companion.view,at:CGPoint(x:start,y:companion.view.pose.face.y-9))
        companion.aim(centre,target:b,screen:window.screen!.frame,contour:p.contour(b))
        RunLoop.main.run(until:Date(timeIntervalSinceNow:1.48))
        let pose = companion.view.pose
        precondition(pose.open == 1 && pose.face.x > start && pose.lo.x == b.minX)
        precondition(companion.view.window!.ignoresMouseEvents && !companion.view.window!.isKeyWindow)
        let body = pixel(companion.view,at:centre)
        let beside = pixel(companion.view,at:CGPoint(x:b.maxX+19,y:b.midY))
        print("Rest \(reference), centre \(body), beside \(beside)")
        let rim = [-1.0,1.0].map { pixel(companion.view,at:CGPoint(x:b.midX+$0*(b.width/2+4),y:b.midY)) }
        guard abs(reference.alphaComponent-0.65) < 0.01, body == reference, beside.alphaComponent == 0, rim.allSatisfy({ $0 == reference }) else {
            print("Expected one uniform fill through the centre, got",body,rim)
            exit(1)
        }
        let view = window.contentView!
        let bitmap = view.bitmapImageRepForCachingDisplay(in:view.bounds)!
        view.cacheDisplay(in:view.bounds,to:bitmap)
        guard let ctx = NSGraphicsContext(bitmapImageRep:bitmap) else { fatalError() }
        let offset = companion.view.window!.frame.origin
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = ctx
        ctx.cgContext.translateBy(x:offset.x-window.frame.minX,y:offset.y-window.frame.minY)
        companion.view.draw(companion.view.bounds)
        NSGraphicsContext.restoreGraphicsState()
        try bitmap.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:"target/practice.png"))
        let eye = pixel(companion.view,at:CGPoint(x:b.midX-5,y:b.maxY+10))
        print("Eye opacity",eye)
        guard eye.alphaComponent > 0.92 else { print("Lost the eyes on the settled button"); exit(1) }
        var changed = false
        p.paletteChanged = { changed = $0 == .dawn }
        let click = window.convertPoint(fromScreen:centre)
        (view.hitTest(click) as? NSButton)?.performClick(nil)
        precondition(changed)
        companion.aim(near,target:nil,screen:window.screen!.frame)
        RunLoop.main.run(until:Date(timeIntervalSinceNow:0.5))
        precondition(companion.view.pose.open == 0)
        companion.hide()
        shapes(p,companion)
        try checkArrival(window,box:b,contour:p.contour(b)!)
        window.orderOut(nil)
        print("Passed synthetic turn and lean, practice snap and release, click-through flags, colour control, live display link.")
    }
}
