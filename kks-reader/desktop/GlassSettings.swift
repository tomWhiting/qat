import SwiftUI
import CoreImage

struct GlassSettings: View {
    var request: UUID?
    @ObservedObject private var activity = GlassActivity.shared
    @State private var side = GlassSide.reader
    @State private var readerInk = OverlayInk.read(.reader)
    @State private var draftInk = OverlayInk.read(.draft)
    private var ink: OverlayInk { side == .reader ? readerInk : draftInk }
    @State private var book = GlassBook.read()
    @State private var denied = false
    @AppStorage(GlassBook.liveKey) private var live = false
    @AppStorage("workspace.floatingDictation.dock") private var draftDock = WorkspacePanel.defaultDraftDock
    @AppStorage("readerEdge") private var readerEdge = "left"
    private var placement: Int {
        if side == .draft { return draftDock }
        return readerEdge == "right" ? 6 : readerEdge == "left" ? 5 : 0
    }
    @AppStorage("readerFontFamily") private var family = "Palatino"
    @AppStorage("readerFontSize") private var size = 16.0
    @Environment(\.accessibilityReduceTransparency) private var reduced

    private static let families = ["System","Palatino","Georgia","Times New Roman","Baskerville",
                                   "Avenir Next","Helvetica Neue","Verdana","Menlo"]
    private var look: GlassLook { book.look(side) }

    private func apply(_ choice: GlassLook, to target: GlassSide) {
        book.set(choice,for:target)
        book.store()
    }

    private func slider(_ label: String, _ key: WritableKeyPath<GlassLook,Double>, _ limit: Double, _ unit: String = "%") -> some View {
        HStack {
            Text(label).frame(width:76,alignment:.leading)
            Slider(value:SwiftUI.Binding(get:{ look[keyPath:key] },set:{ value in
                var next = look
                next[keyPath:key] = value.rounded()
                if next != look { apply(next,to:side) }
            }),in:0...limit).accessibilityLabel(label)
            Text("\(Int(look[keyPath:key].rounded()))\(unit)").monospacedDigit().foregroundStyle(.secondary)
                .frame(width:56,alignment:.trailing)
        }
    }

    private var status: String {
        if reduced { return "Reduce Transparency is on. Only tint is visible on the desktop." }
        if denied || (live && !CGPreflightScreenCaptureAccess()) {
            return "Screen access unavailable. Allow KKS Dictate in Privacy & Security → Screen & System Audio Recording, then reopen the app."
        }
        if !live { return "Mac material on desktop. Enable live optics for Defocus, Bloom and Bend." }
        if look.strength == 0 || look.radius == 0 { return "Set Defocus and Strength above zero to see the effect." }
        if activity.active.contains(side) { return "\(side.rawValue) · Live optics active" }
        return "Waiting for \(side.rawValue). Open it on one display. The Mac material stays visible until the first frame."
    }

    private var access: some View {
        VStack(alignment:.leading,spacing:5) {
            Toggle("Live desktop optics",isOn:SwiftUI.Binding(get:{ live },set:{ value in
                if value && !CGPreflightScreenCaptureAccess() && !CGRequestScreenCaptureAccess() {
                    denied = true
                    return
                }
                denied = false
                live = value
                if value {
                    for target in GlassSide.allCases { book.set(book.look(target),for:target) }
                }
                book.store()
            })).toggleStyle(.switch).controlSize(.small)
            Text(status).foregroundStyle(.primary)
            Text("Uses Screen Recording access behind both overlays. Frames stay on this Mac in memory only.")
        }.font(.caption).foregroundStyle(.secondary).fixedSize(horizontal:false,vertical:true)
    }

