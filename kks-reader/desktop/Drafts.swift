import AppKit

struct Draft {
    let id = UUID()
    let text: String
    let original: String
    let date = Date()
    let expires = ContinuousClock.now.advanced(by: .seconds(900))
    var expired: Bool {
        let age = -date.timeIntervalSinceNow
        return age < 0 || age >= 900 || ContinuousClock.now >= expires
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
        let values = drafts().filter { !$0.expired }
        list.removeAllItems()
        for (index, d) in values.enumerated() {
            let time = d.date.formatted(date: .omitted, time: .standard)
            let preview = d.text.prefix(42).replacingOccurrences(of: "\n", with: " ")
            list.addItem(withTitle: "\(index + 1)   \(time)   \(preview)")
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

    @objc private func choose() {
        let id = list.selectedItem?.representedObject as? UUID
        guard let value = drafts().first(where: { $0.id == id && !$0.expired }) else { refresh(); return }
        selected = value.id
        text.string = value.text
        text.scrollToBeginningOfDocument(nil)
        original.isHidden = value.original.isEmpty || value.original == value.text
        status.stringValue = ""
    }

    private func copySelected(raw: Bool) {
        guard let value = drafts().first(where: { $0.id == selected && !$0.expired }) else { refresh(); return }
        let range = text.selectedRange()
        var words = raw ? value.original : value.text
        if !raw, range.length > 0, let slice = Range(range, in: words) { words = String(words[slice]) }
        status.stringValue = copy(words) ? "Copied" : "Couldn’t copy"
    }
}
