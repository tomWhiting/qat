import AppKit
import AVKit

private final class NoteList: NSView {
    override var isFlipped: Bool { true }
}

@MainActor
final class Workspace: NSObject, NSTableViewDataSource, NSTableViewDelegate, NSSearchFieldDelegate {
    let contexts: Contexts
    let reader = ShelfReader()
    var inspectClip: ((VoiceClip) -> Void)?
    private lazy var inspect = ActionButton("Open voice timeline", "timeline.selection") { [weak self] in
        guard let self, let clip = item?.voice else { return }
        inspectClip?(clip)
    }
    private var recordingPlayer: AVAudioPlayer?
    private lazy var recorded = ActionButton("Play captured audio", "waveform") { [weak self] in self?.originalAudio() }

    func openVoice(_ clip: VoiceClip, read: Bool) {
        var value = Material(clip.raw, from: "Voice · \(clip.start / 16000)s–\(clip.end / 16000)s")
        value.voice = clip
        contexts.add(value)
        open(value.id)
        if read { togglePlayback() }
    }

    private func originalAudio() {
        if recordingPlayer?.isPlaying == true { stop(); return }
        guard let voice = item?.voice, !voice.samples.isEmpty else { return }
        stop()
        do {
            recordingPlayer = try AVAudioPlayer(data: voice.wave)
            if recordingPlayer?.play() != true { issue("Output unavailable") }
        } catch { issue(error.localizedDescription) }
    }
    private let history = WorkspacePanel("history", "History", "clock", NSSize(width: 306, height: 462), 1)
    private let page = WorkspacePanel("reader", "Reader", "text.book.closed", NSSize(width: 415, height: 440), 2)
    private let notes = WorkspacePanel("notes", "Notes & links", "link", NSSize(width: 360, height: 270), 4)
    private let search = NSSearchField()
    private let table = NSTableView()
    private let content = CopyingTextView()
    private var document = ReaderMarkdown.style("")
    private let spoken = CopyingTextView()
    private lazy var transcript = textPane(spoken)
    private let versions = NSSegmentedControl(labels: ["Original", "Spoken", "Both"], trackingMode: .selectOne, target: nil, action: nil)
    private let divider = NSBox()
    private let feedback = NSTextField(wrappingLabelWithString: "")
    private struct SpokenLine {
        let start: Int
        let text: String
        let sources: [NSRange]
        var range: NSRange { NSRange(location: start, length: text.utf16.count) }
    }
    private var spokenLines = [SpokenLine]()
    private var scriptMode = ReadingMode.direct
    private var condensed: Bool { scriptMode == .summary || scriptMode == .points }
    private var inspecting = false
    private var playing: ReadPosition?
    private var spokenMark: NSRange?
    private var spokenSentence: NSRange?
    private let source = caption("Select text or read a copy")
    var selectionSource: @MainActor () -> (String, String)? = Target.selection
    var copySource: @MainActor () -> SelectionCopy? = SelectionCopy.foreground
    private var selectionTask: Task<Void, Never>?
    private let wording = NSPopUpButton()
    private var readingPassage: Passage?
    private var defaultMode = "direct"
    private var modeForNextItem: ReadingMode?
    var clipboardSource: @MainActor () -> (text: String, protected: Bool)? = {
        let board = NSPasteboard.general
        let version = board.changeCount
        guard let text = board.string(forType: .string) else { return nil }
        let protected = ClipboardPolicy.protectedCopy(board)
        return version == board.changeCount ? (text, protected) : nil
    }
    private let info = caption("")
    private let scope = caption("Whole item")
    private let comment = NSTextField()
    private let details = NSStackView()
    private let gallery = NSImageView()
    private let movie = AVPlayerView()
    private var paper: NSScrollView!
    private var play: ActionButton!
    private var pin: ActionButton!
    private var link: ActionButton!
    private typealias Row = (name: String, detail: String, id: UUID?, file: MessageFile?)
    private var rows: [Row] = []
    private var filtering: Task<[Row], Never>?
    private var filterID = UUID()
    private var current: UUID?
    private var visibleID: UUID?
    private var marked = [NSRange]()
    private var reference: Passage?
    private var editingID: UUID?
    private var pending: UUID?
    private var trail = [UUID]()
    private var changing = false
    private var follow = true
    private var services: [LiminalWidget] = []
    private var captureJob: Process?
    private var lastPanels: [WorkspacePanel] = []
    var report: ((String) -> Void)?
    var trackingChanged: ((Bool) -> Void)?
    var draft: (() -> String?)?
    private var item: Material? { current.flatMap(contexts.find) }
    private var panels: [WorkspacePanel] { [history, page, notes] + services.map(\.panel) }

    init(contexts: Contexts = Contexts()) {
        self.contexts = contexts
        super.init()
        makeHistory()
        makePage()
        makeNotes()
        contexts.update = { [weak self] in self?.refresh() }
        contexts.problem = { [weak self] reason in self?.issue(reason) }
        reader.line = { [weak self] in self?.appendSpoken($0, sources: $1) }
        reader.position = { [weak self] position, range in self?.progress(position, range) }
        reader.notice = { [weak self] text in
            self?.feedback.stringValue = text
            self?.feedback.toolTip = text
            self?.feedback.isHidden = text.isEmpty
        }
        reader.ended = { [weak self] error in
            self?.resetPlayer()
            if let error { self?.readerMessage(error) }
        }
        contexts.load()
        reloadWidgets()
    }

    private func issue(_ text: String) {
        info.stringValue = text
        info.toolTip = text
        report?(text)
    }

