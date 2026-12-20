import SwiftUI
import AVFoundation

struct GateReading: Decodable {
    let speech, raw, web, silero: Bool
    let level, threshold, probability: Double
    var peaks:[Double]?
    static func db(_ value:Double) -> Double { max(-90,20 * log10(max(0.00001,value))) }
}

// Events arrive on transitions and otherwise every 100 ms. Count samples,
// not events, so a chattering detector doesn't get a larger vote.
struct QuietSample {
    static let length = 4 * 16000
    let start:Int
    var through:Int
    var previous:GateReading
    var web = 0, silero = 0, speech = 0
    var peak = 0.0
    var done:Bool { through >= start + Self.length }
    init(at:Int,point:GateReading) { start = at; through = at; previous = point }
    mutating func advance(to end:Int,point:GateReading) {
        guard end > through, !done else { return }
        let n = min(end, start + Self.length) - through
        if previous.web { web += n }
        if previous.silero { silero += n }
        if previous.speech { speech += n }
        peak = max(peak, previous.level)
        through += n
        previous = point
    }
    var advice:String {
        guard done else { return "Stay quiet for \(Int(ceil(Double(start + Self.length - through)/16000))) s…" }
        if peak == 0 { return "Only digital silence arrived. Check the input device and its mute switch." }
        if speech == 0 { return "No speech detected in this sample. Try a soft sentence next and check the first and last words." }
        let lead = "Speech detected for \(speech / 16) ms in 4 s of room noise. "
        if web > silero { return lead + "Try a higher WebRTC noise margin or a more aggressive mode." }
        if silero > web { return lead + "Try raising Silero onset slightly and repeat the quiet check." }
        return lead + "Both detectors triggered. Move the mic closer, reduce input gain and compare again."
    }
}

@MainActor final class GateMonitor: ObservableObject {
    @Published var points = [GateReading]()
    @Published var testing = false
    @Published var status = ""
    @Published var words = ""
    @Published var route = ""
    @Published var finishing = false
    @Published var room:QuietSample?
    struct Word:Decodable {
        let text:String
        let start,end:Int
        let estimated:Bool?
    }
    struct Window:Decodable {
        let start,end:Int
        let data:[Word]
        let sample_rate:Int?
    }
    struct Sample {
        let end:Int
        let height:Double
        let gate:GateReading
    }
    private(set) var latest = 0
    private(set) var wave:[Sample] = []
    @Published var labels:[Word] = []
    @Published var rewind = 0.0
    var visible = false
    func timing(_ event:Reading) {
        guard event.original == "words", let window = try? JSONDecoder().decode(Window.self,from:Data(event.text.utf8)),
              (window.sample_rate ?? 16000) == 16000, (0...3602*16000).contains(event.level),
              window.start >= 0, window.end >= window.start, window.end <= 181*16000 else { return }
        let base = event.level
        labels.removeAll { $0.start >= base+window.start && $0.start < base+window.end }
        for w in window.data where w.start >= 0 && w.end > w.start && w.end <= 181*16000 {
            labels.append(Word(text:String(w.text.prefix(64)),start:base+w.start,end:base+w.end,estimated:w.estimated))
        }
        if labels.count > 2048 { labels.removeFirst(labels.count-2048) }
    }
    private var worker: Worker?
    private var reload: Task<Void,Never>?
    private var deadline: Task<Void,Never>?

