import AppKit
import AVFoundation

@MainActor
final class VoicePanel {
    let panel = WorkspacePanel("voice", "Voice timeline", "waveform",
                                      NSSize(width: 466, height: 424), 3)
    private let names = NSPopUpButton()
    private let nameRow = NSStackView()
    private let sources = NSPopUpButton()
    private let display = CopyingTextView()
    private let info = caption("")
    private let ruler = ClipScale()
    private let fromTime = caption("")
    private let toTime = caption("")
    private let from = NSStepper()
    private let to = NSStepper()
    private let mode = NSSegmentedControl(labels: ["Words", "Speakers", "Signals", "Timing"],
                                          trackingMode: .selectOne, target: nil, action: nil)
    private var history: VoiceHistory?
    private var latest = true
    private var selection = 0..<0
    private var player: AVAudioPlayer?
    private var playingFrom: Int?
    private var play: ActionButton!
    private var read: ActionButton!
    private var copy: ActionButton!
    private var dismiss: ActionButton!
    private var remove: ActionButton!
    private var draft: ActionButton!
    private var open: ActionButton!
    var send: ((VoiceClip, Bool) -> Void)?
    var copyText: ((String) -> Void)?
    private var takes: [(Date, VoiceHistory)] = []
    private var timer: Task<Void, Never>?
    private var lastRefresh = ContinuousClock.now