    private func readerMessage(_ text: String) {
        feedback.stringValue = text
        feedback.toolTip = text
        feedback.isHidden = false
        page.show()
    }

    private func makeHistory() {
        search.placeholderString = "Find text, #tag or comment"
        search.delegate = self
        search.sendsSearchStringImmediately = true
        history.add(search)
        let column = NSTableColumn(identifier: .init("entry"))
        column.resizingMask = .autoresizingMask
        table.addTableColumn(column)
        table.headerView = nil
        table.columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
        table.backgroundColor = .clear
        table.rowHeight = 43
        table.intercellSpacing = NSSize(width: 0, height: 3)
        table.dataSource = self
        table.delegate = self
        table.target = self
        table.action = #selector(pick)
        let scroll = NSScrollView()
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        history.add(scroll)
        history.add(row(info,
            ActionButton("Capture selected text", "selection.pin.in.out") { [weak self] in self?.selection(read: false) },
            ActionButton("Reload KKS history", "arrow.clockwise") { [weak self] in self?.contexts.loadFiles(force: true) }))
    }

    private func makePage() {
        page.minSize = NSSize(width: 360, height: 300)
        pin = ActionButton("Keep") { [weak self] in
            guard let self, let item else { return }
            contexts.save([item])
        }
        pin.setContentHuggingPriority(.required, for: .horizontal)
        let tools = row(ActionButton("History", "clock") { [weak self] in self?.showHistory() },
                     ActionButton("Back", "chevron.left") { [weak self] in self?.back() },
                     source, inspect, recorded, pin, ActionButton("Remove item", "trash") { [weak self] in self?.remove() })
        page.add(tools)
        recorded.isHidden = true
        inspect.isHidden = true
        versions.controlSize = .small
        versions.selectedSegment = 0
        versions.setEnabled(false, forSegment: 1)
        versions.setEnabled(false, forSegment: 2)
        versions.target = self
        versions.action = #selector(changeVersion)
        wording.addItems(withTitles: ReadingMode.allCases.map(\.title))
        wording.controlSize = .small
        wording.target = self
        wording.action = #selector(changeWording)
        wording.toolTip = "Claude receives the selected passage or document. Changes apply to this item only."
        wording.setContentHuggingPriority(.required, for: .horizontal)
        wording.selectItem(at: ReadingMode.preferred.index)
        page.add(row(versions, caption(""), wording))
        let selectionButton = ActionButton("Read selection") { [weak self] in self?.selection(read: true) }
        let clipboardButton = ActionButton("Read clipboard") { [weak self] in self?.readClipboard() }
        let inputs = row(selectionButton, clipboardButton)
        inputs.distribution = .fillEqually
        page.add(inputs)
        let more = ActionButton("Reader tools", "ellipsis") { [weak tools, weak inputs] in
            tools?.isHidden.toggle()
            inputs?.isHidden = tools?.isHidden ?? false
        }
        page.toolbarButton(more)
        page.arrange = { [weak tools, weak inputs, weak more] sheet in
            tools?.isHidden = sheet
            inputs?.isHidden = sheet
            more?.isHidden = !sheet
        }
        feedback.font = .systemFont(ofSize: 12)
        feedback.textColor = .secondaryLabelColor
        feedback.maximumNumberOfLines = 4
        feedback.isHidden = true
        page.add(feedback)
        content.listenAtCharacter = { [weak self] index in self?.listen(at: index, spoken: false) }
        spoken.listenAtCharacter = { [weak self] index in self?.listen(at: index, spoken: true) }
        spoken.clickedCharacter = { [weak self] index in self?.inspectSource(at: index, reveal: true) }
        NotificationCenter.default.addObserver(self, selector: #selector(spokenSelection),
            name: NSTextView.didChangeSelectionNotification, object: spoken)
        paper = textPane(content)
        content.isRichText = true
        content.allowsUndo = false
        content.font = .systemFont(ofSize: 15)
        page.add(paper)
        divider.boxType = .separator
        divider.isHidden = true
        page.add(divider)
        transcript.isHidden = true
        page.add(transcript)
        let split = paper.heightAnchor.constraint(equalTo: transcript.heightAnchor)
        split.priority = .defaultHigh
        split.isActive = true
        gallery.imageScaling = .scaleProportionallyUpOrDown
        for axis in [NSLayoutConstraint.Orientation.horizontal, .vertical] {
            gallery.setContentCompressionResistancePriority(.defaultLow, for: axis)
            gallery.setContentHuggingPriority(.defaultLow, for: axis)
        }
        gallery.isHidden = true
        page.add(gallery)
        movie.controlsStyle = .inline
        movie.isHidden = true
        page.add(movie)
        page.dismissed = { [weak self] in self?.selectionTask?.cancel(); self?.movie.player?.pause() }
        NotificationCenter.default.addObserver(self, selector: #selector(selected),
            name: NSTextView.didChangeSelectionNotification, object: content)
        NotificationCenter.default.addObserver(self, selector: #selector(scrolled),
            name: NSScrollView.willStartLiveScrollNotification, object: paper)
        NotificationCenter.default.addObserver(self, selector: #selector(scrolled),
            name: NSScrollView.willStartLiveScrollNotification, object: transcript)
        play = ActionButton("Read or pause", "play.fill") { [weak self] in self?.togglePlayback() }
        play.isEnabled = false
        scrub.controlSize = .small
        scrub.isEnabled = false
        scrub.isContinuous = false
        scrub.toolTip = "Seek within generated audio"
        clock.toolTip = "Position / audio generated so far"
        scrub.target = self
        scrub.action = #selector(seek)
        scrub.setContentHuggingPriority(.defaultLow, for: .horizontal)
        scrub.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        clock.widthAnchor.constraint(equalToConstant: 91).isActive = true
        clock.alignment = .center
        let controls = row(
            play,
            ActionButton("Stop", "stop.fill") { [weak self] in self?.halt() },
            ActionButton("Back five seconds", "gobackward.5") { [weak self] in self?.reader.control("back") },
            ActionButton("Forward five seconds", "goforward.5") { [weak self] in self?.reader.control("forward") },
            scrub, clock,
            ActionButton("Follow speech", "scope") { [weak self] in self?.resumeFollow() },
            ActionButton("Copy selection or item", "doc.on.doc") { [weak self] in self?.copyText() },
            ActionButton("Comment, tag or link", "text.bubble") { [weak self] in self?.annotate() })
        clock.font = .monospacedDigitSystemFont(ofSize: 11, weight: .regular)
        page.add(controls)
    }

