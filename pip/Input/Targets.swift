import AppKit
import ApplicationServices

struct Magnet {
    var held: CGRect?
    var radius = 42.0

    mutating func pick(_ point: CGPoint, among controls: [CGRect]) -> CGRect? {
        var best = Double.infinity
        var winner: CGRect?
        for rect in controls where rect.width > 0 && rect.height > 0 {
            let d = pip_distance(point.x, point.y, rect.minX, rect.minY, rect.width, rect.height)
            let bias = rect == held ? min(radius * 0.45, 16) : 0
            guard d <= radius + bias else { continue }
            let score = d - bias
            if score < best || (score == best && rect.width * rect.height < (winner?.width ?? 0) * (winner?.height ?? 0)) {
                best = score
                winner = rect
            }
        }
        held = winner
        return winner
    }
}

enum Targets {
    private static let roles: Set<String> = [
        "AXButton", "AXCheckBox", "AXRadioButton", "AXTextField", "AXComboBox", "AXPopUpButton",
        "AXSlider", "AXLink", "AXMenuButton", "AXDisclosureTriangle", "AXSwitch", "AXTab"
    ]

    // Query geometry, roles and the on/off state of switches only.
    struct Candidate: Sendable {
        let rect: CGRect
        let contour: Contour
        let window: CGRect?
    }

    static func nearby(_ pid: pid_t, _ aim: CGPoint, top: CGFloat, radius: CGFloat) -> [Candidate] {
        let app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, 0.025)
        let deadline = ProcessInfo.processInfo.systemUptime + 0.055
        func attribute(_ object: AXUIElement, _ key: String) -> CFTypeRef? {
            var value: CFTypeRef?
            guard AXUIElementCopyAttributeValue(object, key as CFString, &value) == .success else { return nil }
            return value
        }
        func frame(_ object: AXUIElement, isWindow: Bool = false) -> CGRect? {
            guard let pos = attribute(object,kAXPositionAttribute), CFGetTypeID(pos) == AXValueGetTypeID(),
                  let size = attribute(object,kAXSizeAttribute), CFGetTypeID(size) == AXValueGetTypeID() else { return nil }
            var p = CGPoint.zero, s = CGSize.zero
            guard AXValueGetValue(pos as! AXValue,.cgPoint,&p), AXValueGetValue(size as! AXValue,.cgSize,&s),
                  s.width >= 6, s.height >= 6, s.width.isFinite, s.height.isFinite,
                  isWindow || (s.width <= 780 && s.height <= 180),
                  p.x.isFinite, p.y.isFinite else { return nil }
            return CGRect(x: p.x, y: top - p.y - s.height, width: s.width, height: s.height)
        }
        var targets = [Candidate]()
        for (x,y) in [(0,0),(0,1),(0,-1),(-1,0),(1,0),(-1,-1),(1,1),(-1,1),(1,-1)] {
            if ProcessInfo.processInfo.systemUptime > deadline { break }
            let step = (x*y == 0 ? 0.82 : 0.6) * radius
            let p = CGPoint(x: aim.x + CGFloat(x)*step, y: aim.y + CGFloat(y)*step)
            if targets.contains(where: { $0.rect.contains(p) }) { continue }
            var hit: AXUIElement?
            guard AXUIElementCopyElementAtPosition(app,Float(p.x),Float(top-p.y),&hit) == .success else { continue }
            for _ in 0..<4 {
                guard let current = hit, ProcessInfo.processInfo.systemUptime < deadline else { break }
                AXUIElementSetMessagingTimeout(current,0.025)
                guard let role = attribute(current,kAXRoleAttribute) as? String,
                      role != "AXWindow", role != "AXApplication" else { break }
                if roles.contains(role), let rect = frame(current), rect.contains(p) {
                    var style = Contour.fallback(rect)
                    let half = min(rect.width,rect.height)/2
                    if role == "AXSwitch" || (role == "AXCheckBox" && attribute(current,kAXSubroleAttribute) as? String == "AXSwitch") {
                        let state = attribute(current,kAXValueAttribute) as? NSNumber
                        style = Contour(left:half,right:half,thumb:state?.boolValue)
                    } else if role == "AXRadioButton" || role == "AXSlider" {
                        style = Contour(left:half,right:half)
                    } else if role == "AXCheckBox" || role == "AXLink" {
                        style = Contour(left:3,right:3)
                    }
                    var owner: CGRect?
                    if let window = attribute(current,kAXWindowAttribute),
                       CFGetTypeID(window) == AXUIElementGetTypeID() {
                        owner = frame(window as! AXUIElement, isWindow:true)
                    }
                    targets.append(Candidate(rect:rect,contour:style,window:owner))
                    if x == 0 && y == 0 { return targets }
                    break
                }
                guard let parent = attribute(current,kAXParentAttribute), CFGetTypeID(parent) == AXUIElementGetTypeID() else { break }
                hit = (parent as! AXUIElement)
            }
        }
        return targets
    }
}