    init() {
        panel.minSize = NSSize(width: 410, height: 312)
        sources.target = self
        sources.action = #selector(choose)
        sources.controlSize = .small
        info.textColor = .secondaryLabelColor
        sources.setContentHuggingPriority(.defaultHigh, for: .horizontal)
        panel.add(row(sources, info))
        mode.selectedSegment = 0
        mode.target = self
        mode.action = #selector(refresh)
        panel.add(mode)
        names.controlSize = .small
        nameRow.orientation = .horizontal
        nameRow.addArrangedSubview(names)
        nameRow.addArrangedSubview(ActionButton("Name & remember…") { [weak self] in self?.nameVoice() })
        nameRow.addArrangedSubview(ActionButton("Remember clip…") { [weak self] in self?.rememberVoice() })
        nameRow.isHidden = true
        panel.add(nameRow)
        panel.add(textPane(display))
        ruler.setRange = { [weak self] span in
            guard let self else { return }
            stopPlayback()
            latest = false
            selection = span
            refresh()
        }
        panel.add(ruler)
        for label in [fromTime, toTime] {
            label.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium)
            label.textColor = .labelColor
            label.widthAnchor.constraint(equalToConstant: 58).isActive = true
        }
        for bar in [from, to] {
            bar.controlSize = .small
            bar.isContinuous = true
            bar.target = self
            bar.action = #selector(scrub(_:))
            bar.toolTip = bar === from ? "Clip start" : "Clip end"
            bar.valueWraps = false
            bar.increment = 1600
            bar.setAccessibilityLabel(bar.toolTip)
        }
        dismiss = ActionButton("Dismiss emotion estimates for this take", "face.dashed") { [weak self] in
            self?.history?.dismissEmotion()
            self?.refresh()
        }
        draft = ActionButton("Copy live draft") { [weak self] in self?.copyPending() }
        panel.add(row(fromTime, from, toTime, to, caption(""), draft, dismiss, ActionButton("Last 30s") { [weak self] in
            self?.latest = true
            self?.refresh()
        }))
        play = ActionButton("Play original", "waveform") { [weak self] in self?.listen() }
        read = ActionButton("Read aloud") { [weak self] in self?.transfer(true) }
        copy = ActionButton("Copy") { [weak self] in self?.copyWords() }
        open = ActionButton("Open in Reader") { [weak self] in self?.transfer(false) }
        remove = ActionButton("Forget this take", "trash") { [weak self] in self?.forget() }
        panel.add(row(play, copy, read, open, remove))
        panel.dismissed = { [weak self] in self?.stopPlayback(); self?.display.string = ""; self?.sources.removeAllItems() }
    }

    func add(_ take: VoiceHistory) {
        takes.insert((Date(), take), at: 0)
        // Retain at most two rolling sessions, each individually expiring.
        if take.rolling && !take.restored {
            var count = 0
            takes.removeAll { pair in
                if pair.1.rolling && !pair.1.restored { count += 1 }
                return count > 2 && pair.1.rolling && !pair.1.restored
            }
        }
        takes = Array(takes.prefix(12))
        history = take
        latest = !take.restored
        selection = take.first..<take.end
        stopPlayback()
        prune()
    }

    func forgetAll() {
        takes.removeAll()
        prune()
    }

    private func forget() {
        takes.removeAll { $0.1 === history }
        prune()
    }

    func prune() {
        timer?.cancel()
        for (_, take) in takes { take.expire() }
        takes.removeAll { date, take in
            let age = -date.timeIntervalSinceNow
            return age < 0 || (age >= Double(take.seconds) && take.first == take.end)
        }
        if !takes.contains(where: { $0.1 === history }) {
            history = takes.first?.1
            latest = true
            stopPlayback()
        }
        if panel.isVisible { reload() } else { sources.removeAllItems() }
        guard !takes.isEmpty else { return }
        // Discard expired audio even when the panel is closed and input stopped.
        let delay = panel.isVisible ? 1.0 : takes.map { date, value in
            max(1, Double(value.seconds) + date.timeIntervalSinceNow)
        }.min() ?? 1
        timer = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(delay)) } catch { return }
            self?.prune()
        }
    }

    func changed(_ take: VoiceHistory, force: Bool = false) {
        guard panel.isVisible, take === history,
              force || lastRefresh.duration(to: .now) >= .milliseconds(300) else { return }
        refresh()
    }

    func show() {
        prune()
        panel.show()
        prune()
    }

    func reload() {
        if sources.numberOfItems != takes.count || sources.selectedItem?.representedObject as? VoiceHistory !== history {
            sources.removeAllItems()
            for (date, value) in takes {
                let title = date.formatted(date: .omitted, time: .standard) + (value.restored ? " • Reader" : value.system ? " • Mac playback" : value.rolling ? " • Mic" : " • Dictation")
                let entry = NSMenuItem(title: title, action: nil, keyEquivalent: "")
                entry.representedObject = value
                sources.menu?.addItem(entry)
                if value === history { sources.select(entry) }
            }
        }
        refresh()
    }

    @objc private func choose() {
        stopPlayback()
        history = sources.selectedItem?.representedObject as? VoiceHistory
        latest = history?.restored != true
        if let history { selection = history.first..<history.end }
        refresh()
    }

    @objc private func scrub(_ bar: NSStepper) {
        guard let history, history.end > history.first else { return }
        stopPlayback()
        latest = false
        let low = history.first, high = history.end
        if bar === from {
            let a = min(high - 1, max(low, bar.integerValue))
            selection = a..<min(high, min(a + VoiceHistory.clipLimit, max(a + 1, selection.upperBound)))
        } else {
            let b = max(low + 1, min(high, bar.integerValue))
            selection = max(low, max(b - VoiceHistory.clipLimit, min(b - 1, selection.lowerBound)))..<b
        }
        refresh()
    }

    private func stamp(_ sample: Int) -> String {
        let t = sample / 1600
        return String(format: "%02d:%02d.%d", t / 600, t / 10 % 60, t % 10)
    }

    @objc private func refresh() {
        lastRefresh = .now
        history?.expire()
        let low = history?.first ?? 0, high = history?.end ?? 0
        if let playingFrom, playingFrom < low || player?.isPlaying != true { stopPlayback() }
        if latest { selection = max(low, high - 30 * VoiceHistory.rate)..<high }
        for slider in [from, to] {
            slider.minValue = Double(low)
            slider.maxValue = Double(max(low + 1, high))
            slider.integerValue = slider === from ? selection.lowerBound : selection.upperBound
            slider.isEnabled = high > low
        }
        info.stringValue = history?.model ?? "No recent audio"
        info.toolTip = info.stringValue
        let clip = history?.clip(selection, audio: false)
        let words = clip?.raw ?? ""
        play.isEnabled = history?.rolling == true && clip != nil
        copy.isEnabled = !words.isEmpty
        read.isEnabled = !words.isEmpty
        open.isEnabled = !words.isEmpty
        remove.isEnabled = history?.closed == true
        draft.isHidden = history?.pending.isEmpty != false || !latest
        fromTime.stringValue = clip == nil ? (latest ? "Waiting" : "Expired") : stamp(selection.lowerBound)
        toTime.stringValue = clip == nil ? "—" : stamp(selection.upperBound)
        ruler.update(history, selection)
        let marks = clip?.marks ?? []
        dismiss.isHidden = !marks.contains(where: \.inferred)
        nameRow.isHidden = mode.selectedSegment != 1
        if !nameRow.isHidden {
            let selected = names.selectedItem?.representedObject as? String
            names.removeAllItems()
            var present = Set<String>()
            let tracks = marks.filter { $0.voiceKey != nil }.sorted { $0.label.contains(" · Voice ") && !$1.label.contains(" · Voice ") }
            for mark in tracks {
                guard let key = mark.voiceKey, present.insert(key).inserted else { continue }
                let entry = NSMenuItem(title:history?.title(mark) ?? mark.label, action:nil,keyEquivalent:"")
                entry.representedObject = key
                names.menu?.addItem(entry)
                if selected == key { names.select(entry) }
            }
            if present.isEmpty { names.addItem(withTitle:"No voice tracks here") }
            names.isEnabled = !present.isEmpty
            (nameRow.arrangedSubviews[1] as? NSButton)?.isEnabled = !present.isEmpty
        }
        var value = words
        if mode.selectedSegment == 0 {
            if latest, let draft = history?.pending, !draft.isEmpty {
                value += (value.isEmpty ? "" : "\n\n") + draft + " …"
            }
            if value.isEmpty && clip != nil { value = "No settled words in this interval" }
        } else {
            value = marks.filter { mark in
                switch mode.selectedSegment {
                case 1: return ["speakers", "turns", "voice_tracks", "recognition"].contains(mark.channel)
                case 3: return ["words", "timing", "pitch"].contains(mark.channel)
                default: return !["words", "timing", "pitch", "speakers"].contains(mark.channel)
                }
            }.map { "\(stamp($0.start))–\(stamp($0.end))   \($0.channel)   \(history?.title($0) ?? $0.label)" }.joined(separator: "\n")
            if value.isEmpty { value = "No measurements in this interval" }
        }
        if display.string != value {
            display.string = value
            if latest { display.scrollToEndOfDocument(nil) }
        }
    }

    private func nameVoice() {
        guard let key = names.selectedItem?.representedObject as? String, let history else { return }
        let alert = NSAlert()
        let canRemember = history.reference(key) != nil
        alert.messageText = "Who is " + (names.selectedItem?.title ?? "this voice") + "?"
        alert.informativeText = canRemember
            ? "Name & remember saves 2–3 seconds from this voice on this Mac for future local matching. Use it with the speaker’s agreement. Name only labels this recording."
            : "You can label this recording. Remembering needs two seconds of continuous speech from one voice with available audio."
        let name = NSTextField(frame:NSRect(x:0,y:0,width:260,height:24))
        name.placeholderString = "Name"
        name.stringValue = history.alias(key)
        alert.accessoryView = name
        alert.window.initialFirstResponder = name
        if canRemember { alert.addButton(withTitle:"Name & remember") }
        alert.addButton(withTitle:"Name only")
        alert.addButton(withTitle:"Cancel")
        let response = alert.runModal()
        guard response == .alertFirstButtonReturn || (canRemember && response == .alertSecondButtonReturn) else { return }
        let label = String(name.stringValue.trimmingCharacters(in:.whitespacesAndNewlines).prefix(64))
        if canRemember && response == .alertFirstButtonReturn {
            do {
                guard let clip = history.reference(key) else { throw VoiceLibrary.Issue("Voice audio expired.") }
                try VoiceLibrary.save(clip,name:label)
            } catch { NSAlert(error:error).runModal() }
        }
        history.name(key,as:label)
        refresh()
    }

    private func rememberVoice() {
        guard let history, history.rolling, (32000...48000).contains(selection.count) else {
            let alert = NSAlert()
            alert.messageText = "Select 2–3 seconds of one voice from audio in the timeline."
            alert.informativeText = "Use the two time controls to trim the clip, then play it back to check."
            alert.runModal()
            return
        }
        let span = selection
        let alert = NSAlert()
        alert.messageText = "Remember this voice on this Mac?"
        alert.informativeText = "Only if the speaker agrees. This saves the selected audio and name for matching by the local listener on future takes. Remove it in Speakers settings."
        let name = NSTextField(frame:NSRect(x:0,y:0,width:260,height:24))
        name.placeholderString = "Speaker’s name"
        alert.accessoryView = name
        alert.window.initialFirstResponder = name
        alert.addButton(withTitle:"Yes, with permission")
        alert.addButton(withTitle:"Cancel")
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        history.expire()
        do {
            guard let clip = history.clip(span) else { throw VoiceLibrary.Issue("Clip expired.") }
            try VoiceLibrary.save(clip,name:name.stringValue)
            info.stringValue = "Saved for local matching"
        } catch { NSAlert(error:error).runModal() }
    }

    private func stopPlayback() { player?.stop(); player = nil; playingFrom = nil }

    private func listen() {
        if player?.isPlaying == true { stopPlayback(); return }
        guard let clip = history?.clip(selection), !clip.samples.isEmpty else { refresh(); return }
        latest = false
        do {
            playingFrom = clip.start
            player = try AVAudioPlayer(data: clip.wave)
            if player?.play() != true { info.stringValue = "Output unavailable" }
        } catch { info.stringValue = error.localizedDescription }
    }

    private func copyPending() {
        history?.expire()
        if let pending = history?.pending, !pending.isEmpty { copyText?(pending) }
        else { refresh() }
    }

    private func copyWords() {
        guard let clip = history?.clip(selection, audio: false), !clip.raw.isEmpty else { refresh(); return }
        copyText?(clip.raw)
    }

    private func transfer(_ aloud: Bool) {
        guard let clip = history?.clip(selection), !clip.raw.isEmpty else {
            info.stringValue = "Choose settled words"
            return
        }
        stopPlayback()
        send?(clip, aloud)
    }
}