    var body: some View {
        VStack(alignment:.leading,spacing:9) {
            HStack {
                Picker("Overlay",selection:$side) {
                    ForEach(GlassSide.allCases,id:\.self) { Text($0.rawValue).tag($0) }
                }.labelsHidden().pickerStyle(.segmented).frame(maxWidth:260)
                Spacer()
                Menu("Position") {
                    let choices = side == .draft ? WorkspacePanel.draftPositions : WorkspacePanel.readerPositions
                    ForEach(choices,id:\.0) { id,name in
                        Button {
                            if side == .draft {
                                draftDock = id
                                NotificationCenter.default.post(name:.draftDockChanged,object:nil)
                            } else {
                                readerEdge = id == 5 ? "left" : id == 6 ? "right" : "floating"
                                NotificationCenter.default.post(name:.readerEdgeChanged,object:nil)
                            }
                        } label: {
                            if placement == id { Label(name,systemImage:"checkmark") }
                            else { Text(name) }
                        }
                    }
                }.fixedSize()
                Button("Match both") {
                    apply(look,to:side.other)
                    if side == .reader { draftInk = readerInk } else { readerInk = draftInk }
                }.help("Copy this look to " + side.other.rawValue)
                Button("Reset") { apply(look.style.initial,to:side) }.help("Restore this preset on " + side.rawValue)
            }
            Text("Choose the same edge to share a sidebar. Drag the inner grip to resize or double-click to reset.")
                .font(.caption).foregroundStyle(.secondary)
            access
            GlassSample(look:look,side:side,family:family,size:size,ink:ink,placement:placement)
                .overlay(alignment:.topLeading) {
                    Text(activity.active.contains(side) ? "Sample" : "Preview only")
                        .font(.caption2.weight(.medium)).foregroundStyle(.white)
                        .padding(.horizontal,7).padding(.vertical,3)
                        .background(.black.opacity(0.45),in:Capsule()).padding(6)
                }
            HStack(spacing:6) {
                ForEach(GlassStyle.allCases,id:\.self) { style in
                    Button {
                        apply(book.look(side,style:style),to:side)
                    } label: {
                        Text(style.rawValue).frame(maxWidth:.infinity).padding(.vertical,6)
                            .background(look.style == style ? Color.accentColor.opacity(0.2) : .secondary.opacity(0.07),
                                        in:RoundedRectangle(cornerRadius:7)).contentShape(Rectangle())
                    }.buttonStyle(.plain).accessibilityAddTraits(look.style == style ? .isSelected : [])
                }
            }
            slider("Defocus",\.radius,60," pt")
            slider("Feather",\.feather,240," pt")
            slider("Strength",\.strength,100)
            slider("Tint",\.tint,70)
            if look.style == .bokeh { slider("Bloom",\.accent,100) }
            if look.style == .liquid { slider("Bend",\.accent,100) }
            Divider()
            HStack {
                Picker("Shared font",selection:$family) {
                    if !Self.families.contains(family) { Text(family).tag(family) }
                    ForEach(Self.families,id:\.self) { Text($0).tag($0) }
                }.onChange(of:family) { NotificationCenter.default.post(name:.readerTypographyChanged,object:nil) }
                Stepper("\(Int(size.rounded())) pt",value:$size,in:11...28,step:1)
                    .fixedSize().onChange(of:size) { NotificationCenter.default.post(name:.readerTypographyChanged,object:nil) }
            }
            InkControls(side:side,ink:side == .reader ? $readerInk : $draftInk)
        }.onChange(of:readerInk) { readerInk.save(.reader) }
        .onChange(of:draftInk) { draftInk.save(.draft) }
        .onChange(of:request,initial:true) {
            if request != nil { side = .draft }
        }
    }
}

