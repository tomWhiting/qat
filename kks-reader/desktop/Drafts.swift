import AppKit

struct Draft {
    let id = UUID()
    let text: String
    let original: String
    var label = ""
    var alternatives = [Draft]()
    let date = Date()
    let expires = ContinuousClock.now.advanced(by: .seconds(900))
    var expired: Bool {
        let age = -date.timeIntervalSinceNow
        return age < 0 || age >= 900 || ContinuousClock.now >= expires
    }
}

// Voicecore replaces the entire draft. A replay starts partway through
// the audio and its first update can be much shorter than the visible text.
// Keep whole versions together. Never splice competing recognitions.
struct TakeDraft {
    private struct Version: Equatable {
        let text, original: String
    }
    private var latest: Version?
    private var longest: Version?
    private var beforeRetry: Version?
    private var replayLength = 0

    mutating func retry() {
        if replayLength == 0, let latest {
            beforeRetry = latest
            replayLength = latest.text.utf8.count
        }
    }

    mutating func settled() { replayLength = 0 }

    // A replay starts from the beginning of its item. Keep its partial
    // available for recovery without deleting visible text as it catches up.
    @discardableResult
    mutating func accept(_ event: Reading) -> Bool {
        let text = event.text.contains(where: { !$0.isWhitespace }) ? event.text : event.original
        guard text.contains(where: { !$0.isWhitespace }) else { return false }
        let next = Version(text: text, original: event.original)
        latest = next
        if text.utf8.count >= (longest?.text.utf8.count ?? 0) { longest = next }
        if event.kind == "draft", text.utf8.count < replayLength { return false }
        replayLength = 0
        return true
    }

    func saved(interrupted: Bool) -> Draft? {
        // Length is useful for recovering a partial, never for overruling
        // a successful final or for inserting an earlier guess into a field.
        guard let main = interrupted ? longest : latest else { return nil }
        var draft = Draft(text: main.text, original: main.original,
                          label: interrupted ? "Interrupted" : "")
        var included = [main]
        for (version, label) in [(beforeRetry, "Before retry"), (longest, "Earlier draft"), (latest, "Last update")] {
            guard let version, !included.contains(version) else { continue }
            included.append(version)
            draft.alternatives.append(Draft(text: version.text, original: version.original, label: label))
        }
        return draft
    }
}

@MainActor
final class DraftPanel {
    let panel = WorkspacePanel("dictations", "Recent dictations", "waveform",
                               NSSize(width: 368, height: 290), 3)
    private let list = NSPopUpButton()
    private let text = CopyingTextView()
    private let status = caption("")
    private var copyButton: ActionButton!
    private var original: ActionButton!
    private var selected: UUID?
    var drafts: () -> [Draft] = { [] }
    var copy: (String) -> Bool = { _ in false }

    init() {
        list.target = self
        list.action = #selector(choose)
        list.controlSize = .small
        list.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        panel.add(list)
        panel.add(textPane(text))
        original = ActionButton("Copy original") { [weak self] in self?.copySelected(raw: true) }
        copyButton = ActionButton("Copy") { [weak self] in self?.copySelected(raw: false) }
        copyButton.toolTip = "Copy selected words or the whole dictation"
        panel.add(row(status, original, copyButton))
        panel.dismissed = { [weak self] in
            self?.selected = nil
            self?.list.removeAllItems()
            self?.text.string = ""
        }
    }

    func show() {
        panel.show()
        refresh()
    }

    func refresh() {
        guard panel.isVisible else { return }
        let values = available()
        list.removeAllItems()
        for (index, d) in values.enumerated() {
            let time = d.date.formatted(date: .omitted, time: .standard)
            let preview = d.text.prefix(42).replacingOccurrences(of: "\n", with: " ")
            let label = d.label.isEmpty ? "" : "\(d.label) · "
            list.addItem(withTitle: "\(index + 1)   \(time)   \(label)\(preview)")
            list.lastItem?.representedObject = d.id
        }
        let value = values.first { $0.id == selected } ?? values.first
        if let index = values.firstIndex(where: { $0.id == value?.id }) { list.selectItem(at: index) }
        if selected != value?.id { text.string = value?.text ?? ""; text.scrollToBeginningOfDocument(nil) }
        selected = value?.id
        original.isHidden = value?.original.isEmpty != false || value?.original == value?.text
        copyButton.isEnabled = value != nil
        list.isEnabled = value != nil
        status.stringValue = value == nil ? "No recent dictations" : ""
    }

    private func available() -> [Draft] {
        drafts().filter { !$0.expired }.flatMap { [$0] + $0.alternatives }
    }

    @objc private func choose() {
        let id = list.selectedItem?.representedObject as? UUID
        guard let value = available().first(where: { $0.id == id }) else { refresh(); return }
        selected = value.id
        text.string = value.text
        text.scrollToBeginningOfDocument(nil)
        original.isHidden = value.original.isEmpty || value.original == value.text
        status.stringValue = ""
    }

    private func copySelected(raw: Bool) {
        guard let value = available().first(where: { $0.id == selected }) else { refresh(); return }
        let range = text.selectedRange()
        var words = raw ? value.original : value.text
        if !raw, range.length > 0, let slice = Range(range, in: words) { words = String(words[slice]) }
        status.stringValue = copy(words) ? "Copied" : "Couldn’t copy"
    }
}
