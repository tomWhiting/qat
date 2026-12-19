import AppKit

/// One list of sessions and one timeline for the selected session. Row numbers
/// are only for display. Actions use the identity of the revision on screen.
@MainActor
final class TakeHistory: NSObject, NSSearchFieldDelegate {
    let panel = WorkspacePanel("takeHistory", "Dictation history", "waveform", NSSize(width: 720, height: 520), 3)
    var takes: () -> [Take] = { [] }
    var action: ((Take, TakeVersion?, String) -> Void)?
    var copy: ((String) -> Bool)?
    var audio: ((UUID) -> (available: Bool, kept: Bool))?

    private let search = NSSearchField()
    private let date = NSPopUpButton(), source = NSPopUpButton(), kind = NSPopUpButton()
    private let sessions = HistoryList("Dictations")
    private let versions = HistoryList("Versions")
    private let display = HistoryText()
    private let view = NSSegmentedControl(labels: ["Preview", "Markdown", "Details"],
                                         trackingMode: .selectOne, target: nil, action: nil)
    private let status = caption("")
    private let title = caption("", strong: true)
    private let tools = row()
    private let question = caption("")
    private let confirm = row()
    private var pending: String?
    private var searchTask: Task<Void, Never>?
    private var matches = [Match]()
    private var current: Take?
    private var revision: TakeVersion?
    private var document: ReaderMarkdown?
    private var raw = ""
    private var menuTake: UUID?

    override init() {
        super.init()
        panel.minSize = NSSize(width: 610, height: 375)
        search.placeholderString = "Search transcripts, edits and context"
        search.setAccessibilityLabel("Search dictations")
        search.setContentHuggingPriority(.defaultLow, for: .horizontal)
        search.delegate = self
        search.sendsSearchStringImmediately = true
        date.addItems(withTitles: ["Any date", "Today", "Last 7 days", "Last 30 days"])
        for (filter, label) in [(date, "Last edited"), (source, "Source"), (kind, "Transformation")] {
            filter.controlSize = .small
            filter.target = self
            filter.action = #selector(filterChanged)
            filter.setAccessibilityLabel(label)
            filter.widthAnchor.constraint(equalToConstant: filter === date ? 102 : 119).isActive = true
            filter.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        }
        panel.add(row(search, date, source, kind))
        let side = NSStackView(views: [sessions.scroll, caption("Versions", strong: true), versions.scroll])
        let detail = NSStackView(views: [row(title, view), textPane(display)])
        for stack in [side, detail] {
            stack.orientation = .vertical
            stack.alignment = .leading
            stack.spacing = 6
            for child in stack.arrangedSubviews {
                child.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
            }
        }
        view.controlSize = .small
        view.selectedSegment = 0
        view.target = self
        view.action = #selector(render)
        let split = row(side, detail)
        split.spacing = 14
        panel.add(split)
        NSLayoutConstraint.activate([
            side.widthAnchor.constraint(equalTo: split.widthAnchor, multiplier: 0.36),
            side.heightAnchor.constraint(equalTo: split.heightAnchor),
            detail.heightAnchor.constraint(equalTo: split.heightAnchor),
            versions.scroll.heightAnchor.constraint(equalTo: side.heightAnchor, multiplier: 0.39)
        ])

        let more = ActionButton("Recording and removal options", "ellipsis.circle") { [weak self] in self?.options() }
        panel.toolbarButton(more)
        let transform = ActionButton("Transform…") { [weak self] in self?.perform("transform") }
        transform.toolTip = "Create a transformation from this revision in a new draft"
        panel.toolbarButton(transform)
        for (name, command, hint) in [
            ("Open", "open", "Continue editing this version"),
            ("Resume", "resume", "Continue recording from this version"),
            ("Branch", "branch", "Make a parallel version from this one"),
            ("Restore", "revert", "Make this version current, retaining later edits"),
            ("Read", "read", "Read this version aloud"),
            ("Copy", "copy", "Copy selected text or the full version as Markdown"),
            ("Insert", "insert", "Insert this version at the current cursor")
        ] {
            let button = ActionButton(name) { [weak self] in self?.perform(command) }
            button.toolTip = hint
            tools.addArrangedSubview(button)
        }
        panel.add(row(status, tools))
        confirm.addArrangedSubview(question)
        confirm.addArrangedSubview(ActionButton("Cancel") { [weak self] in self?.cancel() })
        confirm.addArrangedSubview(ActionButton("Delete") { [weak self] in
            guard let self, let pending else { return }
            cancel()
            perform(pending)
        })
        panel.add(confirm)
        cancel()
        sessions.choose = { [weak self] in self?.select($0) }
        versions.choose = { [weak self] in self?.selectRevision($0) }
        display.copySelection = { [weak self] in self?.perform("copy") }
        panel.dismissed = { [weak self] in self?.clear() }
    }

