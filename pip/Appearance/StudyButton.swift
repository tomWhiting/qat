import AppKit

// These controls draw independently of Pip's inferred outline.
@MainActor
final class StudyButton: NSButton {
    enum Kind: Int, CaseIterable {
        case previous, next, shuffle, speed
        var x: Int { [112,161,229,480][rawValue] }
        var width: Int { [48,48,40,74][rawValue] }
    }
    let kind: Kind
    init(_ kind: Kind) {
        self.kind = kind
        super.init(frame:.zero)
        isBordered = false
        title = ["Previous colour","Next colour","Shuffle colour","Quick snap"][kind.rawValue]
        setAccessibilityLabel(title)
        toolTip = title
        if kind == .speed {
            setButtonType(.pushOnPushOff)
            setAccessibilityRole(.checkBox)
        }
    }
    required init?(coder:NSCoder) { nil }

    override func draw(_ dirtyRect:NSRect) {
        let rect = bounds.insetBy(dx:1,dy:1)
        let half = kind == .previous || kind == .next
        let edge = half ? rect.insetBy(dx:-19,dy:0).offsetBy(dx:kind == .previous ? 19 : -19,dy:0) : rect
        NSGraphicsContext.saveGraphicsState()
        rect.clip()
        let pill = NSBezierPath(roundedRect:edge,xRadius:19,yRadius:19)
        let active = kind == .speed && state == .on
        let color = active ? Palette.tide.color : NSColor(srgbRed:0.18,green:0.23,blue:0.32,alpha:1)
        (isHighlighted ? color.highlight(withLevel:0.18) ?? color : color).setFill()
        pill.fill()
        NSColor.white.withAlphaComponent(0.14).setStroke()
        pill.stroke()
        if kind == .speed {
            let x = active ? bounds.maxX-35 : 5
            NSColor.white.withAlphaComponent(0.94).setFill()
            NSBezierPath(ovalIn:CGRect(x:x,y:5,width:30,height:30)).fill()
        } else {
            let name = ["chevron.left","chevron.right","shuffle"][kind.rawValue]
            let icon = NSImage(systemSymbolName:name,accessibilityDescription:nil)?
                .withSymbolConfiguration(.init(paletteColors:[.white]))
            let x:CGFloat = half ? (kind == .previous ? 21 : 10) : 11
            icon?.draw(in:CGRect(x:x,y:11,width:18,height:18))
        }
        NSGraphicsContext.restoreGraphicsState()
    }
}
