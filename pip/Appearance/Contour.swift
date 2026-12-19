import AppKit

// Model the two ends independently. In particular, an end segment of a
// navigation control often has two square corners and two round ones.
struct Contour: Equatable, Sendable {
    var left: CGFloat
    var right: CGFloat
    var thumb: Bool?
    var edge: [CGPoint]?

    static func fallback(_ box: CGRect) -> Self {
        let d = min(box.height,box.width)
        let r = abs(box.width-box.height) < 2 && d <= 24 ? d/2 : min(9,d/3)
        return Self(left:r,right:r)
    }

    func path(in rect:CGRect, open:CGFloat, padding:CGFloat = 0) -> CGPath {
        if let edge, open > 0, !edge.isEmpty {
            let traced = CGMutablePath()
            for (index,p) in edge.enumerated() {
                let scale = open + (1-open)/max(0.01,hypot(p.x,p.y))
                let q = CGPoint(x:rect.midX+rect.width/2*p.x*scale,y:rect.midY+rect.height/2*p.y*scale)
                if index == 0 { traced.move(to:q) } else { traced.addLine(to:q) }
            }
            traced.closeSubpath()
            return traced
        }
        let maxR = min(rect.width,rect.height)/2
        let l = min(maxR,17+(left-17)*open+padding), r = min(maxR,17+(right-17)*open+padding)
        let path = CGMutablePath()
        let x = rect.minX, y = rect.minY, u = rect.maxX, v = rect.maxY
        path.move(to:CGPoint(x:x+l,y:y))
        func bend(_ a:CGFloat,_ b:CGFloat,_ c:CGFloat,_ d:CGFloat,_ radius:CGFloat) {
            path.addArc(tangent1End:CGPoint(x:a,y:b),tangent2End:CGPoint(x:c,y:d),radius:radius)
        }
        bend(u,y,u,v,r)
        bend(u,v,x,v,r)
        bend(x,v,x,y,l)
        bend(x,y,u,y,l)
        path.closeSubpath()
        return path
    }

    // Render one control against a known matte, never the user's desktop.
    // Fit the outside edge *before* encountering label, icon or switch thumb.
    @MainActor static func measure(_ view: NSView) -> Self? {
        let w = Int(view.bounds.width)*2, h = Int(view.bounds.height)*2
        guard (16...640).contains(w), (16...160).contains(h),
              let image = NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:w,pixelsHigh:h,
                  bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,
                  bitmapFormat:[],bytesPerRow:w*4,bitsPerPixel:32),
              let graphics = NSGraphicsContext(bitmapImageRep:image), let pixels = image.bitmapData else { return nil }
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = graphics
        let ctx = graphics.cgContext
        ctx.clear(CGRect(x:0,y:0,width:w,height:h))
        ctx.scaleBy(x:2,y:2)
        view.draw(view.bounds)
        NSGraphicsContext.restoreGraphicsState()

        func radius(fromRight:Bool) -> CGFloat? {
            let half = min(w,h)/2
            var margin = [Double]()
            for row in 0..<h {
                let base = row*w*4+3
                guard let offset = (0..<half).first(where:{ pixels[base+4*(fromRight ? w-1-$0 : $0)] >= 96 }) else {
                    if row > 3 && row < h-4 { return nil }
                    continue
                }
                margin.append(Double(offset))
            }
            guard margin.count > h-8 else { return nil }
            let n = margin.count
            let inset = margin[n/2]
            var best = Double.infinity, result = 0
            for r in 0...min(half,n/2) {
                var error = 0.0
                for y in 0..<n {
                    let dy = max(0,Double(r-min(y,n-1-y))-0.5)
                    let predicted = Double(r) - sqrt(max(0,Double(r*r)-dy*dy))
                    error += abs(margin[y]-inset-predicted)
                }
                if error < best { best = error; result = r }
            }
            return best / Double(n) < 1.25 ? CGFloat(result)/2 : nil
        }
        guard let left = radius(fromRight:false), let right = radius(fromRight:true) else { return nil }
        return Self(left:left,right:right)
    }
}