    func show() {
        panel.show()
        refresh()
    }

    func dismiss() { panel.dismiss() }

    private func clear() {
        searchTask?.cancel()
        searchTask = nil
        search.stringValue = ""
        date.selectItem(at: 0)
        source.removeAllItems()
        kind.removeAllItems()
        matches.removeAll()
        sessions.fill([], selected: nil)
        select(nil)
    }

    func refresh() {
        guard panel.presented else { return }
        let values = takes()
        func options(_ menu: NSPopUpButton, _ prompt: String, _ choices: Set<String>) {
            let previous = menu.selectedItem?.representedObject as? String
            menu.removeAllItems()
            menu.addItem(withTitle: prompt)
            for label in choices.sorted() where !label.isEmpty {
                let item = NSMenuItem(title: label, action: nil, keyEquivalent: "")
                item.representedObject = label
                menu.menu?.addItem(item)
                if label == previous { menu.select(item) }
            }
        }
        options(source, "All sources", Set(values.map(\.source)))
        options(kind, "All versions", Set(values.lazy.flatMap { $0.versions.lazy.map(\.title) }))
        filter(values, preserving: true)
    }

    func controlTextDidChange(_ obj: Notification) { filterChanged() }
    @objc private func filterChanged() {
        cancel()
        filter(takes(), preserving: false)
    }

    private struct Match: Sendable {
        let take: Take
        let revision: UUID?
    }

    private func filter(_ values: [Take], preserving: Bool) {
        searchTask?.cancel()
        let query = search.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        let origin = source.selectedItem?.representedObject as? String
        let title = kind.selectedItem?.representedObject as? String
        let start = Calendar.current.startOfDay(for: Date())
        let cutoff: Date? = switch date.indexOfSelectedItem {
        case 1: start
        case 2: Calendar.current.date(byAdding: .day, value: -6, to: start)
        case 3: Calendar.current.date(byAdding: .day, value: -29, to: start)
        default: nil
        }
        let job = Task.detached(priority: .userInitiated) {
            if !query.isEmpty { try? await Task.sleep(for: .milliseconds(90)) }
            return Self.search(values, query, origin, title, cutoff)
        }
        searchTask = Task { [weak self] in
            let results = await withTaskCancellationHandler { await job.value } onCancel: { job.cancel() }
            guard let self, !Task.isCancelled, panel.presented else { return }
            matches = results
            let index = results.firstIndex { $0.take.id == current?.id } ?? results.indices.first
            sessions.fill(results.map { match in
                let t = match.take
                let lead = t.versions.first { $0.id == match.revision }?.text ?? t.original
                let name = lead.prefix(90).split(whereSeparator: \.isWhitespace).joined(separator: " ")
                let stamp = t.modified.formatted(date: .abbreviated, time: .shortened)
                return (name.isEmpty ? "Untitled dictation" : name,
                        (t.interrupted ? "Interrupted · " : "") + stamp + " · " + t.source)
            }, selected: index)
            select(index, preserving: preserving)
        }
    }

    nonisolated private static func search(_ values: [Take], _ query: String, _ source: String?,
                                           _ title: String?, _ since: Date?) -> [Match] {
        func hit(_ value: String) -> Bool { value.localizedCaseInsensitiveContains(query) }
        var found = [Match]()
        for take in values {
            if Task.isCancelled { return [] }
            if let since, take.modified < since { continue }
            if let source, take.source != source { continue }
            let all = query.isEmpty || hit(take.source)
            if title == nil && all {
                found.append(Match(take: take, revision: take.head))
                continue
            }
            let refs = all ? [] : Set(take.refs.lazy.filter { hit($0.title) || hit($0.origin) || hit($0.text) }.map(\.id))
            let version = take.versions.reversed().first { v in
                (title == nil || v.title == title) && (all || hit(v.title) || hit(v.instruction) || hit(v.system) ||
                    hit(v.combined) || v.passes?.contains(where: { hit($0.result) }) == true || !refs.isDisjoint(with: v.references))
            }
            if version != nil || (title == nil && (hit(take.original) || !refs.isEmpty)) {
                found.append(Match(take: take, revision: version?.id))
            }
        }
        return found.sorted { $0.take.modified > $1.take.modified }
    }

