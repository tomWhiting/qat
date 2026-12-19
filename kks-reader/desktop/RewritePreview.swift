import AppKit

// One foreground take. The editable field and draft store never consume model
// output. Keep the exact source of each response so revisions cannot relabel it.
@MainActor
final class RewritePreview {
    private let panel: WorkspacePanel
    private let insert: ((String) -> Bool)?
    private let enabled: Bool
    private let atEnd: Bool
    private var failed = false
    private var originalChip: ActionButton?
    private var editedChip: ActionButton?
    private var finishButton: ActionButton?
    var visible: Bool { panel.presented }
    private let source = CopyingTextView()
    private let result = CopyingTextView()
    private let status = caption("")
    private var button: ActionButton!
    private let reader = ShelfReader()
    private var quiet: Task<Void, Never>?
    private var timeout: Task<Void, Never>?
    private var expiry: Task<Void, Never>?
    private var latest = ""
    private var submitted = ""
    private var splitDraft = false
    private var complete = false
    private var stopped = false
    private var pendingSince: ContinuousClock.Instant?
    private var next = ContinuousClock.now
    private var links = [(range: NSRange, sources: [NSRange])]()
    private var copied: (String) -> Bool

    init(enabled: Bool = true, atEnd: Bool = false, insert: ((String) -> Bool)? = nil,
         finish: (() -> Void)? = nil, copy: @escaping (String) -> Bool) {
        copied = copy
        self.enabled = enabled
        self.atEnd = atEnd
        self.insert = insert
        let floating = insert != nil
        panel = floating
            ? WorkspacePanel("floatingDictation", "Dictation", "waveform", NSSize(width: 392, height: enabled ? 352 : 214), 2)
            : WorkspacePanel("rewrite", "Dictation rewrite", "text.badge.star", NSSize(width: 415, height: 414), 2)
        let top = textPane(source)
        panel.add(top)
        if enabled {
            if !floating {
                let divider = NSBox()
                divider.boxType = .separator
                panel.add(divider)
            }
            let bottom = textPane(result)
            panel.add(bottom)
            top.heightAnchor.constraint(equalTo: bottom.heightAnchor).isActive = true
        }
        button = ActionButton("Copy rewrite") { [weak self] in self?.copyResult() }
        button.isEnabled = false
        if floating {
            for view in [source, result] {
                view.textColor = view === source ? .white : NSColor(calibratedRed: 0.65, green: 1, blue: 0.92, alpha: 1)
                view.font = .systemFont(ofSize: 15, weight: .medium)
                view.wantsLayer = true
                view.layer?.shadowOpacity = 0.65
                view.layer?.shadowRadius = 2
                view.layer?.shadowOffset = CGSize(width: 0, height: -1)
            }
            let bar = row(status)
            status.textColor = .white
            status.maximumNumberOfLines = 3
            status.lineBreakMode = .byWordWrapping
            if let finish {
                let stop = ActionButton("Finish", nil, finish)
                finishButton = stop
                bar.addArrangedSubview(stop)
            }
            func chip(_ title: String, edited: Bool) -> ActionButton {
                let control = ActionButton(title) { [weak self] in self?.insertNow(edited: edited) }
                control.bezelStyle = .accessoryBarAction
                control.isBordered = false
                control.font = .systemFont(ofSize: 13, weight: .semibold)
                control.contentTintColor = .white
                control.controlSize = .regular
                control.toolTip = "Insert at the current text cursor"
                control.isHidden = true
                control.isEnabled = false
                bar.addArrangedSubview(control)
                return control
            }
            originalChip = chip(enabled ? "Insert original" : "Insert", edited: false)
            if enabled { editedChip = chip("Insert rewrite", edited: true) }
            panel.add(bar)
        } else {
            panel.add(row(status, button))
        }
        result.listenAtCharacter = { [weak self] in self?.reveal($0) }
        panel.dismissed = { [weak self] in self?.clear() }
        reader.draft = { [weak self] text in
            guard let self, !self.stopped else { return }
            self.message(text.isEmpty ? "Rewriting…" : String(text.suffix(86)))
        }
        reader.ended = { [weak self] in self?.settled($0) }
    }

    private func insertNow(edited: Bool) {
        guard complete, !stopped, let insert,
              !edited || (editedChip?.isEnabled == true && !failed) else { return }
        let content = edited ? result.string : latest
        guard !content.isEmpty else { return }
        if insert(content) { dismiss() }
        else { message("Check the cursor and field access. Draft kept.") }
    }

    private func message(_ text: String) {
        let label = text.isEmpty && insert != nil && complete ? "Choose a cursor" : text
        status.stringValue = label
        status.toolTip = label
    }

    func update(_ text: String, final: Bool) {
        guard !stopped, !complete, final || !text.utf8.elementsEqual(latest.utf8) else { return }
        if latest.isEmpty && !text.isEmpty { panel.show() }
        latest = text
        complete = final
        if final {
            finishButton?.isHidden = true
            originalChip?.isHidden = false
            originalChip?.isEnabled = !text.isEmpty
            editedChip?.isHidden = false
            expireLater()
        }
        // Keep at most one running job and one newer draft. If the earlier
        // text changed, results in flight must never point into the new text.
        // A later sentence can retract an earlier one. Reconcile the whole
        // take on finish unless one request already covers the final text.
        let reconcile = final && (splitDraft || !latest.utf8.elementsEqual(submitted.utf8))
        if reconcile || !continuesSubmitted() {
            reader.stop()
            timeout?.cancel()
            submitted = ""
            splitDraft = false
            result.string = ""
            links.removeAll()
            button.isEnabled = false
        }
        source.layoutManager?.removeTemporaryAttribute(.backgroundColor, forCharacterRange: NSRange(location: 0, length: source.string.utf16.count))
        source.string = text
        source.scrollToEndOfDocument(nil)
        if !enabled || (atEnd && !final) {
            message(final ? "" : "Listening…")
            return
        }
        if failed { return }
        guard text.utf8.count <= 65536 else {
            stop("Rewrite limit reached. Original kept.")
            return
        }
        if reader.loaded == nil { schedule() }
    }

