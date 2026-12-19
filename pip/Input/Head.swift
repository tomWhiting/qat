import AVFoundation
import Vision

struct Head: Sendable {
    let turn: CGPoint?
    let lean: CGPoint
}

struct Tracker {
    var center: CGPoint?
    var filtered: CGPoint?
    var settled: CGPoint?
    var samples = 0
    var sensitivity = 1.0
    var flipX = false
    var flipY = false
    var lean = false

    mutating func reset() {
        center = nil
        filtered = nil
        settled = nil
        samples = 0
    }

    mutating func point(_ head: Head, on screen: CGRect) -> CGPoint? {
        guard let p = lean ? head.lean : head.turn, p.x.isFinite, p.y.isFinite else { return nil }
        // Average the first few frames with the head facing the display centre.
        if samples < 10 {
            let c = center ?? p
            samples += 1
            center = CGPoint(x: c.x + (p.x-c.x)/CGFloat(samples), y: c.y + (p.y-c.y)/CGFloat(samples))
            return nil
        }
        guard let c = center else { return nil }
        let x = (p.x-c.x) * (flipX ? -1 : 1) * sensitivity / (lean ? 0.20 : 0.65)
        let y = (p.y-c.y) * (flipY ? -1 : 1) * sensitivity / (lean ? 0.20 : 0.43)
        let last = filtered ?? .zero
        let weight = min(0.82, 0.19 + hypot(x-last.x, y-last.y)*3)
        let next = CGPoint(x: min(0.5,max(-0.5,last.x + weight*(x-last.x))),
                           y: min(0.5,max(-0.5,last.y + weight*(y-last.y))))
        filtered = next
        let point = CGPoint(x:screen.midX + next.x * screen.width, y:screen.midY + next.y * screen.height)
        // Take up the slack continuously instead of jumping seven points
        // each time the noise crosses the quiet zone.
        guard let anchor = settled else { settled = point; return point }
        let dx = point.x-anchor.x, dy = point.y-anchor.y
        let distance = hypot(dx,dy)
        guard distance > 7 else { return anchor }
        let gain = (distance-7)/distance
        let smooth = CGPoint(x:anchor.x+dx*gain,y:anchor.y+dy*gain)
        settled = smooth
        return smooth
    }
}

enum Observation: Sendable {
    case head(Head), absent, several, failed(String)
}

// Capture session, delegate and Vision request confined to the same serial queue.
// The main actor only receives angles and a centre, never camera frames.
final class Camera: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate, @unchecked Sendable {
    private let queue = DispatchQueue(label: "pip.camera", qos: .userInitiated)
    private var session: AVCaptureSession?
    private let request = VNDetectFaceRectanglesRequest()
    private var last = 0.0
    private var sink: (@Sendable (Observation) -> Void)?

    func start(_ send: @escaping @Sendable (Observation) -> Void) {
        queue.async { [self] in
            guard let device = AVCaptureDevice.default(for: .video),
                  let input = try? AVCaptureDeviceInput(device: device) else {
                send(.failed("Camera unavailable. Try Pointer.")); return
            }
            let camera = AVCaptureSession()
            if camera.canSetSessionPreset(.vga640x480) { camera.sessionPreset = .vga640x480 }
            guard camera.canAddInput(input) else { send(.failed("Camera input unavailable.")); return }
            camera.addInput(input)
            let video = AVCaptureVideoDataOutput()
            video.alwaysDiscardsLateVideoFrames = true
            video.setSampleBufferDelegate(self, queue: queue)
            guard camera.canAddOutput(video) else { send(.failed("No camera output.")); return }
            camera.addOutput(video)
            if let connection = video.connection(with: .video), connection.isVideoMirroringSupported {
                connection.automaticallyAdjustsVideoMirroring = false
                connection.isVideoMirrored = false
            }
            sink = send
            session = camera
            camera.startRunning()
            if !camera.isRunning { send(.failed("Camera could not start.")) }
        }
    }

    func stop() {
        queue.async { [self] in
            sink = nil
            session?.stopRunning()
            session = nil
        }
    }

    func captureOutput(_ output: AVCaptureOutput, didOutput sample: CMSampleBuffer,
                       from connection: AVCaptureConnection) {
        let now = ProcessInfo.processInfo.systemUptime
        guard let sink, now-last >= 0.038, let pixels = CMSampleBufferGetImageBuffer(sample) else { return }
        last = now
        do {
            try VNImageRequestHandler(cvPixelBuffer: pixels, orientation: .up, options: [:]).perform([request])
            guard let faces = request.results, let face = faces.first else { sink(.absent); return }
            guard faces.count == 1 else { sink(.several); return }
            let turn: CGPoint?
            if let yaw = face.yaw, let pitch = face.pitch {
                turn = CGPoint(x: -yaw.doubleValue, y: -pitch.doubleValue)
            } else { turn = nil }
            sink(.head(Head(turn: turn, lean: CGPoint(x: 1-face.boundingBox.midX, y: face.boundingBox.midY))))
        } catch { sink(.failed("Vision tracking stopped. Try Pointer.")) }
    }
}
