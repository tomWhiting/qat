import AppKit
import AVFoundation

@MainActor
@main
final class Pip: NSObject, NSApplicationDelegate {
    private let practice = Practice()
    private let spirit = Companion()
    private let camera = Camera()
    private var tracker = Tracker()
    private var magnet = Magnet()
    private var mode = 0
    private var session = 0
    private var display: NSScreen?
    private var observers = [Any]()
    private var outside = false
    private var automatic = true
    private var tracing = false
    private var traceTask: Task<Void,Never>?
    private var traceBox: CGRect?
    private var traceOwner: CGRect?
    private var nextAccessCheck = 0.0
    private var traceEdge: [CGPoint]?
    private var querying = false
    private var nextProbe = 0.0
    private var front: pid_t?
    private var lastExternal: (candidate: Targets.Candidate, at: Double)?
    private var aim: CGPoint?
    private var lastSeen = 0.0
    private var lastAim = -Double.infinity
    private var statusItem: NSStatusItem!
    private let menu = NSMenu()
    private var pulse: Timer?
    private var warmup: Task<Void,Never>?
    private let queries = DispatchQueue(label:"pip.geometry",qos:.userInitiated)

    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let delegate = Pip()
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ note: Notification) {
        statusItem = NSStatusBar.system.statusItem(withLength:NSStatusItem.variableLength)
        statusItem.button?.toolTip = "Pip"
        statusItem.menu = menu
        menu.delegate = self
        practice.paletteChanged = { [weak self] _ in
            if let self, let screen = self.practice.window.screen {
                self.spirit.celebrate(on:screen.frame)
            }
        }
        practice.changed = { [weak self] in self?.configure() }
        practice.recenter = { [weak self] in self?.calibrate() }
        practice.permission = { [weak self] in self?.toggleOutside() }
        practice.requestOutlines = { [weak self] in self?.toggleTrace() }
        practice.quit = { NSApp.terminate(nil) }
        if let local = NSEvent.addLocalMonitorForEvents(matching:[.mouseMoved,.leftMouseDragged],handler:{ [weak self] event in
            self?.pointer()
            return event
        }) { observers.append(local) }
        if let global = NSEvent.addGlobalMonitorForEvents(matching:[.mouseMoved,.leftMouseDragged],handler:{ [weak self] _ in
            self?.pointer()
        }) { observers.append(global) }
        practice.window.acceptsMouseMovedEvents = true
        practice.show()
        setMode(0)
        pointer()
    }

    func applicationShouldHandleReopen(_ sender:NSApplication, hasVisibleWindows flag:Bool) -> Bool {
        practice.show()
        return false
    }

    func applicationWillTerminate(_ note: Notification) {
        for observer in observers { NSEvent.removeMonitor(observer) }
        pulse?.invalidate()
        warmup?.cancel()
        camera.stop()
        stopTrace()
        spirit.hide()
    }

    private func configure() {
        spirit.quick = practice.quick
        tracker.sensitivity = practice.sensitivity.doubleValue
        tracker.flipX = practice.flipX.state == .on
        tracker.flipY = practice.flipY.state == .on
        magnet.radius = practice.radius.doubleValue
        magnet.held = nil
        lastExternal = nil
        if mode != practice.modes.selectedSegment { setMode(practice.modes.selectedSegment) }
        else if let aim { move(aim) }
    }

    private func setMode(_ newMode: Int) {
        let previous = mode
        session += 1
        let ticket = session
        mode = newMode
        practice.modes.selectedSegment = mode
        practice.refresh()
        statusItem.button?.title = mode == 0 ? "Pip" : "Pip ◉"
        warmup?.cancel()
        tracker.reset()
        tracker.lean = mode == 2
        magnet.held = nil
        aim = nil
        stopTrace()
        spirit.hide()
        if previous != 0 { camera.stop() }
        updateTimer()
        guard mode != 0 else {
            practice.message("Camera off  ·  Reopen Pip to bring this window back.")
            pointer()
            return
        }
        display = practice.window.screen ?? NSScreen.main
        lastSeen = CACurrentMediaTime()
        practice.message("Allow camera access to start. Frames stay on this Mac.")
        AVCaptureDevice.requestAccess(for:.video) { [weak self] allowed in
            Task { @MainActor in
                guard let self, self.session == ticket else { return }
                guard allowed else {
                    self.setMode(0)
                    self.practice.message("Camera off. Allow Pip in Privacy & Security → Camera.")
                    return
                }
                self.calibrate()
                self.camera.start { [weak self] result in
                    Task { @MainActor in
                        guard let self, self.session == ticket else { return }
                        self.observe(result)
                    }
                }
            }
        }
    }

    @objc private func calibrate() {
        guard mode != 0 else { return }
        warmup?.cancel()
        tracker.reset()
        aim = nil
        stopTrace()
        spirit.hide()
        magnet.held = nil
        if practice.window.isVisible { display = practice.window.screen ?? display }
        practice.message("Face the centre of the display and hold still…")
        warmup = Task { [weak self] in
            do { try await Task.sleep(for:.milliseconds(1300)) } catch { return }
            self?.warmup = nil
        }
    }

    private func observe(_ event: Observation) {
        lastSeen = CACurrentMediaTime()
        if case .failed(let reason) = event { setMode(0); practice.message(reason); return }
        guard warmup == nil else { return }
        switch event {
        case .head(let head):
            guard tracker.lean || head.turn != nil else {
                if lastSeen-lastAim > 0.16 { lost("No head angles. Try Lean.") }
                return
            }
            if let screen = display, let point = tracker.point(head,on:screen.visibleFrame) {
                practice.message(mode == 2 ? "Camera on  ·  Lean gently. Pointer stops the camera." :
                    "Camera on  ·  Turn gently. Pointer stops the camera.")
                lastAim = lastSeen
                move(point)
            }
        case .several: lost("Several faces. Waiting for just one.")
        case .absent:
            if lastSeen-lastAim > 0.16 { lost("Looking for a face…") }
        case .failed: break
        }
    }

    private func lost(_ message:String) {
        if aim != nil { stopTrace(); spirit.hide(); aim = nil; magnet.held = nil }
        if tracker.samples < 10 { tracker.reset() }
        practice.message(message)
    }

    private func pointer() {
        guard mode == 0 else { return }
        move(NSEvent.mouseLocation)
    }

    private func move(_ p: CGPoint) {
        guard let screen = NSScreen.screens.first(where:{ $0.frame.contains(p) }) ?? display ?? NSScreen.main else { return }
        aim = p
        let frame = screen.frame
        let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier
        if pid != front { stopTrace(); magnet.held = nil; lastExternal = nil; front = pid }
        guard practice.snap.state == .on else { stopTrace(); spirit.aim(p,target:nil,screen:frame); return }
        if practice.window.isVisible && practice.window.frame.contains(p) && practice.window.isOnActiveSpace
            && (practice.window.isKeyWindow || NSApp.isActive) {
            let choice = magnet.pick(p,among:practice.targets)
            spirit.aim(p,target:choice,screen:frame,contour:practice.contour(choice))
        } else if outside, let pid, pid != ProcessInfo.processInfo.processIdentifier {
            if let old = magnet.held, pip_distance(p.x,p.y,old.minX,old.minY,old.width,old.height) <= magnet.radius+16 {
                spirit.aim(p,target:old,screen:frame,contour:withEdge(lastExternal?.candidate.contour))
            } else {
                magnet.held = nil
                lastExternal = nil
                stopTrace()
                spirit.aim(p,target:nil,screen:frame)
            }
            probe(pid,point:p,screen:frame)
        } else {
            magnet.held = nil
            spirit.aim(p,target:nil,screen:frame)
        }
    }

    private func probe(_ pid:pid_t, point:CGPoint, screen:CGRect) {
        let now = CACurrentMediaTime()
        guard !querying, now >= nextProbe, let top = NSScreen.screens.first?.frame.maxY else { return }
        nextProbe = now + 0.085
        querying = true
        let radius = magnet.radius
        let ticket = session
        queries.async {
            let candidates = Targets.nearby(pid,point,top:top,radius:radius)
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.querying = false
                guard self.session == ticket, self.outside, self.practice.snap.state == .on,
                      NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
                      let aim = self.aim, hypot(aim.x-point.x,aim.y-point.y) < 40 else { return }
                // A single missed probe must not repeatedly dismiss a settled
                // gesture. The hint expires even if subsequent probes are empty.
                if candidates.isEmpty, let prior = self.lastExternal,
                   prior.candidate.rect == self.magnet.held, CACurrentMediaTime()-prior.at < 0.56 { return }
                let choice = self.magnet.pick(aim,among:candidates.map(\.rect))
                let match = candidates.first(where: { $0.rect == choice })
                self.lastExternal = match.map { ($0,CACurrentMediaTime()) }
                self.prepareTrace(match,pid:pid,top:top,screen:screen)
                self.spirit.aim(aim,target:choice,screen:screen,contour:self.withEdge(match?.contour))
            }
        }
    }

    private func withEdge(_ style:Contour?) -> Contour? {
        var result = style
        result?.edge = traceEdge
        return result
    }

    private func stopTrace() {
        traceTask?.cancel()
        traceTask = nil
        traceEdge = nil
        traceBox = nil
        traceOwner = nil
        practice.traceResult("")
    }

    private func prepareTrace(_ candidate:Targets.Candidate?, pid:pid_t, top:CGFloat, screen:CGRect) {
        if let candidate, traceBox?.nearlyEquals(candidate.rect) == true, traceOwner == candidate.window { return }
        stopTrace()
        guard tracing else { return }
        guard let candidate else { practice.traceResult("No control"); return }
        let box = candidate.rect
        traceBox = box
        traceOwner = candidate.window
        practice.traceResult("Looking…")
        traceTask = Task { [weak self] in
            do { try await Task.sleep(for:.milliseconds(160)) } catch { return }
            guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else {
                self?.stopTrace()
                return
            }
            let edge = try? await EdgeTrace.capture(pid:pid,box:box,top:top,owner:candidate.window)
            guard !Task.isCancelled, let self, self.outside, self.tracing else { return }
            guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
                  let held = self.magnet.held, held.nearlyEquals(box),
                  let aim = self.aim else { self.stopTrace(); return }
            self.traceEdge = edge
            self.spirit.aim(aim,target:held,screen:screen,contour:self.withEdge(self.lastExternal?.candidate.contour))
            self.practice.traceResult(edge == nil ? "Estimated" : "Traced")
        }
    }

    private func refreshOutlines() {
        nextAccessCheck = CACurrentMediaTime()+2
        let allowed = outside && CGPreflightScreenCaptureAccess()
        let enabled = allowed && automatic
        if tracing != enabled {
            tracing = enabled
            stopTrace()
        }
        practice.showOutside(outside,canTrace:allowed,automatic:automatic)
    }

    func applicationDidBecomeActive(_ notification: Notification) {
        if outside { refreshOutlines() }
    }

    @objc private func toggleTrace() {
        guard outside else { return }
        automatic = !tracing
        if automatic && !CGPreflightScreenCaptureAccess() {
            _ = CGRequestScreenCaptureAccess()
        }
        refreshOutlines()
        if automatic && !tracing {
            practice.message("Allow Pip under Privacy & Security → Screen Recording.")
        }
        if let aim { move(aim) }
    }

    @objc private func toggleOutside() {
        if outside { outside = false }
        else if AXIsProcessTrusted() { outside = true }
        else {
            _ = AXIsProcessTrustedWithOptions(["AXTrustedCheckOptionPrompt":true] as CFDictionary)
            practice.message("Allow Accessibility, then click Other apps again.")
            return
        }
        magnet.held = nil
        lastExternal = nil
        refreshOutlines()
        updateTimer()
        if let aim { move(aim) }
    }

    private func updateTimer() {
        pulse?.invalidate()
        guard outside || mode != 0 else { return }
        // Detect a stopped camera and refresh a stationary aim over moving UI.
        pulse = Timer.scheduledTimer(timeInterval:0.25,target:self,selector:#selector(check),userInfo:nil,repeats:true)
    }

    @objc private func check() {
        if outside && automatic && CACurrentMediaTime() >= nextAccessCheck {
            refreshOutlines()
        }
        if mode != 0 && CACurrentMediaTime()-lastSeen > 2 {
            lost("Waiting for camera frames…")
        } else if outside && mode == 0 { pointer() }
    }
}

extension Pip: NSMenuDelegate {
    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        func add(_ name:String, _ selector:Selector) {
            let item = menu.addItem(withTitle:name,action:selector,keyEquivalent:"")
            item.target = self
        }
        add("Show Pip",#selector(show))
        if mode != 0 {
            add("Centre head",#selector(calibrate))
            add("Stop camera",#selector(pointerMode))
        }
        add(outside ? "Stop snapping in other apps" : "Snap in other apps…",#selector(toggleOutside))
        if outside {
            refreshOutlines()
            let resume = practice.outlinePermission.isHidden ? "Resume automatic outlines" : "Allow Screen Recording for outlines…"
            add(tracing ? "Stop tracing outlines" : resume,#selector(toggleTrace))
        }
        menu.addItem(.separator())
        add("Quit Pip",#selector(quit))
    }
    @objc private func show() { practice.show() }
    @objc private func pointerMode() { setMode(0) }
    @objc private func quit() { NSApp.terminate(nil) }
}