    func accept(_ point:GateReading,at end:Int) {
        if points.count >= 90 { points.removeFirst() }
        points.append(point)
        let peaks = point.peaks ?? [point.level * 32768]
        for (i,peak) in peaks.enumerated() {
            wave.append(Sample(end:end-(peaks.count-i-1)*320,height:peak/32768,gate:point))
        }
        if wave.count > 3100 { wave.removeFirst(100) }
        latest = end
        if room?.done == false { room?.advance(to:end,point:point) }
    }
    func sampleRoom() {
        if let point = points.last { room = QuietSample(at:latest,point:point) }
    }
    func stop(_ message:String = "", keep:Bool = false) {
        reload?.cancel()
        reload = nil
        deadline?.cancel()
        deadline = nil
        worker?.close()
        worker = nil
        testing = false
        finishing = false
        status = message
        if room?.done == false { room = nil }
        if !keep {
            room = nil
            route = ""
            words = ""
            points.removeAll()
            latest = 0
            wave.removeAll()
            labels.removeAll()
            rewind = 0
        }
    }
    func finish() {
        guard testing else { return }
        guard !route.isEmpty else { stop("Mic test complete.",keep:true); return }
        if finishing { stop("Stopped. Last draft shown.",keep:true); return }
        do {
            try worker?.stop()
            draining()
        } catch { stop("Couldn’t finish. Last draft shown.",keep:true) }
    }
    private func draining() {
        finishing = true
        status = "Mic off · waiting for final words…"
        deadline?.cancel()
        deadline = Task { [weak self] in
            do { try await Task.sleep(for:.seconds(12)) } catch { return }
            self?.stop("Timed out. Last draft shown.",keep:true)
        }
    }
    func change(_ options:GateOptions) {
        guard testing else { return }
        if !route.isEmpty { stop("Tuning changed. Start a new word test to compare.",keep:false); return }
        reload?.cancel()
        reload = Task { [weak self] in
            do { try await Task.sleep(for:.milliseconds(380)) } catch { return }
            guard let self, self.testing else { return }
            self.start(options)
        }
    }
    func receive(_ event:Reading) {
        switch event.kind {
        case "gate":
            if let sample = try? JSONDecoder().decode(GateReading.self,from:Data(event.text.utf8)) {
                if route.isEmpty { status = "Testing locally" }
                accept(sample,at:event.level)
            }
        case "device": status = event.text
        case "signal": timing(event)
        case "draft","final":
            // The listener replaces the entire hypothesis, including corrections.
            // Exclude vocabulary substitutions and never erase a useful partial.
            if !event.original.isEmpty { words = event.original }
            if event.kind == "final" {
                stop(event.original.isEmpty ? (words.isEmpty ? "No words returned." : "No final words. Last draft shown.") : "Final transcript",keep:true)
            }
        case "retry": labels.removeAll { $0.start >= event.level }; status = "Retrying transcription…"
        case "limit": draining()
        case "error": stop(event.text,keep:true)
        case "monitorDone": stop("One-minute test complete.",keep:true)
        default: break
        }
    }
    // nil is always meter-only. A listener is selected only by Test with words.
    func start(_ options:GateOptions,listener:Bool? = nil) {
        stop()
        if let issue = options.problem { status = issue; return }
        guard options.wire != nil || listener != nil else { return }
        guard AVCaptureDevice.authorizationStatus(for:.audio) == .authorized else {
            if AVCaptureDevice.authorizationStatus(for:.audio) == .notDetermined {
                AVCaptureDevice.requestAccess(for:.audio) { _ in }
            }
            status = "Allow microphone access, then press Test again."
            return
        }
        let client = Worker()
        worker = client
        testing = true
        route = listener.map { $0 ? "Rocket Fish" : "This Mac" } ?? ""
        status = "Starting…"
        client.onReading = { [weak self,weak client] event in
            guard let self, let client, self.worker === client else { return }
            self.receive(event)
        }
        client.onEnd = { [weak self,weak client] message in
            guard let self, let client, self.worker === client else { return }
            self.stop(message,keep:true)
        }
        do {
            try client.start(remote:listener ?? false,monitor:options.wire,testWords:listener != nil)
            if listener != nil {
                deadline = Task { [weak self] in
                    do { try await Task.sleep(for:.seconds(60)) } catch { return }
                    self?.finish()
                }
            }
        } catch { stop(error.localizedDescription) }
    }
}

private struct SpeechMeter: View {
    @ObservedObject var monitor: GateMonitor
    let options:GateOptions
    let remote,active:Bool