    private func select(_ index: Int?, preserving: Bool = false) {
        guard let index, matches.indices.contains(index) else {
            current = nil
            versions.fill([], selected: nil)
            selectRevision(nil)
            return
        }
        let match = matches[index], take = match.take
        let same = preserving && current?.id == take.id
        if same && current?.modified == take.modified {
            updateStatus()
            return
        }
        let target = same ? revision?.id : match.revision
        current = take
        var numbers = [UUID: Int]()
        var rows = [("Original", take.date.formatted(date: .abbreviated, time: .shortened))]
        for (i, v) in take.versions.enumerated() {
            let parent = v.parent.flatMap { numbers[$0] }.map { "#\($0)" } ?? "original"
            numbers[v.id] = i + 1
            let stamp = v.date.formatted(date: .omitted, time: .standard)
            rows.append(("#\(i + 1)  " + v.title, (v.id == take.head ? "Current · " : "") + "From \(parent) · " + stamp))
        }
        let number = target.flatMap { numbers[$0] } ?? 0
        versions.fill(rows, selected: number)
        selectRevision(number, preserving: same)
    }

    private func selectRevision(_ index: Int?, preserving: Bool = false) {
        cancel()
        let previous = revision
        revision = index.flatMap { i in
            guard let current, i > 0, i <= current.versions.count else { return nil }
            return current.versions[i - 1]
        }
        // Do not reset a selection when a different session changes.
        if preserving, let previous, previous.id == revision?.id,
           previous.text == revision?.text, previous.appendix == revision?.appendix, previous.passes == revision?.passes { updateStatus(); return }
        render()
    }

    private func updateStatus() {
        status.stringValue = current == nil ? "No results" :
            (matches.count == 1 ? "1 dictation" : "\(matches.count) dictations")
    }

    @objc private func render() {
        let value = revision
        display.layoutManager?.removeTemporaryAttribute(.backgroundColor, forCharacterRange: NSRange(location: 0, length: display.string.utf16.count))
        raw = value?.combined ?? current?.original ?? ""
        document = nil
        for case let button as NSButton in tools.arrangedSubviews { button.isEnabled = current != nil }
        updateStatus()
        title.stringValue = current == nil ? "" : value?.title ?? "Original"
        title.toolTip = title.stringValue
        if view.selectedSegment == 2, let current {
            var parts = [current.source + " · " + (value?.date ?? current.date).formatted()]
            if let value {
                if let passes = value.passes {
                    for pass in passes where pass.placement == .separate && !pass.result.isEmpty {
                        parts.append(pass.rule.name + "\n" + pass.result)
                    }
                }
                if !value.instruction.isEmpty { parts.append("Instruction\n" + value.instruction) }
                if !value.system.isEmpty { parts.append("System prompt\n" + value.system) }
            }
            let refs = current.refs.filter { value?.references.contains($0.id) ?? true }
            if !refs.isEmpty { parts.append(value == nil ? "Session references" : "Attached references") }
            parts += refs.map { "\($0.title) · \($0.origin)\n\($0.text)" }
            display.textStorage?.setAttributedString(NSAttributedString(
                string: parts.joined(separator: "\n\n"),
                attributes: [.font: NSFont.systemFont(ofSize: 14), .foregroundColor: NSColor.labelColor]
            ))
        } else if view.selectedSegment == 0 {
            document = ReaderMarkdown.style(raw)
            if let document { display.textStorage?.setAttributedString(document.attributed) }
        } else {
            display.textStorage?.setAttributedString(NSAttributedString(string: raw, attributes: [
                .font: NSFont.monospacedSystemFont(ofSize: 13, weight: .regular), .foregroundColor: NSColor.labelColor
            ]))
        }
        display.setSelectedRange(NSRange(location: 0, length: 0))
        let query = search.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        if !query.isEmpty, let hit = display.string.localizedStandardRange(of: query) {
            let span = NSRange(hit, in: display.string)
            display.scrollRangeToVisible(span)
            display.layoutManager?.addTemporaryAttribute(.backgroundColor, value: NSColor.systemYellow.withAlphaComponent(0.28), forCharacterRange: span)
        } else { display.scrollToBeginningOfDocument(nil) }
    }