/// Drag the ends to trim. Click elsewhere to centre the same duration,
/// or drag the interval as a unit. Steppers give precise keyboard adjustment.
@MainActor
final class ClipScale: NSView {
    private weak var take: VoiceHistory?
    private var selection = 0..<0
    private var drag: (edge: Int, sample: Int, range: Range<Int>)?
    var setRange: ((Range<Int>) -> Void)?
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: 44) }
    private var width: CGFloat { max(1, bounds.width - 10) }
    private func x(_ index: Int) -> CGFloat {
        guard let take else { return 5 }
        return 5 + width * CGFloat(max(0, index - take.first)) / CGFloat(max(1, take.end - take.first))
    }
    private func position(_ event: NSEvent) -> Int {
        guard let take else { return 0 }
        let point = convert(event.locationInWindow, from: nil).x
        let fraction = max(0, min(1, (point - 5) / width))
        return take.first + Int(fraction * CGFloat(take.end - take.first))
    }
    func update(_ next: VoiceHistory?, _ span: Range<Int>) {
        take = next
        selection = span
        needsDisplay = true
        toolTip = "Drag the edges to trim or the middle to move. Click to jump."
    }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func draw(_ dirtyRect: NSRect) {
        guard let take, take.end > take.first else { return }
        let left = x(selection.lowerBound), right = x(selection.upperBound)
        let active = selection.lowerBound >= take.first && selection.upperBound <= take.end
        if active {
            NSColor.systemTeal.withAlphaComponent(0.16).setFill()
            NSRect(x: left, y: 1, width: right - left, height: bounds.height - 2).fill()
        }
        let peaks = take.envelope(columns: Int(width / 3))
        for (i, peak) in peaks.enumerated() {
            let p = CGFloat(i) * 3 + 5
            let h = max(2, (bounds.height - 8) * sqrt(CGFloat(peak) / 32768))
            (active && p >= left && p <= right ? NSColor.systemTeal : .secondaryLabelColor).setFill()
            NSRect(x: p, y: bounds.midY - h / 2, width: 2, height: h).fill()
        }
        if active {
            NSColor.systemTeal.setFill()
            for p in [left, right] {
                NSBezierPath(roundedRect: NSRect(x: p-2, y: 1, width: 4, height: bounds.height-2),
                             xRadius: 2, yRadius: 2).fill()
            }
        }
    }
    override func mouseDown(with event: NSEvent) {
        guard let take, take.end > take.first else { return }
        let at = position(event)
        let a = x(selection.lowerBound), b = x(selection.upperBound), p = x(at)
        let edge = min(abs(p-a), abs(p-b)) <= 7 && b-a > 15 ? (p < (a+b)/2 ? -1 : 1) : 0
        let anchor = p < a || p > b ? selection.lowerBound + selection.count/2 : at
        drag = (edge, anchor, selection)
        mouseDragged(with: event)
    }
    override func mouseDragged(with event: NSEvent) {
        guard let take, let drag, take.end > take.first else { return }
        let low = take.first, high = take.end, at = position(event)
        let limit = VoiceHistory.clipLimit
        let span = drag.range
        if drag.edge < 0 && span.upperBound > low {
            let b = min(high, span.upperBound)
            setRange?(min(b-1, max(b-limit, at))..<b)
        } else if drag.edge > 0 && span.lowerBound >= low {
            let a = min(high-1, span.lowerBound)
            setRange?(a..<max(a+1, min(a+limit, at)))
        } else {
            let length = min(high-low, max(1, span.count))
            let start = max(low, min(high-length, span.lowerBound + at - drag.sample))
            setRange?(start..<start+length)
        }
    }
    override func mouseUp(with event: NSEvent) { drag = nil }
}
