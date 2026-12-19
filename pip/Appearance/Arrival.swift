import Foundation

// One encounter runs on the display clock. Only a different destination
// can start another. Lorien retains the presented pose across interruptions.
struct Arrival {
    private enum Phase { case free, approach, lookBack, spread, lift, returnHome }
    var quick = false
    private(set) var curl = 0.0
    private var departingCurl = 0.0
    private var lastSmile = -Double.infinity
    private var settled = false

    // Only a completed action on a settled control can earn a smile.
    @discardableResult
    mutating func celebrate(at now: Double, screen: CGRect) -> Bool {
        guard settled, let box, phase == .spread, now-lastSmile > 3 else { return false }
        let up = min(screen.maxY-29, box.maxY+35)
        guard direct(CGPoint(x:box.midX,y:up)) else { return false }
        lastSmile = now
        settled = false
        start = now
        departingCurl = 0
        phase = .lift
        speed = 1
        return true
    }
    private var speed = 1.0
    private var phase = Phase.free
    private var start = 0.0
    private var goal: CGPoint?
    private var box: CGRect?
    private var glance = CGPoint.zero
    private var lastFrame: Double?

    private func direct(_ point: CGPoint, gaze: CGPoint = .zero, cover: CGRect = .zero) -> Bool {
        pip_aim(point.x,point.y,gaze.x,gaze.y,cover.minX,cover.minY,cover.width,cover.height) == 1
    }

    mutating func aim(_ point: CGPoint, target: CGRect?, screen: CGRect, now: Double) -> Bool {
        let room = screen.insetBy(dx:26,dy:26)
        let next = target
        var destination: CGPoint
        let gaze: CGPoint
        if let next {
            if let box, box.nearlyEquals(next) { return false }
            let right = next.maxX + 24 <= room.maxX &&
                (goal == nil || (goal?.x ?? 0) >= next.midX || next.minX-24 < room.minX)
            destination = CGPoint(x:right ? next.maxX+24 : next.minX-24, y:next.midY)
            gaze = CGPoint(x:right ? -6 : 6,y:0)
        } else {
            // Free movement leaves the real pointer exposed.
            // Curve around the display margin rather than jumping to the
            // other side whenever a noisy sample crosses the threshold.
            let x = min(30,max(-30,room.maxX-point.x-30))
            let y = min(30,max(-30,room.minY-point.y+30))
            destination = CGPoint(x:point.x+x,y:point.y+y)
            gaze = CGPoint(x:(-x/15).rounded(),y:(-y/15).rounded())
        }
        destination.x = min(room.maxX,max(room.minX,destination.x))
        destination.y = min(room.maxY,max(room.minY,destination.y))
        if let goal, next == nil, box == nil, glance == gaze,
           hypot(goal.x-destination.x,goal.y-destination.y) < 1.5 { return false }
        guard direct(destination,gaze:gaze) else { return false }
        // Under continuous input allow a frame's travel even if the latest
        // pointer event arrived immediately before the display callback.
        settled = false
        departingCurl = curl
        speed = next != nil && quick ? 1.85 : 1
        start = goal == nil && next == nil ? now-0.2 : max(lastFrame ?? now,now-0.016)
        phase = next == nil ? .free : .approach
        goal = destination
        box = next
        glance = gaze
        return true
    }

    mutating func frame(at now: Double, reduced: Bool) -> (pose: PipPose, done: Bool) {
        lastFrame = now
        let elapsed = reduced ? 2 : max(0,now-start)*speed
        func ease(_ seconds: Double, _ duration: Double) -> Double {
            let t = max(0,min(1,seconds/duration))
            return t*t*(3-2*t)
        }

        curl = departingCurl*(1-ease(elapsed,0.12))
        if let goal, let box {
            if phase == .lift {
                curl = ease(elapsed-0.22,0.23)*(1-ease(elapsed-1.06,0.23))
                if elapsed < 1.29 { return (pip_frame(ease(elapsed,0.22)),false) }
                guard pip_frame(1).valid == 1,
                      direct(CGPoint(x:box.midX,y:box.midY),cover:box) else { return (PipPose(),true) }
                phase = .returnHome
            }
            // Hold the sideways glance, then turn just the eyes towards the
            // viewer. Finish each leg even when the display skipped a beat.
            if phase == .approach && elapsed >= 0.32 {
                guard pip_frame(1).valid == 1, direct(goal) else { return (PipPose(),true) }
                phase = .lookBack
            }
            if phase == .lookBack && elapsed >= 0.50 {
                let middle = CGPoint(x:box.midX,y:box.midY)
                guard pip_frame(1).valid == 1, direct(middle,cover:box) else { return (PipPose(),true) }
                phase = .spread
            }
        }
        switch phase {
        case .free:
            let t = min(1,elapsed/0.16)
            return (pip_frame(1-pow(1-t,3)), t == 1)
        case .approach:
            return (pip_frame(ease(elapsed,0.17)),false)
        case .lookBack:
            return (pip_frame(ease(elapsed-0.32,0.12)),false)
        case .lift: return (PipPose(),true)
        case .spread, .returnHome:
            let t = ease(elapsed-(phase == .spread ? 0.50 : 1.29),0.30)
            if t == 1 { phase = .spread; settled = true }
            return (pip_frame(t),t == 1)
        }
    }
}
