import CoreGraphics
import ScreenCaptureKit

// One short radial search per sample around the box. In an opaque image
// look for colour changes across the edge, never a particular fill colour.
enum EdgeTrace {
    static let margin = 5
    static func trace(_ image: CGImage, box: CGSize) -> [CGPoint]? {
        let w = image.width, h = image.height
        guard w <= 1024, h <= 400, w > 24, h > 24, box.width >= 10, box.height >= 10,
              let ctx = CGContext(data:nil,width:w,height:h,bitsPerComponent:8,bytesPerRow:w*4,
                  space:CGColorSpaceCreateDeviceRGB(),bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue),
              let data = ctx.data?.assumingMemoryBound(to:UInt8.self) else { return nil }
        ctx.draw(image,in:CGRect(x:0,y:0,width:w,height:h))
        let sx = CGFloat(w)/(box.width+CGFloat(margin*2))
        let sy = CGFloat(h)/(box.height+CGFloat(margin*2))
        let a = box.width/2, b = box.height/2
        func sample(_ x:CGFloat,_ y:CGFloat) -> Int {
            let col = min(w-1,max(0,Int(CGFloat(w)/2+x*sx)))
            let row = min(h-1,max(0,Int(CGFloat(h)/2-y*sy)))
            return 4*(row*w+col)
        }
        func contrast(_ p:Int,_ q:Int) -> Int {
            max(abs(Int(data[p])-Int(data[q])), abs(Int(data[p+1])-Int(data[q+1])),
                abs(Int(data[p+2])-Int(data[q+2])))
        }

        // A native button's hit area can be much taller than its painted
        // face. Find a consistent inset before following the corners.
        func inset(_ x:CGFloat,_ y:CGFloat) -> CGFloat {
            var hits = [CGFloat]()
            let depth = min(16, (x == 0 ? b : a)*0.48)
            for i in -6...6 {
                let offset = CGFloat(i)/12
                let px = a*(x+offset*abs(y)), py = b*(y+offset*abs(x))
                for d in stride(from:CGFloat(0),through:depth,by:0.5) {
                    let outer = sample(px-(d-0.5)*x,py-(d-0.5)*y)
                    let inner = sample(px-(d+0.5)*x,py-(d+0.5)*y)
                    if contrast(outer,inner) >= 10 { hits.append(d); break }
                }
            }
            guard hits.count >= 8 else { return 0 }
            hits.sort()
            let median = hits[hits.count/2]
            return hits.filter { abs($0-median) <= 1 }.count >= 8 ? median : 0
        }
        let l = inset(-1,0), r = inset(1,0), t = inset(0,1), bottom = inset(0,-1)
        let cx = (l-r)/2, cy = (bottom-t)/2
        let rx = a-(l+r)/2, ry = b-(t+bottom)/2
        var points = [CGPoint]()
        let across = max(12,Int(a)), up = max(12,Int(b))
        let count = 2*(across+up)
        var misses = 0, consecutive = 0
        for i in 0..<count {
            let j = i % (across+up)
            let side: CGFloat = i < across+up ? 1 : -1
            let x = side*(j < across ? 2*CGFloat(j)/CGFloat(across)-1 : 1)
            let y = side*(j < across ? -1 : 2*CGFloat(j-across)/CGFloat(up)-1)
            let vx = rx*x, vy = ry*y
            let length = hypot(vx,vy)
            // A label can have much higher contrast than the rim. Prefer
            // the first clear edge near the expected boundary.
            var score: CGFloat = 0, radius: CGFloat = 1
            var d: CGFloat = -1
            while d < min(32,0.48*length) {
                let r = 1-d/length
                let delta = 0.75/length
                let outer = sample(cx+vx*(r+delta),cy+vy*(r+delta))
                let inner = sample(cx+vx*(r-delta),cy+vy*(r-delta))
                let change = contrast(outer,inner)
                let strength = CGFloat(min(40,change))/(1+0.24*abs(d))
                if change >= 10, strength > score {
                    score = strength
                    radius = r
                }
                d += 0.5
            }
            if score == 0 {
                misses += 1
                consecutive += 1
                if consecutive > count/9 || misses > count/5 { return nil }
            } else { consecutive = 0 }
            points.append(CGPoint(x:(cx+vx*radius)/a,y:(cy+vy*radius)/b))
        }
        var result = [CGPoint]()
        for i in 0..<count {
            let prev = points[(i+count-1)%count], p = points[i], next = points[(i+1)%count]
            let dx = abs((p.x-prev.x)*a), dy = abs((p.y-prev.y)*b)
            guard max(dx,dy) < 8 else { return nil }
            result.append(CGPoint(x:(prev.x+2*p.x+next.x)/4,y:(prev.y+2*p.y+next.y)/4))
        }
        return result
    }

    static func capture(pid:pid_t, box:CGRect, top:CGFloat, owner:CGRect? = nil) async throws -> [CGPoint]? {
        guard box.width >= 10, box.width <= 480, box.height >= 10, box.height <= 180,
              CGPreflightScreenCaptureAccess(), !Task.isCancelled else { return nil }
        let area = CGRect(x:box.minX,y:top-box.maxY,width:box.width,height:box.height)
        let crop = area.insetBy(dx:-CGFloat(margin),dy:-CGFloat(margin))
        let list = try await SCShareableContent.excludingDesktopWindows(true,onScreenWindowsOnly:true)
        let windows = list.windows.filter {
            guard $0.owningApplication?.processID == pid, $0.frame.insetBy(dx:-2,dy:-2).contains(area) else { return false }
            if let owner {
                let frame = CGRect(x:owner.minX,y:top-owner.maxY,width:owner.width,height:owner.height)
                return $0.frame.nearlyEquals(frame)
            }
            return $0.windowLayer == 0
        }
        guard windows.count == 1, let window = windows.first,
              let display = list.displays.first(where:{ $0.frame.contains(crop) }),
              !Task.isCancelled else { return nil }
        let filter = SCContentFilter(display:display,including:[window])
        let config = SCStreamConfiguration()
        config.sourceRect = crop.offsetBy(dx:-display.frame.minX,dy:-display.frame.minY)
        config.width = Int(crop.width*2)
        config.height = Int(crop.height*2)
        config.showsCursor = false
        config.capturesAudio = false
        let image = try await SCScreenshotManager.captureImage(contentFilter:filter,configuration:config)
        guard !Task.isCancelled else { return nil }
        return trace(image,box:box.size)
    }
}