    private var end:Int { max(96000, monitor.latest - Int(monitor.rewind*16000)) }
    private var timeline:some View {
        Canvas { context,size in
            let width = size.width / 96000
            let left = end - 96000
            let right = end
            func x(_ tick:Int) -> CGFloat { CGFloat(tick-left)*width }
            for sample in monitor.wave.reversed() {
                if sample.end <= left { break }
                if sample.end > right { continue }
                let p = sample.gate
                let h = min(23,max(0.7,23 * sqrt(sample.height)))
                let pos = x(sample.end-320)
                let w = max(1,320*width)
                context.fill(Path(CGRect(x:pos,y:24-h,width:w,height:2*h)),with:.color(p.speech ? .teal : .secondary.opacity(0.5)))
                for web in [true,false] {
                    if web && options.engine == "Silero" || !web && options.engine == "WebRTC" { continue }
                    let bottom:CGFloat = web ? 69 : 91
                    let fraction = web ? 1+GateReading.db(p.level)/90 : max(0,p.probability)
                    let level = max(1,18*fraction)
                    let open = web ? p.web : p.silero
                    let threshold = web ? 1+GateReading.db(p.threshold)/90 : (open ? options.off : options.on)
                    context.fill(Path(CGRect(x:pos,y:bottom-level,width:w,height:level)),with:.color(open ? .teal : .secondary.opacity(0.25)))
                    context.fill(Path(CGRect(x:pos,y:bottom-18*threshold,width:w,height:1)),with:.color(.orange))
                }
            }
            var lanes = [CGFloat](repeating:-1,count:2)
            for word in monitor.labels where word.end > left && word.start < right {
                let pos = max(0,x(word.start))
                let colour:Color = word.estimated == false ? .primary : .secondary
                context.fill(Path(CGRect(x:pos,y:94,width:max(1,x(word.end)-pos),height:2)),with:.color(colour.opacity(0.6)))
                let label = context.resolve(Text((word.estimated == false ? "" : "≈")+word.text).font(.caption).foregroundColor(colour))
                guard let lane = lanes.firstIndex(where:{ $0 <= pos }) else { continue }
                lanes[lane] = pos + label.measure(in:size).width + 4
                context.draw(label,at:CGPoint(x:pos,y:CGFloat(99 + 15*lane)),anchor:.topLeading)
            }
        }.frame(height:132).background(.quaternary,in:RoundedRectangle(cornerRadius:6))
    }

    var body: some View {
        VStack(alignment:.leading,spacing:8) {
            HStack {
                if monitor.testing {
                    Button(monitor.finishing ? "Cancel wait" : "Stop test") { monitor.finish() }
                    if !monitor.points.isEmpty && !monitor.finishing {
                        Button("Check room noise") { monitor.sampleRoom() }
                            .disabled(monitor.room?.done == false)
                    }
                } else if !active {
                    if options.engine != "Service only" {
                        Button("Meter only") { monitor.start(options) }
                    }
                    Button("Test with words") { monitor.start(options,listener:remote) }.buttonStyle(.borderedProminent)
                    if !monitor.route.isEmpty || !monitor.points.isEmpty {
                        Button("Clear") { monitor.stop() }
                    }
                } else { Text("Live dictation").bold() }
                Spacer()
                if let point = monitor.points.last {
                    Text(point.speech ? "Speech" : "Quiet").bold().frame(width:55)
                    Text(String(format:"%.0f dBFS",GateReading.db(point.level))).monospacedDigit().frame(width:73)
                }
            }.lineLimit(1).frame(height:28).disabled(options.problem != nil && !monitor.testing)
            if !active && !monitor.testing {
                Text((options.engine == "Service only" ? "" : "Meter only stays local. ") + "Test with words sends up to one minute of mic audio to \(remote ? "Rocket Fish" : "This Mac") for transcription. No history or insertion.").font(.caption)
            }
            if options.engine != "Service only" {
                timeline
                HStack {
                    Text("WebRTC").bold()
                    Text(options.engine == "Silero" ? "Off" : String(format:"%.0f dBFS gate",GateReading.db(monitor.points.last?.threshold ?? 0)))
                    Spacer()
                    Text("Silero").bold()
                    Text(options.engine == "WebRTC" ? "Off" : String(format:"%.0f%% speech",100*max(0,monitor.points.last?.probability ?? 0)))
                }.font(.caption).monospacedDigit().lineLimit(1).frame(height:17)
                Text("Input peaks · WebRTC level · Silero probability · timed words (≈ estimated)").font(.caption)
                if !monitor.route.isEmpty {
                    HStack {
                        Text(String(format:"%.1f – %.1f s",Double(end)/16000-6,Double(end)/16000)).frame(width:98).monospacedDigit()
                        Slider(value:SwiftUI.Binding(get:{ max(0,Double(monitor.latest)/16000-6-monitor.rewind) },
                            set:{ monitor.rewind = max(0,Double(monitor.latest)/16000-6-$0) }),
                            in:0...max(0.01,Double(monitor.latest)/16000-6)).disabled(monitor.latest <= 96000)
                        Button("Latest") { monitor.rewind = 0 }
                    }.frame(height:24)
                }
            }
            if !monitor.route.isEmpty {
                Text("Heard by " + monitor.route).font(.caption.bold())
                ScrollViewReader { scroll in
                    ScrollView {
                        Text(monitor.words.isEmpty ? "Try a sentence, pause, then speak softly." : monitor.words)
                            .foregroundStyle(monitor.words.isEmpty ? Color.secondary : Color.primary)
                            .frame(maxWidth:.infinity,alignment:.leading).textSelection(.enabled).id("words")
                    }.frame(height:65).onChange(of:monitor.words) { scroll.scrollTo("words",anchor:.bottom) }
                }
            }
            Text(monitor.status).font(.caption).textSelection(.enabled).lineLimit(2).frame(height:32,alignment:.topLeading).help(monitor.status)
            if let room = monitor.room {
                Text(room.advice).font(.callout).foregroundStyle(.tint).lineLimit(3)
                    .frame(height:54,alignment:.topLeading).help(room.advice)
            }
        }
    }
}

