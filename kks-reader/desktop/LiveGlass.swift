import AppKit
import ScreenCaptureKit

/// One crop on a single display. A panel straddling displays uses the
/// native material until it is entirely on one display again.
struct GlassCrop: Equatable, Sendable {
    let display: CGDirectDisplayID
    let region: CGRect
    let size: CGSize
    let scale: Double

    init?(display: CGDirectDisplayID, screen: CGRect, panel: CGRect) {
        guard screen.contains(panel), panel.width >= 2, panel.height >= 2 else { return nil }
        self.display = display
        region = CGRect(x:panel.minX-screen.minX, y:screen.maxY-panel.maxY,
                        width:panel.width,height:panel.height)
        scale = min(1, sqrt(480_000 / (panel.width * panel.height)))
        size = CGSize(width:floor(panel.width*scale),height:floor(panel.height*scale))
    }
    func configuration() -> SCStreamConfiguration {
        let config = SCStreamConfiguration()
        config.sourceRect = region
        config.width = Int(size.width)
        config.height = Int(size.height)
        config.pixelFormat = kCVPixelFormatType_32BGRA
        config.showsCursor = false
        config.capturesAudio = false
        config.queueDepth = 3
        config.minimumFrameInterval = CMTime(value:1,timescale:15)
        return config
    }
}

// All mutable state is confined to the serial sample queue. Keep one
// input while visible so a slider can refilter a stationary desktop.
// Only one frame may be en route to AppKit. Replace queued work with
// the latest input and settings while that frame is being displayed.
private final class GlassOutput: NSObject, SCStreamOutput, SCStreamDelegate, @unchecked Sendable {
    let queue: DispatchQueue
    let deliver: @MainActor @Sendable (CGImage?) -> Void
    let stopped: @MainActor @Sendable () -> Void
    private var filter: GlassFilter
    private var latest: CIImage?
    private var delivering = false
    private var dirty = false

    init(queue: DispatchQueue, filter: GlassFilter, stopped: @escaping @MainActor @Sendable () -> Void,
         deliver: @escaping @MainActor @Sendable (CGImage?) -> Void) {
        self.queue = queue
        self.filter = filter
        self.stopped = stopped
        self.deliver = deliver
    }

    func retune(_ look: GlassLook, placement: Int, crop: GlassCrop) {
        queue.async { [weak self] in
            guard let self else { return }
            self.filter = GlassFilter(look,placement:placement,size:crop.size,scale:crop.scale)
            if self.latest != nil { self.render() }
        }
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        Task { @MainActor in stopped() }
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        dispatchPrecondition(condition:.onQueue(queue))
        guard type == .screen else { return }
        let meta = CMSampleBufferGetSampleAttachmentsArray(sample,createIfNecessary:false)
        let status = (meta as? [[SCStreamFrameInfo:Any]])?.first?[.status] as? Int
        let state = status.flatMap(SCFrameStatus.init(rawValue:))
        if state == .idle { return }
        if sample.isValid, state == .complete, let pixels = sample.imageBuffer {
            latest = CIImage(cvPixelBuffer:pixels)
        } else { latest = nil }
        render()
    }

    private func render() {
        dispatchPrecondition(condition:.onQueue(queue))
        if delivering { dirty = true; return }
        dirty = false
        delivering = true
        let frame = autoreleasepool { latest.flatMap(filter.render) }
        Task { @MainActor in
            deliver(frame)
            queue.async { [weak self] in
                guard let self else { return }
                self.delivering = false
                if self.dirty { self.render() }
            }
        }
    }
}

@MainActor
final class LiveGlass {
    private struct Request: Equatable {
        let crop: GlassCrop
        let look: GlassLook
        let placement: Int
    }
    private var request: Request?
    private var pending: Task<Void,Never>?
    private var tuning: Task<Void,Never>?
    private var stream: SCStream?
    private var output: GlassOutput?
    private var generation = UUID()
    private let queue = DispatchQueue(label:"kks.glass",qos:.userInitiated)

    func stop() {
        generation = UUID()
        pending?.cancel()
        pending = nil
        tuning?.cancel()
        tuning = nil
        stream?.stopCapture(completionHandler:nil)
        stream = nil
        output = nil
        request = nil
    }

    func update(_ look: GlassLook, placement: Int, window: NSWindow,
                display: @escaping @MainActor (CGImage?) -> Void) {
        guard UserDefaults.standard.bool(forKey:GlassBook.liveKey),
              look.strength > 0, look.radius > 0,
              window.isVisible, window.occlusionState.contains(.visible), !window.inLiveResize,
              let screen = window.screen,
              let id = screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? CGDirectDisplayID,
              let crop = GlassCrop(display:id,screen:screen.frame,panel:window.frame) else {
            stop()
            display(nil)
            return
        }
        // Tint and opacity are composited by AppKit. Most feather
        // changes only affect the mask, so keep the same stream for them.
        var filterLook = look
        filterLook.tint = 0
        filterLook.strength = 100
        if look.style != .liquid && look.style != .bokeh { filterLook.feather = 0 }
        let next = Request(crop:crop,look:filterLook,placement:placement)
        if request == next { return }
        if request?.crop == crop {
            request = next
            // Sample the latest selection during a drag, even when events
            // keep arriving faster than a render can finish.
            guard tuning == nil, output != nil else { return }
            tuning = Task { [weak self] in
                do { try await Task.sleep(for:.milliseconds(32)) } catch { return }
                guard let self, let current = self.request else { return }
                self.tuning = nil
                self.output?.retune(current.look,placement:current.placement,crop:current.crop)
            }
            return
        }
        stop()
        display(nil)
        request = next
        let token = generation
        pending = Task { [weak self, weak window] in
            do {
                try await Task.sleep(for:.milliseconds(160))
                guard !Task.isCancelled else { return }
                guard CGPreflightScreenCaptureAccess() else { throw CancellationError() }
                let available = try await SCShareableContent.excludingDesktopWindows(false,onScreenWindowsOnly:true)
                guard !Task.isCancelled, let self, self.generation == token,
                      let screen = available.displays.first(where: { $0.displayID == id }),
                      let app = available.applications.first(where: { $0.processID == getpid() }) else { throw CancellationError() }
                let filter = SCContentFilter(display:screen,excludingApplications:[app],exceptingWindows:[])
                guard let active = self.request else { return }
                let gpu = GlassFilter(active.look,placement:active.placement,size:crop.size,scale:crop.scale)
                let sink = GlassOutput(queue:self.queue,filter:gpu,stopped:{ [weak self] in
                    guard let self, self.generation == token else { return }
                    self.stop()
                    display(nil)
                }) { [weak self, weak window] image in
                    guard let self, self.generation == token, let window, window.isVisible else { return }
                    display(image)
                }
                let capture = SCStream(filter:filter,configuration:crop.configuration(),delegate:sink)
                try capture.addStreamOutput(sink,type:.screen,sampleHandlerQueue:self.queue)
                self.stream = capture
                self.output = sink
                try await capture.startCapture()
                if self.generation != token { try? await capture.stopCapture() }
            } catch {
                guard let self, self.generation == token else { return }
                self.stop()
                display(nil)
            }
        }
    }
}