    private func perform(_ command: String) {
        guard let current, let live = takes().first(where: { $0.id == current.id }),
              live.modified == current.modified else { refresh(); return }
        if command != "copy" { action?(current, revision, command); return }
        let range = display.selectedRange()
        var text = raw
        if range.length > 0 {
            if view.selectedSegment == 2 {
                text = (display.string as NSString).substring(with: range)
            } else if range.length != display.string.utf16.count {
                let span = document?.source(range) ?? range
                guard let slice = Range(span, in: raw) else { return }
                text = String(raw[slice])
            }
        }
        status.stringValue = copy?(text) == true ? "Copied" : "Couldn’t copy"
    }

    private func options() {
        guard let current else { return }
        menuTake = current.id
        defer { menuTake = nil }
        let menu = NSMenu()
        func item(_ title: String, _ command: String) {
            let entry = menu.addItem(withTitle: title, action: #selector(option(_:)), keyEquivalent: "")
            entry.representedObject = command
            entry.target = self
        }
        if let state = audio?(current.id), state.available {
            item("Retry transcription", "retry")
            item(state.kept ? "Use default audio retention" : "Keep recording", "keepAudio")
            item("Delete audio…", "deleteAudio")
            menu.addItem(.separator())
        }
        item("Delete dictation…", "delete")
        menu.popUp(positioning: nil, at: NSEvent.mouseLocation, in: nil)
    }

    @objc private func option(_ sender: NSMenuItem) {
        guard let current, current.id == menuTake, let command = sender.representedObject as? String else { return }
        if command == "delete" || command == "deleteAudio" {
            pending = command
            question.stringValue = command == "delete" ? "Delete this dictation, its versions and its recording?" : "Delete the recording and keep the text?"
            confirm.isHidden = false
            tools.isHidden = true
        } else { perform(command) }
    }

    private func cancel() {
        pending = nil
        confirm.isHidden = true
        tools.isHidden = false
    }
}

@MainActor
private final class HistoryText: NSTextView {
    var copySelection: (() -> Void)?
    override func copy(_ sender: Any?) { copySelection?() }
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if window?.firstResponder === self, event.type == .keyDown,
           event.modifierFlags.intersection([.control, .command, .option, .shift]) == .command {
            switch event.charactersIgnoringModifiers?.lowercased() {
            case "a": selectAll(nil); return true
            case "c" where selectedRange().length > 0: copy(nil); return true
            default: break
            }
        }
        return super.performKeyEquivalent(with: event)
    }
}

@MainActor
private final class HistoryList: NSObject, NSTableViewDataSource, NSTableViewDelegate {
    let scroll = NSScrollView()
    private let table = NSTableView()
    private var rows = [(String, String)]()
    private var changing = false
    var choose: ((Int?) -> Void)?

    init(_ name: String) {
        super.init()
        let column = NSTableColumn(identifier: .init("entry"))
        column.resizingMask = .autoresizingMask
        table.addTableColumn(column)
        table.headerView = nil
        table.columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
        table.backgroundColor = .clear
        table.rowHeight = 41
        table.setAccessibilityLabel(name)
        table.dataSource = self
        table.delegate = self
        table.allowsEmptySelection = false
        scroll.documentView = table
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
    }

    func fill(_ rows: [(String, String)], selected: Int?) {
        changing = true
        defer { changing = false }
        self.rows = rows
        table.reloadData()
        if let selected {
            table.selectRowIndexes(IndexSet(integer: selected), byExtendingSelection: false)
            table.scrollRowToVisible(selected)
        } else { table.deselectAll(nil) }
    }

    func numberOfRows(in tableView: NSTableView) -> Int { rows.count }
    func tableViewSelectionDidChange(_ notification: Notification) {
        if !changing { choose?(rows.indices.contains(table.selectedRow) ? table.selectedRow : nil) }
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let key = NSUserInterfaceItemIdentifier("historyCell")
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
        for (view, label) in zip(cell.arrangedSubviews, [rows[row].0, rows[row].1]) {
            (view as? NSTextField)?.stringValue = label
            view.toolTip = label
        }
        return cell
    }
}
