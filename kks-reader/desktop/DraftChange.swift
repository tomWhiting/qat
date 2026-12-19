import Foundation

/// One contiguous change in the UTF-16 coordinates shared with TextKit.
/// Matching character boundaries keeps emoji and combining marks intact.
struct DraftChange {
    let old: NSRange
    let count: Int
    var delta: Int { count - old.length }
    var end: Int { old.location + count }

    init(old: NSRange, count: Int) {
        self.old = old
        self.count = count
    }

    init(_ before: String, _ after: String) {
        if after.utf8.starts(with: before.utf8),
           String.Index(after.utf8.index(after.startIndex, offsetBy:before.utf8.count), within:after) != nil {
            let length = before.utf16.count
            old = NSRange(location:length,length:0)
            count = after.utf16.count - length
            return
        }
        var a = before.startIndex, b = after.startIndex
        while a < before.endIndex && b < after.endIndex &&
                before[a].utf8.elementsEqual(after[b].utf8) {
            before.formIndex(after:&a)
            after.formIndex(after:&b)
        }
        var x = before.endIndex, y = after.endIndex
        while x > a && y > b {
            let i = before.index(before:x), j = after.index(before:y)
            guard before[i].utf8.elementsEqual(after[j].utf8) else { break }
            x = i; y = j
        }
        old = NSRange(a..<x,in:before)
        count = after[b..<y].utf16.count
    }

    // A target may move, but cannot silently expand over another person's edit.
    func moving(_ target: NSRange) -> NSRange? {
        if old.location >= NSMaxRange(target) { return target }
        if NSMaxRange(old) <= target.location {
            return NSRange(location:target.location + delta,length:target.length)
        }
        return nil
    }

    // Speech recognition can revise the spacing inside an in-flight
    // sentence while extending the rest of the draft. Match only at the
    // same start. Preserve word boundaries, punctuation and line breaks.
    static func speechRange(_ excerpt: Substring, at start: Int, in text: String) -> NSRange? {
        guard !excerpt.isEmpty, let anchor = Range(NSRange(location:start,length:0),in:text) else { return nil }
        var a = excerpt.startIndex, b = anchor.lowerBound
        while a != excerpt.endIndex {
            guard b < text.endIndex else { return nil }
            if excerpt[a] == " " && text[b] == " " {
                repeat { excerpt.formIndex(after:&a) } while a < excerpt.endIndex && excerpt[a] == " "
                repeat { text.formIndex(after:&b) } while b < text.endIndex && text[b] == " "
            } else {
                guard excerpt[a].utf8.elementsEqual(text[b].utf8) else { return nil }
                excerpt.formIndex(after:&a)
                text.formIndex(after:&b)
            }
        }
        guard b == text.endIndex || text[b].isWhitespace || excerpt.last?.isWhitespace == true else { return nil }
        return NSRange(anchor.lowerBound..<b,in:text)
    }

    func position(_ point: Int) -> Int {
        if point <= old.location { return point }
        if point >= NSMaxRange(old) { return point + delta }
        return end
    }

    func selection(_ span: NSRange) -> NSRange {
        let start = position(span.location)
        return NSRange(location:start, length:max(0,position(NSMaxRange(span))-start))
    }
}

extension Take {
    // Edits the speaker types are authoritative. Hold their sentence out of
    // automatic rewriting. Explicit selection requests still work on it.
    mutating func movedText(_ change: DraftChange, manual: Bool) {
        var ranges = (protectedRanges ?? []).compactMap { change.moving($0) }
        if manual, !text.isEmpty {
            let ns = text as NSString
            let boundaries = CharacterSet(charactersIn:".!?\n。！？")
            let prior = ns.rangeOfCharacter(from:boundaries,options:.backwards,
                                             range:NSRange(location:0,length:change.old.location))
            let next = ns.rangeOfCharacter(from:boundaries,options:[],
                                            range:NSRange(location:change.end,length:ns.length-change.end))
            let start = prior.location == NSNotFound ? 0 : NSMaxRange(prior)
            let endsSentence = change.count > 0 &&
                UnicodeScalar(ns.character(at:change.end - 1)).map(boundaries.contains) == true
            let end = endsSentence ? change.end : (next.location == NSNotFound ? ns.length : NSMaxRange(next))
            if end > start { ranges.append(NSRange(location:start,length:end-start)) }
        }
        protectedRanges = ranges.isEmpty ? nil : ranges.sorted { $0.location < $1.location }
    }
}