    private let clock = caption("")
    private let scrub = NSSlider()
    @objc private func seek() {
        reader.control("seek \(scrub.integerValue)")
        resumeFollow()
    }
    private func makeNotes() {
        scope.toolTip = "Select a passage in Reader to attach a note to those words"
        notes.add(scope)
        let scroll = NSScrollView()
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        let holder = NoteList()
        holder.translatesAutoresizingMaskIntoConstraints = false
        scroll.documentView = holder
        details.orientation = .vertical
        details.spacing = 6
        details.alignment = .leading
        details.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(details)
        NSLayoutConstraint.activate([
            holder.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor),
            holder.topAnchor.constraint(equalTo: scroll.contentView.topAnchor),
            holder.leadingAnchor.constraint(equalTo: scroll.contentView.leadingAnchor),
            details.topAnchor.constraint(equalTo: holder.topAnchor),
            details.bottomAnchor.constraint(equalTo: holder.bottomAnchor),
            details.leadingAnchor.constraint(equalTo: holder.leadingAnchor),
            details.trailingAnchor.constraint(equalTo: holder.trailingAnchor)
        ])
        notes.add(scroll)
        comment.placeholderString = "Comment or #tag"
        comment.target = self
        comment.action = #selector(saveNote)
        link = ActionButton("Link to…") { [weak self] in self?.linkMenu() }
        let controls = row(comment, link, ActionButton("Save") { [weak self] in self?.saveNote() })
        notes.add(controls)
    }

    func numberOfRows(in tableView: NSTableView) -> Int { rows.count }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let key = NSUserInterfaceItemIdentifier("contextCell")
        let cell: NSStackView
        if let existing = tableView.makeView(withIdentifier: key, owner: self) as? NSStackView {
            cell = existing
        } else {
            cell = NSStackView(views: [caption("", strong: true), caption("")])
            cell.identifier = key
            cell.orientation = .vertical
            cell.alignment = .leading
            cell.spacing = 2
            for view in cell.arrangedSubviews { view.widthAnchor.constraint(lessThanOrEqualTo: cell.widthAnchor).isActive = true }
        }
        (cell.arrangedSubviews[0] as? NSTextField)?.stringValue = rows[row].name
        (cell.arrangedSubviews[1] as? NSTextField)?.stringValue = rows[row].detail
        return cell
    }

    func controlTextDidChange(_ obj: Notification) { list() }

    private func list() {
        let query = search.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        filtering?.cancel()
        let id = UUID()
        filterID = id
        let recent = contexts.recent, saved = contexts.saved, files = contexts.files
        let job = Task.detached(priority: .userInitiated) {
            if !query.isEmpty { try? await Task.sleep(for: .milliseconds(65)) }
            return Self.matches(query, recent, saved, files)
        }
        filtering = job
        Task { [weak self] in
            let result = await job.value
            guard let self, filterID == id else { return }
            filtering = nil
            rows = result
            table.reloadData()
            info.stringValue = rows.isEmpty ? (query.isEmpty ? "Add a selection to begin" : "No matches") : "\(rows.count) items"
            if let index = rows.firstIndex(where: { $0.id != nil && $0.id == current }) {
                table.selectRowIndexes(IndexSet(integer: index), byExtendingSelection: false)
            }
        }
    }

    nonisolated private static func matches(_ query: String, _ recent: [Material],
                                            _ saved: [Material], _ files: [MessageFile]) -> [Row] {
        var rows: [Row] = []
        func append(_ value: Material, _ status: String) {
            let more = "\(status) · \(value.source)  " + value.tags.joined(separator: " ")
            if !query.isEmpty && !value.text.localizedCaseInsensitiveContains(query)
                && !more.localizedCaseInsensitiveContains(query)
                && !value.annotations.contains(where: { $0.body.localizedCaseInsensitiveContains(query) }) { return }
            rows.append((value.label, more, value.id, nil))
        }
        for entry in recent {
            if Task.isCancelled { return [] }
            append(entry, "Recent")
        }
        for entry in saved {
            if Task.isCancelled { return [] }
            append(entry, "Kept")
        }
        for file in files where query.isEmpty || file.label.localizedCaseInsensitiveContains(query) {
            rows.append((file.label, "KKS · " + URL(fileURLWithPath: file.path).lastPathComponent, nil, file))
        }
        return rows
    }

    @objc private func pick() {
        guard rows.indices.contains(table.clickedRow) else { return }
        let entry = rows[table.clickedRow]
        if let id = entry.id { open(id); return }
        guard let file = entry.file else { return }
        let token = UUID()
        pending = token
        Task {
            do {
                let value = try await Task.detached(priority: .userInitiated) {
                    let data = try Contexts.bounded(URL(fileURLWithPath: file.path), limit: 1_048_576)
                    guard let value = String(data: data, encoding: .utf8) else { throw WorkspaceError("Invalid UTF-8") }
                    return value
                }.value
                guard token == pending else { return }
                accept(value, from: "KKS · " + URL(fileURLWithPath: file.path).lastPathComponent, read: false)
            } catch { if token == pending { issue(error.localizedDescription) } }
        }
    }

    private func refresh() {
        if history.isVisible { list() }
        else if !rows.isEmpty || filtering != nil {
            filterID = UUID()
            filtering?.cancel()
            filtering = nil
            rows = []
            table.reloadData()
        }
        if item?.id != visibleID { render() }
        pin.isEnabled = item != nil && !contexts.saved.contains { $0.id == current }
        pin.title = pin.isEnabled || current == nil ? "Keep" : "Kept"
        if notes.isVisible { showLinks() }
    }

    private func render() {
        changing = true
        defer { changing = false }
        stop()
        clearSpoken()
        feedback.isHidden = true
        if modeForNextItem == nil { wording.selectItem(at: ReadingMode.preferred.index) }
        modeForNextItem = nil
        defaultMode = ReadingMode.preferred.rawValue
        wording.isEnabled = item?.media == nil
        visibleID = item?.id
        current = visibleID
        document = ReaderMarkdown.style(item?.text ?? "")
        content.textStorage?.setAttributedString(document.attributed)
        content.setSelectedRange(NSRange(location: 0, length: 0))
        content.scrollToBeginningOfDocument(nil)
        inspect.isHidden = item?.voice == nil
        recorded.isHidden = item?.voice?.samples.isEmpty != false
        source.stringValue = item?.source ?? "Select some text or open a copy"
        gallery.image = nil
        movie.player?.pause()
        movie.player = nil
        paper.isHidden = false
        gallery.isHidden = true
        movie.isHidden = true
        play.isEnabled = item?.media == nil && item != nil
        if let item, let file = contexts.media(item) {
            if !FileManager.default.fileExists(atPath: file.path) {
                content.string = "Capture unavailable"
            } else if file.pathExtension == "mov" {
                movie.player = AVPlayer(url: file)
                movie.isHidden = false
                paper.isHidden = true
            } else {
                gallery.image = NSImage(contentsOf: file)
                gallery.isHidden = false
                paper.isHidden = true
            }
        }
        if comment.stringValue.isEmpty { resetReference() }
    }

    private func open(_ id: UUID, remembering: Bool = true) {
        selectionTask?.cancel()
        pending = nil
        guard contexts.find(id) != nil else { issue("Item unavailable"); return }
        if remembering, let current, current != id { trail = Array((trail + [current]).suffix(50)) }
        current = id
        refresh()
        page.show()
    }

    private func back() {
        while let id = trail.popLast() {
            if contexts.find(id) != nil { open(id, remembering: false); return }
        }
    }

    private func accept(_ text: String, from origin: String, read: Bool, protected: Bool = false) {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              text.utf8.count <= 1_048_576 else { readerMessage("Select up to 1 MiB of text"); return }
        feedback.isHidden = true
        var entry = Material(text, from: origin)
        if protected || ClipboardPolicy.excludedApp() { entry.manualKeepOnly = true }
        contexts.add(entry)
        open(entry.id)
        if read { togglePlayback() }
    }

    func selection(read: Bool) {
        selectionTask?.cancel()
        if let (text, app) = selectionSource() {
            accept(text, from: app, read: read)
            return
        }
        let hint = read ? "Copy the passage in your app, then choose Read clipboard." :
                          "Copy the passage in your app, then choose Use Clipboard."
        guard AXIsProcessTrusted() else {
            readerMessage("Allow KKS Dictate in Accessibility to read selections, or use Read clipboard.")
            return
        }
        guard let request = copySource() else { readerMessage(hint); return }
        selectionTask = Task { [weak self] in
            let value = await request.capture()
            guard let self, !Task.isCancelled else { return }
            guard let (text, app) = value else { readerMessage(hint); return }
            accept(text, from: app, read: read)
        }
    }

    private func readClipboard(read: Bool = true) {
        selectionTask?.cancel()
        guard let copy = clipboardSource(), !copy.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            readerMessage("Copy some text first.")
            return
        }
        accept(copy.text, from: "Clipboard", read: read, protected: copy.protected)
    }

    private var showingSpoken: Bool { versions.selectedSegment == 1 }
    private var both: Bool { versions.selectedSegment == 2 }

    @objc private func changeVersion() {
        guard item?.media == nil else { versions.selectedSegment = 0; return }
        divider.isHidden = !both
        paper.isHidden = showingSpoken
        transcript.isHidden = !showingSpoken && !both
        if follow { resumeFollow() }
    }

    private func clearSpoken() {
        versions.selectedSegment = 0
        versions.setEnabled(false, forSegment: 1)
        versions.setEnabled(false, forSegment: 2)
        divider.isHidden = true
        inspecting = false
        playing = nil
        clearMark()
        content.clearCitations()
        spokenLines.removeAll()
        spoken.string = ""
        spokenMark = nil
        spokenSentence = nil
        transcript.isHidden = true
        if item?.media == nil { paper.isHidden = false }
    }

    private func appendSpoken(_ text: String, sources: [NSRange]) {
        guard current == reader.reading, let storage = spoken.textStorage else { return }
        let ranges = sources.compactMap(document.display).sorted { $0.location < $1.location }
        if !condensed { content.cite(ranges) }
        let separator = storage.length == 0 ? "" : (scriptMode == .points ? "\n" : " ")
        spokenLines.append(SpokenLine(start: storage.length + separator.utf16.count, text: text, sources: ranges))
        if condensed && spokenLines.count == 1 { mark(ranges) }
        storage.append(NSAttributedString(string: separator + text, attributes: [
            .font: NSFont.systemFont(ofSize: 15), .foregroundColor: NSColor.labelColor
        ]))
        versions.setEnabled(true, forSegment: 1)
        versions.setEnabled(true, forSegment: 2)
    }

    private func listen(at index: Int, spoken inTranscript: Bool) {
        guard reader.loaded == current, let item, item.media == nil,
              ReadingMode.allCases[wording.indexOfSelectedItem] == scriptMode else { return }
        if inTranscript {
            guard let i = spokenLines.lastIndex(where: { $0.start <= index }) else { return }
            let line = spokenLines[i]
            let offset = index - line.start
            guard offset < line.range.length,
                  let at = String.Index(utf16Offset: offset, in: line.text).samePosition(in: line.text.utf8) else { return }
            let byte = line.text.utf8.distance(from: line.text.utf8.startIndex, to: at)
            reader.control("listen \(i) \(byte)")
        } else {
            guard index < content.string.utf16.count else { return }
            let source = document.source(NSRange(location: index, length: 1))
            guard source.length > 0, reader.listenFromSource(source.location) else {
                readerMessage("Outside the passage being read.")
                return
            }
        }
        feedback.isHidden = true
        inspecting = false
        follow = true
    }

    @objc private func spokenSelection() {
        let range = spoken.selectedRange()
        if range.length > 0 { inspectSource(at: range.location, reveal: false) }
    }

    // Inspect a point without seeking, changing the source selection, or
    // letting the next clock tick replace the passage being inspected.
    private func inspectSource(at index: Int, reveal: Bool) {
        guard condensed, !changing, !spokenLines.isEmpty,
              let i = spokenLines.lastIndex(where: { $0.start <= index }) else { return }
        inspecting = true
        follow = false
        if reveal && showingSpoken {
            versions.selectedSegment = 2
            changeVersion()
            page.contentView?.layoutSubtreeIfNeeded()
        }
        let line = spokenLines[i]
        showSpoken(sentence: line.range, word: nil)
        mark(line.sources)
        if let first = marked.first, !showingSpoken { content.scrollRangeToVisible(first) }
    }

    private func highlightSpoken(_ event: ReadPosition?) {
        var sentence: NSRange?, word: NSRange?
        if let event, let i = event.sentence, spokenLines.indices.contains(i) {
            let line = spokenLines[i]
            let start = line.start, text = line.text
            sentence = line.range
            if let offset = event.spokenOffset, let length = event.spokenLength,
               offset >= 0, length > 0, offset <= text.utf8.count, length <= text.utf8.count - offset {
                let lo = text.utf8.index(text.utf8.startIndex, offsetBy: offset)
                let hi = text.utf8.index(lo, offsetBy: length)
                if let a = String.Index(lo, within: text), let b = String.Index(hi, within: text) {
                    let range = NSRange(a..<b, in: text)
                    word = NSRange(location: start + range.location, length: range.length)
                }
            }
        }
        showSpoken(sentence: sentence, word: word)
    }

    private func showSpoken(sentence: NSRange?, word: NSRange?) {
        guard sentence != spokenSentence || word != spokenMark else { return }
        if let old = spokenSentence {
            spoken.layoutManager?.removeTemporaryAttribute(.backgroundColor, forCharacterRange: old)
        }
        spokenSentence = sentence
        spokenMark = word
        if let sentence {
            spoken.layoutManager?.addTemporaryAttribute(.backgroundColor, value: NSColor.systemTeal.withAlphaComponent(0.13), forCharacterRange: sentence)
            if let word {
                spoken.layoutManager?.addTemporaryAttribute(.backgroundColor, value: NSColor.systemTeal.withAlphaComponent(0.45), forCharacterRange: word)
            }
            if follow && (showingSpoken || both) { spoken.scrollRangeToVisible(word ?? sentence) }
        }
    }

    private func passage() -> Passage? {
        guard let item, item.media == nil else { return nil }
        return Passage(document.source(content.selectedRange()), in: item.text)
    }

    private func selectedText() -> String? {
        guard let item else { return nil }
        let selection = content.selectedRange()
        if selection.length == 0 { return item.text }
        let r = document.source(selection)
        guard r.length > 0, Range(r, in: item.text) != nil else { return nil }
        return (item.text as NSString).substring(with: r)
    }

    private func copyText() {
        guard let item else { return }
        if showingSpoken {
            let range = spoken.selectedRange()
            contexts.copy(range.length > 0 ? (spoken.string as NSString).substring(with: range) : spoken.string)
        } else if let media = contexts.media(item) {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.writeObjects([media as NSURL])
        } else if let value = selectedText() { contexts.copy(value) }
    }

    @objc private func selected() {
        guard !changing else { return }
        if content.selectedRange().length > 0 { follow = false }
        if comment.stringValue.isEmpty { resetReference() }
    }
    @objc private func scrolled() { follow = false }
    private func resumeFollow() {
        follow = true
        if inspecting {
            inspecting = false
            highlightSpoken(playing)
            mark(sources(for: playing))
        }
        if showingSpoken || both, let span = spokenMark ?? spokenSentence { spoken.scrollRangeToVisible(span) }
        if !showingSpoken, let first = marked.first { content.scrollRangeToVisible(first) }
    }

    @objc private func changeWording() {
        guard let item else {
            modeForNextItem = ReadingMode.allCases[wording.indexOfSelectedItem]
            return
        }
        guard reader.reading != nil, scriptMode.index != wording.indexOfSelectedItem else { return }
        // Keep the exact input, even if the user selected something else
        // while listening. Different scripts have different audio clocks.
        let target = readingPassage
        let view = versions.selectedSegment
        stop()
        beginReading(item, target, view: view)
    }

    private func togglePlayback() {
        guard let item, item.media == nil else { return }
        if reader.reading != nil { reader.control("pause"); return }
        let target = passage()
        guard content.selectedRange().length == 0 || target != nil else {
            readerMessage("Select at most 8,192 characters for a passage")
            return
        }
        if ReadingMode.preferred.rawValue != defaultMode {
            defaultMode = ReadingMode.preferred.rawValue
            wording.selectItem(at: ReadingMode.preferred.index)
        }
        if reader.loaded == item.id, scriptMode.index == wording.indexOfSelectedItem,
           target == nil || target == readingPassage {
            feedback.isHidden = true
            inspecting = false
            follow = true
            reader.replay()
            return
        }
        beginReading(item, target)
    }

    private func beginReading(_ item: Material, _ target: Passage?, view: Int = 0) {
        do {
            recordingPlayer?.stop()
            let choice = ReadingMode.allCases[wording.indexOfSelectedItem]
            try reader.start(item, passage: target, mode: choice)
            readingPassage = target
            feedback.isHidden = true
            clearSpoken()
            scriptMode = choice
            content.toolTip = "Click to listen from this passage."
            spoken.toolTip = condensed ? "Click to listen. Option-click to inspect sources." : "Click to listen from a word."
            versions.setEnabled(true, forSegment: 1)
            versions.setEnabled(true, forSegment: 2)
            versions.selectedSegment = view
            changeVersion()
            contexts.keepOnRead(item)
            follow = true
            clock.stringValue = "Starting…"
        } catch { readerMessage(error.localizedDescription) }
    }

    private func halt() {
        if reader.reading != nil { reader.control("stop") }
        recordingPlayer?.stop()
        recordingPlayer = nil
    }

    private func stop() { recordingPlayer?.stop(); recordingPlayer = nil; reader.stop(); resetPlayer() }

    private func resetPlayer() {
        if reader.loaded == nil { readingPassage = nil }
        playing = nil
        if !inspecting {
            clearMark()
            highlightSpoken(nil)
        }
        scrub.isEnabled = reader.loaded != nil && scrub.maxValue > 0
        scrub.doubleValue = 0
        clock.stringValue = ""
        play?.image = NSImage(systemSymbolName: "play.fill", accessibilityDescription: "Read")
    }

    private func clearMark() {
        if condensed { content.clearCitations() }
        for range in marked {
            content.layoutManager?.removeTemporaryAttribute(.backgroundColor, forCharacterRange: range)
            content.layoutManager?.removeTemporaryAttribute(.underlineStyle, forCharacterRange: range)
        }
        marked.removeAll()
    }

    private func sources(for position: ReadPosition?) -> [NSRange] {
        guard let i = position?.sentence, spokenLines.indices.contains(i) else { return [] }
        return spokenLines[i].sources
    }

    private func mark(_ spans: [NSRange]) {
        guard spans != marked else { return }
        clearMark()
        if condensed { content.cite(spans) }
        for span in spans {
            content.layoutManager?.addTemporaryAttribute(.underlineStyle,
                value: NSUnderlineStyle.single.rawValue, forCharacterRange: span)
            content.layoutManager?.addTemporaryAttribute(.backgroundColor,
                value: NSColor.systemTeal.withAlphaComponent(0.42), forCharacterRange: span)
        }
        marked = spans
        if follow && !showingSpoken, let first = spans.first { content.scrollRangeToVisible(first) }
    }

    private func progress(_ event: ReadPosition, _ span: NSRange?) {
        guard current == reader.reading else { return }
        playing = event
        if !inspecting { highlightSpoken(event) }
        let time = event.ms / 1000
        if scrub.cell?.isHighlighted != true {
            scrub.isEnabled = event.total > 0
            scrub.maxValue = Double(max(1, event.total))
            scrub.integerValue = event.ms
        }
        let total = event.total / 1000
        clock.stringValue = String(format: "%02d:%02d / %02d:%02d", time / 60, time % 60, total / 60, total % 60)
        play.image = NSImage(systemSymbolName: event.paused ? "play.fill" : "pause.fill",
                             accessibilityDescription: event.paused ? "Resume" : "Pause")
        guard !inspecting else { return }
        if let range = span.flatMap(document.display) {
            mark([range])
        } else {
            mark(sources(for: event))
        }
    }

    private func resetReference() {
        reference = passage()
        editingID = item?.id
        scope.stringValue = reference.map { "“\($0.quote.prefix(90))”" } ?? (item?.label ?? "Open an item first")
    }

    private func annotate() {
        if showingSpoken {
            versions.selectedSegment = 0
            changeVersion()
            readerMessage("Select words in Original to attach a note.")
            return
        }
        if comment.stringValue.isEmpty { resetReference() }
        notes.show()
        showLinks()
    }

    private func showLinks() {
        for v in details.arrangedSubviews { details.removeArrangedSubview(v); v.removeFromSuperview() }
        guard let item else { return }
        func entry(_ label: String, _ activate: @escaping () -> Void) {
            let b = ActionButton(label, nil, activate)
            b.isBordered = false
            b.alignment = .left
            b.lineBreakMode = .byTruncatingTail
            b.toolTip = label
            details.addArrangedSubview(b)
            b.widthAnchor.constraint(equalTo: details.widthAnchor).isActive = true
        }
        for note in item.annotations.reversed() {
            let quote = note.passage.map { "“\($0.quote.prefix(32))”  " } ?? ""
            entry(quote + (note.body.isEmpty ? "Linked passage" : note.body)) { [weak self] in
                self?.jump(item.id, note.passage)
            }
            if let id = note.target {
                entry("↗ " + (contexts.find(id)?.label ?? "Unavailable")) { [weak self] in self?.open(id) }
            }
        }
        for other in contexts.saved {
            for note in other.annotations where note.target == item.id {
                entry("↙ " + other.label) { [weak self] in self?.jump(other.id, note.passage) }
            }
        }
        if details.arrangedSubviews.isEmpty { details.addArrangedSubview(caption("Select a passage, or comment on the whole item.")) }
    }

    private func jump(_ id: UUID, _ passage: Passage?) {
        open(id)
        guard let passage, let item, item.id == id, passage.matches(item.text) else { return }
        guard let visible = document.display(passage.range) else { return }
        content.setSelectedRange(visible)
        content.scrollRangeToVisible(visible)
    }

    private func linkMenu() {
        let menu = NSMenu()
        for target in contexts.recent + contexts.saved where target.id != editingID {
            let entry = menu.addItem(withTitle: String(target.label.prefix(60)), action: #selector(linkTo(_:)), keyEquivalent: "")
            entry.target = self
            entry.representedObject = target.id
        }
        if menu.items.isEmpty { issue("Open another item in History first"); return }
        menu.popUp(positioning: nil, at: NSEvent.mouseLocation, in: nil)
    }

    @objc private func linkTo(_ sender: NSMenuItem) {
        guard let id = sender.representedObject as? UUID else { return }
        save(target: id)
    }
    @objc private func saveNote() { save(target: nil) }

    private func save(target: UUID?) {
        guard let editingID, var record = contexts.find(editingID) else { issue("Source no longer available"); return }
        let body = comment.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !body.isEmpty || target != nil else { return }
        guard body.utf8.count <= 8192, record.annotations.count < 200 else { issue("Note or item limit reached"); return }
        if reference == nil && current == editingID && content.selectedRange().length > 0 {
            issue("Choose a shorter passage for this note")
            return
        }
        if let reference, !reference.matches(record.text) { issue("Passage changed"); return }
        var items = [Material]()
        if let target {
            guard let other = contexts.find(target), target != editingID else { issue("Target unavailable"); return }
            items.append(other)
        }
        record.annotations.append(Annotation(id: UUID(), passage: reference, body: body, target: target))
        items.append(record)
        let typed = comment.stringValue
        contexts.save(items) { [weak self] in
            guard let self, comment.stringValue == typed else { return }
            comment.stringValue = ""
            notes.makeFirstResponder(nil)
            resetReference()
        }
    }

    private func remove() {
        guard let item else { return }
        let menu = NSMenu()
        let action = menu.addItem(withTitle: "Remove this item and its links", action: #selector(confirmRemove(_:)), keyEquivalent: "")
        action.target = self
        action.representedObject = item.id
        menu.popUp(positioning: nil, at: NSEvent.mouseLocation, in: nil)
    }

    @objc private func confirmRemove(_ sender: NSMenuItem) {
        guard let id = sender.representedObject as? UUID, let value = contexts.find(id) else { return }
        contexts.remove(value)
    }

    func toggle() {
        let visible = panels.filter(\.isVisible)
        if !visible.isEmpty {
            lastPanels = visible
            visible.forEach { $0.dismiss() }
        } else {
            contexts.prune()
            let opening = lastPanels.isEmpty ? [history, page] : lastPanels
            opening.forEach { $0.show() }
            if history.isVisible { list(); contexts.loadFiles() }
            if notes.isVisible { showLinks() }
        }
    }

    private func showHistory() {
        contexts.prune()
        history.show()
        list()
        contexts.loadFiles()
    }

    private func capture(video: Bool) {
        guard captureJob == nil, contexts.ready else { issue("Capture unavailable"); return }
        let id = UUID()
        let file = "\(id)." + (video ? "mov" : "png")
        let url = contexts.root.appendingPathComponent(file)
        let job = Process()
        job.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        job.arguments = (video ? ["-i", "-v", "-V120", "-x"] : ["-i", "-x", "-t", "png"]) + [url.path]
        job.standardError = FileHandle.nullDevice
        let visible = panels.filter(\.isVisible)
        visible.forEach { $0.orderOut(nil) }
        job.terminationHandler = { [weak self] job in
            let ok = job.terminationStatus == 0
            Task { @MainActor in
                guard let self else { return }
                self.captureJob = nil
                visible.forEach { $0.show() }
                guard ok, FileManager.default.fileExists(atPath: url.path) else {
                    self.issue("Capture cancelled or unavailable")
                    return
                }
                let kind = video ? "Recording" : "Screenshot"
                let label = kind + " · " + Date().formatted(date: .abbreviated, time: .standard)
                let record = Material(label, from: kind, id: id, media: file)
                self.contexts.add(record)
                self.open(id)
                self.contexts.save([record])
            }
        }
        do {
            try FileManager.default.createDirectory(at: contexts.root, withIntermediateDirectories: true,
                                                     attributes: [.posixPermissions: 0o700])
            try job.run()
            captureJob = job
        } catch {
            visible.forEach { $0.show() }
            issue(error.localizedDescription)
        }
    }

    func reloadWidgets() {
        do {
            let replacement = try LiminalWidget.load()
            services.forEach { $0.panel.dismiss() }
            lastPanels.removeAll { panel in services.contains { $0.panel === panel } }
            services = replacement
        } catch { issue("Check widgets.json · \(error.localizedDescription)") }
    }

    func editWidgets() {
        let file = LiminalWidget.config
        do {
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            if !FileManager.default.fileExists(atPath: file.path) {
                try Data("[]\n".utf8).write(to: file, options: .withoutOverwriting)
            }
            NSWorkspace.shared.open(file)
        } catch { issue(error.localizedDescription) }
    }

    func perform(_ key: Binding) {
        switch key {
        case .workspace: toggle()
        case .read: selection(read: true)
        case .readClipboard: readClipboard()
        case .switchReading:
            page.show()
            if versions.isEnabled(forSegment: 1) {
                versions.selectedSegment = showingSpoken ? 0 : 1
                changeVersion()
            }
        case .history: showHistory()
        case .reader:
            if page.presented { page.dismiss(slide: true) } else { page.show() }
        case .notes: annotate()
        case .addSelection: selection(read: false)
        case .useClipboard: readClipboard(read: false)
        case .lastDraft:
            if let value = draft?() { accept(value, from: "Dictation", read: false) }
            else { issue("No recent dictations") }
        case .screenshot, .recording: capture(video: key == .recording)
        case .play: togglePlayback()
        case .stop: halt()
        case .back, .forward: reader.control(key == .back ? "back" : "forward")
        case .follow: resumeFollow()
        case .copyReader: copyText()
        case .pin: if pin.isEnabled { pin.performClick(nil) }
        case .remember:
            contexts.setTracking(!contexts.tracking)
            trackingChanged?(contexts.tracking)
            report?(contexts.tracking ? "Remembering new copies" : "Clipboard history off")
        case .addNote: if notes.isVisible { saveNote() }
        default: break
        }
    }

    func menu(_ menu: NSMenu, workspaceKey: String, readKey: String, clipboardKey: String = "", readerKey: String = "") {
        func add(_ title: String, _ action: @escaping () -> Void, in target: NSMenu) {
            let item = MenuAction(title, action)
            target.addItem(item)
        }
        let visible = panels.contains(where: \.isVisible)
        add((visible ? "Hide workspace" : "Show workspace") + workspaceKey, { [weak self] in self?.toggle() }, in: menu)
        add((page.presented ? "Hide Reader" : "Show Reader") + readerKey, { [weak self] in self?.perform(.reader) }, in: menu)
        add("Read selection" + readKey, { [weak self] in self?.selection(read: true) }, in: menu)
        add("Read clipboard" + clipboardKey, { [weak self] in self?.readClipboard() }, in: menu)
        if reader.reading != nil {
            add("Pause / Resume", { [weak self] in self?.reader.control("pause") }, in: menu)
            add("Stop reading", { [weak self] in self?.halt() }, in: menu)
        }
        let submenu = NSMenu()
        let parent = menu.addItem(withTitle: "Context & widgets", action: nil, keyEquivalent: "")
        parent.submenu = submenu
        add("History", { [weak self] in self?.showHistory() }, in: submenu)
        add("Notes & links", { [weak self] in self?.annotate() }, in: submenu)
        submenu.addItem(.separator())
        add("Add selection", { [weak self] in self?.selection(read: false) }, in: submenu)
        add("Use Clipboard", { [weak self] in self?.readClipboard(read: false) }, in: submenu)
        if draft?() != nil {
            add("Add last dictation", { [weak self] in
                if let text = self?.draft?() { self?.accept(text, from: "Dictation", read: false) }
            }, in: submenu)
        }
        add("Remember new copies", { [weak self] in
            guard let self else { return }
            contexts.setTracking(!contexts.tracking)
            trackingChanged?(contexts.tracking)
        }, in: submenu)
        submenu.items.last?.state = contexts.tracking ? .on : .off
        add("Clear recent context", { [weak self] in self?.contexts.clearRecent() }, in: submenu)
        submenu.addItem(.separator())
        add("Take screenshot…", { [weak self] in self?.capture(video: false) }, in: submenu)
        add("Record screen region…", { [weak self] in self?.capture(video: true) }, in: submenu)
        submenu.addItem(.separator())
        for widget in services {
            add(widget.label, { [weak widget] in widget?.panel.show() }, in: submenu)
        }
        add("Edit widgets…", { [weak self] in self?.editWidgets() }, in: submenu)
        add("Reload widgets", { [weak self] in self?.reloadWidgets() }, in: submenu)
    }

    func close() {
        selectionTask?.cancel()
        filtering?.cancel()
        if let captureJob, captureJob.isRunning { captureJob.terminate() }
        reader.stop()
        contexts.setTracking(false)
        panels.forEach { $0.dismiss() }
    }
}

@MainActor
private final class MenuAction: NSMenuItem {
    let callback: () -> Void
    init(_ label: String, _ callback: @escaping () -> Void) {
        self.callback = callback
        super.init(title: label, action: #selector(run), keyEquivalent: "")
        target = self
    }
    required init(coder: NSCoder) { fatalError("No storyboard") }
    @objc private func run() { callback() }
}
