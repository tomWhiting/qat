import Foundation

/// All indices at the Accessibility boundary are UTF-16 offsets. Only the
/// original insertion point and the span already typed by this take are ours.
@MainActor
protocol FieldEditor {
    var focusedSelection: NSRange? { get }
    var characterCount: Int? { get }
    func readText(_ range: NSRange) -> String?
    func select(_ range: NSRange, from expected: NSRange) -> Bool
    func replaceSelection(_ expected: NSRange, with text: String) -> Bool
}

@MainActor
final class FieldStream {
    private let start: Int
    private let count: Int
    private var written = ""
    private(set) var detached = false
    private(set) var editing = false
    var caret: NSRange { NSRange(location: start + written.utf16.count, length: 0) }
    var hasText: Bool { !written.isEmpty }

    init(at start: Int, count: Int) {
        self.start = start
        self.count = count
    }

    /// A failed or ambiguous write permanently ends this take's editing rights.
    /// Even an identical final must still belong to the same field and caret.
    func revise(_ next: String, in field: some FieldEditor) -> Bool {
        guard !editing, !detached else { return false }
        editing = true
        defer { editing = false }
        guard apply(next, in: field) else {
            detached = true
            return false
        }
        return true
    }

    private func apply(_ next: String, in field: some FieldEditor) -> Bool {
        let oldLength = written.utf16.count
        let newLength = next.utf16.count
        let span = NSRange(location: start, length: oldLength)
        guard field.focusedSelection == caret, field.characterCount == count + oldLength,
              oldLength == 0 || same(field.readText(span), written) else { return false }
        if same(next, written) { return true }

        // Cut at a grapheme boundary in both strings. Swift String == accepts
        // canonically equivalent spellings that can have different AX lengths.
        var prefix = 0
        var index = next.startIndex
        for old in written {
            guard index != next.endIndex, old.utf8.elementsEqual(next[index].utf8) else { break }
            prefix += old.utf16.count
            next.formIndex(after: &index)
        }
        let replace = NSRange(location: start + prefix, length: oldLength - prefix)
        let suffix = String(next[index...])
        if replace.length > 0 {
            guard field.select(replace, from: caret),
                  field.focusedSelection == replace,
                  same(field.readText(span), written) else { return false }
        }
        guard field.characterCount == count + oldLength,
              field.replaceSelection(replace, with: suffix) else { return false }
        let inserted = NSRange(location: start, length: newLength)
        guard field.characterCount == count + newLength,
              newLength == 0 || same(field.readText(inserted), next) else { return false }
        let end = NSRange(location: start + newLength, length: 0)
        // Some editors keep the inserted suffix selected. Collapse only that
        // exact selection. Never move a cursor the user has moved elsewhere.
        if field.focusedSelection != end {
            let selected = NSRange(location: start + prefix, length: newLength - prefix)
            guard selected.length > 0, field.select(end, from: selected),
                  field.focusedSelection == end else { return false }
        }
        written = next
        return true
    }

    private func same(_ value: String?, _ expected: String) -> Bool {
        value?.utf16.elementsEqual(expected.utf16) == true
    }
}