private struct GlassSample: View {
    let look: GlassLook
    let side: GlassSide
    let family: String
    let size: Double
    let ink: OverlayInk
    let placement: Int
    @State private var result: CGImage?
    private static let scene: CGImage = {
        let bitmap = CGContext(data:nil,width:1200,height:272,bitsPerComponent:8,bytesPerRow:0,
            space:CGColorSpaceCreateDeviceRGB(),bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
        bitmap.scaleBy(x:2,y:2)
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        NSGraphicsContext.current = NSGraphicsContext(cgContext:bitmap,flipped:false)
        let rect = NSRect(x:0,y:0,width:600,height:136)
        NSGradient(colors:[NSColor(red:0.06,green:0.13,blue:0.25,alpha:1),
                           NSColor(red:0.76,green:0.48,blue:0.45,alpha:1),
                           NSColor(red:0.08,green:0.15,blue:0.32,alpha:1)])?.draw(in:rect,angle:90)
        for n in 0...2 {
            let p = NSBezierPath()
            p.move(to:.zero)
            for x in 0...600 {
                let t = Double(x)+Double(n)*155
                let y = 66-Double(n)*13 + 12*sin(t*0.027) + 6*cos(t*0.078) + 1.1*sin(t*0.49)
                p.line(to:NSPoint(x:Double(x),y:y))
            }
            p.line(to:NSPoint(x:600,y:0))
            NSColor(red:0.05,green:0.13,blue:0.24,alpha:0.45+0.2*Double(n)).setFill()
            p.fill()
        }
        for i in 0..<160 {
            let x = Double((i*103)%599), y = 26+Double(i*i%23)+9*sin(x*0.04)
            let r = i%9 == 1 ? 3.0 : 1.1
            let color = i%4 == 1 ? NSColor.systemTeal : NSColor.orange
            color.withAlphaComponent(0.23).setFill()
            NSBezierPath(ovalIn:NSRect(x:x-r*2,y:y-r*2,width:4*r,height:4*r)).fill()
            NSColor.white.setFill()
            NSBezierPath(ovalIn:NSRect(x:x-r/2,y:y-r/2,width:r,height:r)).fill()
        }
        return bitmap.makeImage()!
    }()

    private var left: Bool { [1,3,5].contains(placement) || (placement == 0 && side == .reader) }
    private var text: some View {
        Text(side == .reader ? "The blue hour\nLights along the water" : "I’d like to keep the light\nbehind the words.")
            .font(family == "System" ? .system(size:size) : .custom(family,size:size))
            .foregroundStyle(.white).shadow(radius:2).lineLimit(2).minimumScaleFactor(0.72)
    }

    var body: some View {
        GeometryReader { geo in
            let width = geo.size.width
            let edge = min(0.65,look.feather/max(1,width)) / (look.style == .liquid ? 2.8 : 1)
            ZStack(alignment:left ? .leading : .trailing) {
                Image(decorative:Self.scene,scale:1).resizable()
                ZStack(alignment:left ? .leading : .trailing) {
                    if let result {
                        Image(decorative:result,scale:1).resizable().frame(width:width*0.65)
                            .opacity(look.strength/100)
                    }
                    Color.black.opacity(look.tint/100)
                }.mask {
                    if look.style == .veil {
                        text.hidden().background {
                            RoundedRectangle(cornerRadius:10)
                                .padding(-6).blur(radius:look.feather/9)
                        }.frame(maxWidth:.infinity,alignment:left ? .leading : .trailing).padding(.horizontal,18)
                    } else {
                        LinearGradient(stops:[.init(color:.white,location:0.65-edge),
                                              .init(color:.clear,location:0.65)],
                                       startPoint:left ? .leading : .trailing,endPoint:left ? .trailing : .leading)
                    }
                }
                InkSample(side:side,ink:ink,size:size,family:family)
                    .frame(width:width*0.7,height:86).padding(.horizontal,12).allowsHitTesting(false)
            }.frame(width:width,height:geo.size.height)
        }.frame(height:114).clipShape(RoundedRectangle(cornerRadius:10))
        .task(id:Key(look:look,side:side,placement:placement)) {
            do { try await Task.sleep(for:.milliseconds(32)) } catch { return }
            let source = Self.scene, choice = look, dock = placement, onLeft = left
            let filtered = await Task.detached(priority:.userInitiated) {
                // The visible glass occupies 65% of the scene. Align the
                // filter edge with the mask, not with the far side of the sample.
                let scene = CIImage(cgImage:source)
                let width = scene.extent.width*0.65
                let x = onLeft ? 0 : scene.extent.width-width
                let rect = CGRect(x:x,y:0,width:width,height:scene.extent.height)
                let input = scene.cropped(to:rect).transformed(by:.init(translationX:-x,y:0))
                return GlassFilter(choice,placement:dock,size:input.extent.size,scale:Double(source.width)/600).render(input)
            }.value
            if !Task.isCancelled { result = filtered }
        }
    }
    private struct Key: Equatable { let look: GlassLook; let side: GlassSide; let placement: Int }
}