    private func continuesSubmitted() -> Bool {
        if submitted.isEmpty { return true }
        // Canonically equal strings can have different UTF-16 positions.
        guard latest.utf8.starts(with: submitted.utf8) else { return false }
        let boundary = String.Index(utf16Offset: submitted.utf16.count, in: latest)
        return boundary == latest.endIndex || latest[boundary].isWhitespace
    }

    private func schedule() {
        quiet?.cancel()
        guard !stopped else { return }
        if latest.utf8.elementsEqual(submitted.utf8) {
            pendingSince = nil
            editedChip?.isEnabled = complete && !result.string.isEmpty
            message(complete ? "" : "Listening…")
            return
        }
        if complete { run(); return }
        message("Listening…")
        let now = ContinuousClock.now
        let first = pendingSince ?? now
        pendingSince = first
        // Continuous speech should still get a preview without waiting for a pause.
        let when = max(next, min(first.advanced(by: .seconds(10)), now.advanced(by: .milliseconds(1600))))
        quiet = Task { [weak self] in
            do { try await Task.sleep(until: when, clock: .continuous) } catch { return }
            self?.run()
        }
    }

    private func run() {
        guard !stopped, reader.loaded == nil else { return }
        pendingSince = nil
        let base = submitted.utf16.count
        let tail = String(latest[String.Index(utf16Offset: base, in: latest)...])
        if !CleanupInput.enough(tail, minimum:complete ? 1 : 8) {
            message("")
            return
        }
        let earlier = String(submitted.suffix(2000))
        splitDraft = base > 0
        submitted = latest
        next = ContinuousClock.now.advanced(by: .seconds(6))
        message("Rewriting…")
        reader.line = { [weak self] sentence, spans in
            guard let self, !self.stopped, let storage = self.result.textStorage else { return }
            let gap = storage.length == 0 ? "" : " "
            let range = NSRange(location: storage.length + gap.utf16.count, length: sentence.utf16.count)
            guard NSMaxRange(range) <= 131072 else { self.stop("Rewrite too long"); return }
            self.links.append((range, spans.map { NSRange(location: base + $0.location, length: $0.length) }))
            storage.append(NSAttributedString(string: gap + sentence, attributes: [
                .font: self.result.font ?? NSFont.systemFont(ofSize: 14),
                .foregroundColor: self.result.textColor ?? NSColor.labelColor
            ]))
            self.result.scrollToEndOfDocument(nil)
            self.button.isEnabled = true
        }
        do { try reader.start(Material(tail, from: "Dictation"), passage: nil, preview: true, earlier:earlier) }
        catch { stop(error.localizedDescription); return }
        timeout = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(45)) } catch { return }
            self?.stop("Rewrite timed out. Original kept in dictation.")
        }
    }

    private func settled(_ error: String?) {
        timeout?.cancel()
        if let error { stop(error) }
        else { schedule() }
    }

    private func reveal(_ index: Int) {
        guard let spans = links.first(where: { NSLocationInRange(index, $0.range) })?.sources,
              let first = spans.first else { return }
        let layout = source.layoutManager
        layout?.removeTemporaryAttribute(.backgroundColor, forCharacterRange: NSRange(location: 0, length: source.string.utf16.count))
        for span in spans {
            layout?.addTemporaryAttribute(.backgroundColor, value: NSColor.systemTeal.withAlphaComponent(0.28), forCharacterRange: span)
        }
        source.scrollRangeToVisible(first)
    }

    private func copyResult() {
        let selected = result.selectedRange()
        let words = selected.length > 0 ? (result.string as NSString).substring(with: selected) : result.string
        message(copied(words) ? "Copied" : "Couldn’t copy")
    }

    // Leave the interrupted transcript selectable, without submitting a
    // partial to the rewriter or treating it as a successful final.
    func interrupted(_ text: String) {
        guard !stopped else { return }
        complete = true
        finishButton?.isHidden = true
        if !latest.utf8.elementsEqual(text.utf8) {
            links.removeAll()
            source.layoutManager?.removeTemporaryAttribute(.backgroundColor, forCharacterRange: NSRange(location: 0, length: source.string.utf16.count))
            source.string = text
            source.scrollToEndOfDocument(nil)
            latest = text
        }
        stop("Interrupted · Partial text in Recent dictations")
        expireLater()
    }

    private func expireLater() {
        expiry?.cancel()
        expiry = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(900)) } catch { return }
            self?.dismiss()
        }
    }

    private func stop(_ reason: String) {
        failed = true
        editedChip?.isEnabled = false
        quiet?.cancel()
        timeout?.cancel()
        reader.stop()
        message(reason)
        if expiry == nil && insert == nil { expireLater() }
    }

    func dismiss() { panel.dismiss() }

    private func clear() {
        stopped = true
        quiet?.cancel()
        expiry?.cancel()
        timeout?.cancel()
        reader.stop()
        latest = ""
        submitted = ""
        source.string = ""
        result.string = ""
        links.removeAll()
    }
}