struct SpeechDetectionSettings: View {
    @ObservedObject var prefs: Preferences
    @State private var options = GateOptions.saved
    @State private var showFiles = false
    @State private var runningOptions = GateOptions.saved
    private func slider(_ name:String,_ value:SwiftUI.Binding<Double>,_ range:ClosedRange<Double>,_ step:Double) -> some View {
        HStack {
            Text(name).frame(width:125,alignment:.leading)
            Slider(value:value,in:range,step:step).labelsHidden().accessibilityLabel(name)
            Text(String(format:"%.3g",value.wrappedValue)).monospacedDigit().frame(width:48)
        }
    }
    private func file(_ title:String,_ value:SwiftUI.Binding<String>) -> some View {
        HStack {
            Button(title) {
                let panel = NSOpenPanel()
                panel.message = title
                if panel.runModal() == .OK, let url = panel.url { value.wrappedValue = url.path }
            }
            Text(value.wrappedValue.isEmpty ? "Included with KKS" : value.wrappedValue)
                .lineLimit(1).truncationMode(.middle).font(.caption).help(value.wrappedValue)
        }
    }
    var body: some View {
        VStack(alignment:.leading,spacing:10) {
            Text(options.engine == "Service only" ? "The listener handles speech detection. Select a local detector to see the meter." : "Local voice activity detection (VAD) runs before the selected listener’s own detector.").font(.caption)
            Picker("Detector",selection:$options.engine) {
                ForEach(["Service only","WebRTC","Silero","Both"],id:\.self) { Text($0) }
            }.pickerStyle(.segmented).labelsHidden()
            if options.engine == "Both" {
                Picker("Accept speech",selection:SwiftUI.Binding(
                    get:{ options.requireBoth ?? false },set:{ options.requireBoth = $0 })) {
                    Text("Either hears it").tag(false)
                    Text("Both agree").tag(true)
                }.pickerStyle(.segmented)
            }
            if let issue = options.problem { Text(issue + " Previous settings remain active.").foregroundStyle(.orange) }
            SpeechMeter(monitor:prefs.gate,options:prefs.active ? runningOptions : options,remote:prefs.remote,active:prefs.active)
            if prefs.active { Text("The meter follows the current take. Changes below apply next time.").font(.caption) }
            DisclosureGroup("How to compare the detectors") {
                VStack(alignment:.leading,spacing:6) {
                    Text("WebRTC checks short frames of sound and compares the level to the room noise. Silero uses a local model to estimate the probability of speech. Teal bars mark speech. The orange line is the threshold for that detector.")
                    Text("In Both mode the detectors hear the same audio. Accepting either decision can preserve soft words. Requiring agreement filters more noise and may clip soft starts. One combined audio stream goes to the listener in a word test. Only the listener recognises words.")
                    Text("First choose Meter only, tap Check room noise and stay quiet for four seconds. Then try Test with words. Say a short phrase twice, once softly. Compare the first and last words. A draft can change until Stop test finishes.")
                    Text("If an opening word goes missing, try Either or increase the lead-in. If endings vanish, increase the tail. If words appear in silence, compare the teal bars and check that muting is enabled. The listener can still make a transcription error.")
                }.font(.callout).frame(maxWidth:.infinity,alignment:.leading).padding(.vertical,5)
            }
            if options.engine != "Service only" {
                if options.engine != "Silero" {
                    Text("WebRTC").font(.headline)
                    Picker("Sensitivity",selection:$options.mode) {
                        Text("Quality").tag(0)
                        Text("Low bitrate").tag(1)
                        Text("Aggressive").tag(2)
                        Text("Very aggressive").tag(3)
                    }
                    slider("Noise margin", $options.margin,1...8,0.1)
                    DisclosureGroup("Noise adaptation and sensitivity") {
                        slider("Floor follow", $options.follow,0.005...0.5,0.005)
                        slider("Floor rise", $options.rise,1...1.2,0.005)
                        Text("Start with Quality. Higher modes reject more noise and can miss soft words. Margin multiplies the noise floor. Raise follow to adapt faster to changing noise. Raise floor rise to reject steady sounds that resemble speech.").font(.caption)
                    }
                }
                if options.engine != "WebRTC" {
                    Text("Silero").font(.headline)
                    slider("Speech onset", $options.on,0.02...1,0.01)
                    slider("Release", $options.off,0...0.98,0.01)
                    Stepper("Hold through \(options.hang) quiet windows · \(max(1,options.hang)*32) ms",value:$options.hang,in:1...30)
                    DisclosureGroup("Thresholds and model files",isExpanded:$showFiles) {
                        Text("Onset starts speech. A lower release threshold keeps it open across brief dips. Hold delays closing for consecutive quiet windows. Raise onset if noise triggers speech. Lower release or increase hold if speech breaks up.").font(.caption)
                        file("Silero v5.1 (.onnx)",$options.model)
                        file("Trusted ONNX Runtime (.dylib)",$options.library)
                        if !options.model.isEmpty || !options.library.isEmpty {
                            Button("Use bundled files") {
                                options.model = ""
                                options.library = ""
                            }
                        }
                    }
                }
                Divider()
                Toggle("Mute non-speech before transcription",isOn:$options.suppress)
                if options.suppress {
                    Stepper("Keep \(options.before) ms before speech",value:$options.before,in:0...600,step:20)
                    Stepper("Keep \(options.after) ms after speech",value:$options.after,in:0...1500,step:20)
                    Text("The lead-in adds latency. Original recovery audio stays intact.").font(.caption)
                }
                Text("Tuning restarts the local meter and stops word tests. Changes to dictation apply on the next start.").font(.caption)
            }
            Divider()
            Text("Live cleanup").bold()
            Stepper("Finish a thought after \(options.pause) ms of quiet",value:$options.pause,in:300...2500,step:100)
            Stepper("Suggest a paragraph after \(options.paragraph) ms",value:$options.paragraph,in:500...6000,step:100)
            Stepper("Reconsider up to \(options.overlap) previous sentences",value:$options.overlap,in:0...5)
            Text("As I speak can revise recent sentences together when you correct yourself. It leaves typed edits and earlier paragraphs alone.").font(.caption)
            Button("Reset tuning") { options = GateOptions() }
        }
        .onChange(of:prefs.active) { if prefs.active { runningOptions = GateOptions.saved } }
        .onChange(of:options) {
            if options.paragraph < options.pause { options.paragraph = options.pause }
            if options.problem == nil { options.save() }
            if options.problem != nil { showFiles = true }
            if prefs.active { return }
            if options.engine == "Service only" || options.problem != nil || !prefs.gate.testing { prefs.gate.stop() }
            else { prefs.gate.change(options) }
        }
    }
}

struct ServiceActivity: Decodable {
    struct State: Decodable { let speaking:Bool }
    let end:Int
    let data:State
}
