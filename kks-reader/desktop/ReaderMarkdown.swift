import AppKit

/// Keep a source position for each displayed UTF-16 unit. Hidden syntax
/// never changes the document used by playback, saved notes or rewriting.
@MainActor
struct ReaderMarkdown {
    let attributed: NSAttributedString
    private let offsets: [Int]
    private let sourceLength: Int

    func source(_ r: NSRange) -> NSRange {
        guard !offsets.isEmpty, r.length > 0, NSMaxRange(r) <= offsets.count else { return r }
        let first = offsets[r.location]
        // AppKit terminates each table cell with a paragraph break, even
        // when the last source cell runs right up to the end of the document.
        let end = min(sourceLength, offsets[NSMaxRange(r) - 1] + 1)
        return NSRange(location: first, length: end - first)
    }

    func display(_ r: NSRange) -> NSRange? {
        guard !offsets.isEmpty else { return r }
        func lower(_ target: Int) -> Int {
            var lo = 0, hi = offsets.count
            while lo < hi {
                let mid = (lo + hi) / 2
                if offsets[mid] < target { lo = mid + 1 } else { hi = mid }
            }
            return lo
        }
        let start = lower(r.location), end = lower(NSMaxRange(r))
        return start < end ? NSRange(location: start, length: end - start) : nil
    }

    private static let divider = try! NSRegularExpression(pattern: #"^:?-{3,}:?$"#)
    private static func cells(_ src: NSString, _ line: NSRange) -> [NSRange]? {
        guard line.length > 0, line.length <= 8192 else { return nil }
        var found = [NSRange]()
        var start = line.location
        func trim(_ lo: Int, _ hi: Int) -> NSRange {
            var a = lo, b = hi
            while a < b && [9,32].contains(src.character(at: a)) { a += 1 }
            while b > a && [9,32].contains(src.character(at: b-1)) { b -= 1 }
            return NSRange(location: a, length: b-a)
        }
        var escaped = false, quoted = false
        for p in line.location..<NSMaxRange(line) {
            let c = src.character(at: p)
            if escaped { escaped = false; continue }
            if c == 92 { escaped = true; continue }
            if c == 96 { quoted.toggle() }
            if c == 124 && !quoted {
                let part = trim(start, p)
                if start != line.location || part.length > 0 { found.append(part) }
                start = p + 1
                if found.count > 16 { return nil }
            }
        }
        guard start > line.location else { return nil }
        let tail = trim(start, NSMaxRange(line))
        if tail.length > 0 { found.append(tail) }
        return found.isEmpty || found.count > 16 ? nil : found
    }

    private static func table(_ src: NSString, at start: Int, remaining: inout Int,
                              skipUntil: inout Int, output: NSMutableAttributedString, map: inout [Int]) -> Int? {
        func row(_ i: Int) -> (cells: [NSRange], end: Int)? {
            guard i < src.length else { return nil }
            var end = 0, last = 0
            src.getLineStart(nil, end: &end, contentsEnd: &last, for: NSRange(location: i, length: 0))
            guard let parts = cells(src, NSRange(location: i, length: last-i)) else { return nil }
            return (parts, end)
        }
        guard let heading = row(start), let rule = row(heading.end),
              heading.cells.count == rule.cells.count,
              rule.cells.allSatisfy({ divider.firstMatch(in: src.substring(with: $0), range: NSRange(location: 0, length: $0.length)) != nil }) else { return nil }
        var rows = [heading], end = rule.end
        let columns = heading.cells.count
        let limit = min(remaining, 1024) / columns
        while let next = row(end), next.cells.count == columns {
            end = next.end
            if rows.count >= limit {
                // Avoid parsing the tail as a new table on every divider.
                while let more = row(end), more.cells.count == columns { end = more.end }
                skipUntil = end
                return nil
            }
            rows.append(next)
        }
        guard rows.count <= limit else { return nil }
        remaining -= rows.count * columns
        let grid = NSTextTable()
        grid.numberOfColumns = columns
        grid.layoutAlgorithm = .fixedLayoutAlgorithm
        grid.collapsesBorders = true
        grid.setContentWidth(100, type: .percentageValueType)
        for (r, data) in rows.enumerated() {
            for (c, range) in data.cells.enumerated() {
                let cell = NSTextTableBlock(table: grid, startingRow: r, rowSpan: 1, startingColumn: c, columnSpan: 1)
                cell.setContentWidth(100 / CGFloat(columns), type: .percentageValueType)
                cell.setWidth(5, type: .absoluteValueType, for: .padding)
                cell.setWidth(0.6, type: .absoluteValueType, for: .border)
                cell.setBorderColor(.separatorColor)
                if r == 0 { cell.backgroundColor = accent.withAlphaComponent(0.14) }
                let paragraph = NSMutableParagraphStyle()
                paragraph.textBlocks = [cell]
                let align = src.substring(with: rule.cells[c])
                if align.hasSuffix(":") { paragraph.alignment = align.hasPrefix(":") ? .center : .right }
                let value = NSMutableAttributedString(string: src.substring(with: range) + "\n", attributes: [
                    .font: NSFont.systemFont(ofSize: 14, weight: r == 0 ? .semibold : .regular),
                    .foregroundColor: NSColor.labelColor, .paragraphStyle: paragraph
                ])
                var hidden = IndexSet()
                inlineStyles(value, range: NSRange(location: 0, length: range.length), size: 14, hidden: &hidden)
                for index in 0..<range.length where !hidden.contains(index) { map.append(range.location + index) }
                for chunk in hidden.rangeView.reversed() { value.deleteCharacters(in: NSRange(chunk)) }
                map.append(NSMaxRange(range))
                output.append(value)
            }
        }
        return end
    }

    private static let inline = try! NSRegularExpression(pattern:
        #"\x60[^\x60\r\n]+\x60|\*\*[^*\r\n]+\*\*|__[^_\r\n]+__|~~[^~\r\n]+~~|(?<!\w)(?:\*[^*\r\n]+\*|_[^_\r\n]+_)(?!\w)|\[[^\]\r\n]+\]\([^\)\r\n]+\)"#)
    private static let list = try! NSRegularExpression(pattern: #"^(?:[-*+]|\d{1,6}[.)])\s+"#)
    private static let code = NSFont.monospacedSystemFont(ofSize: 13, weight: .regular)
    private static let accent = NSColor.systemTeal
    private static let muted = NSColor.secondaryLabelColor

    static func style(_ text: String) -> ReaderMarkdown {
        let body = NSMutableParagraphStyle()
        body.lineSpacing = 3
        let output = NSMutableAttributedString(string: text, attributes: [
            .font: NSFont.systemFont(ofSize: 15), .foregroundColor: NSColor.labelColor,
            .paragraphStyle: body
        ])
        // Large history entries can still be opened and selected immediately.
        guard text.utf8.count <= 262144 else { return Self(attributed: output, offsets: [], sourceLength: output.length) }
        let source = text as NSString
        let result = NSMutableAttributedString()
        var offsets = [Int](), hidden = IndexSet()
        var i = 0, fence: String?, remaining = 12000, start = 0, skipUntil = 0
        func collect(to end: Int) {
            guard start < end else { return }
            let part = NSMutableAttributedString(attributedString: output.attributedSubstring(from: NSRange(location: start, length: end-start)))
            for p in start..<end where !hidden.contains(p) { offsets.append(p) }
            for chunk in hidden.rangeView.reversed() {
                part.deleteCharacters(in: NSRange(location: chunk.lowerBound - start, length: chunk.count))
            }
            result.append(part)
            hidden.removeAll()
        }
        while i < source.length && remaining > 0 {
            var end = 0, last = 0
            source.getLineStart(nil, end: &end, contentsEnd: &last, for: NSRange(location: i, length: 0))
            defer { i = end }
            guard last > i else { continue }
            let range = NSRange(location: i, length: last - i)
            let line = source.substring(with: range)
            let clean = line.drop(while: { $0 == " " || $0 == "\t" })
            let offset = last - clean.utf16.count
            let content = NSRange(location: 0, length: last - offset)
            let plain = String(clean)
            let marker = clean.hasPrefix("```") || clean.hasPrefix("~~~") ? String(clean.prefix(3)) : nil
            remaining -= 1
            if fence != nil || marker != nil {
                let boundary = marker != nil && (fence == nil || marker == fence)
                if boundary { fence = fence == nil ? marker : nil }
                output.addAttributes([.font: code, .backgroundColor: NSColor.quaternaryLabelColor,
                    .foregroundColor: boundary ? muted : NSColor.labelColor], range: range)
                continue
            }
            if i >= skipUntil, line.contains("|"), i < end, end < source.length {
                let cells = NSMutableAttributedString()
                var locations = [Int]()
                if let next = table(source, at: i, remaining: &remaining, skipUntil: &skipUntil, output: cells, map: &locations) {
                    collect(to: i)
                    result.append(cells)
                    offsets += locations
                    end = next
                    start = next
                    continue
                }
            }
            let hashes = clean.prefix(while: { $0 == "#" }).count
            var size: CGFloat = 15
            if (1...6).contains(hashes), clean.dropFirst(hashes).first == " " {
                size = [25, 21, 18, 16, 15, 15][hashes - 1]
                let style = NSMutableParagraphStyle()
                style.paragraphSpacingBefore = i == 0 ? 0 : 7
                style.paragraphSpacing = 4
                output.addAttributes([.font: NSFont.systemFont(ofSize: size, weight: .bold), .paragraphStyle: style], range: range)
                hidden.insert(integersIn: offset..<(offset + hashes + 1))
            } else if clean.hasPrefix(">") {
                let style = NSMutableParagraphStyle()
                style.firstLineHeadIndent = 6
                style.headIndent = 19
                style.lineSpacing = 3
                output.addAttributes([.paragraphStyle: style, .foregroundColor: NSColor.labelColor,
                                      .font: NSFontManager.shared.convert(.systemFont(ofSize: 15), toHaveTrait: .italicFontMask)], range: range)
                hidden.insert(integersIn: offset..<(offset + (clean.hasPrefix("> ") ? 2 : 1)))
            } else if clean.hasPrefix("|") {
                output.addAttributes([.font: code, .backgroundColor: accent.withAlphaComponent(0.065)], range: range)
            } else if let bullet = list.firstMatch(in: plain, range: content) {
                let style = NSMutableParagraphStyle()
                style.lineSpacing = 3
                style.headIndent = CGFloat(15 + min(40, offset - i) * 4)
                output.addAttribute(.paragraphStyle, value: style, range: range)
                output.addAttributes([.foregroundColor: accent, .font: NSFont.boldSystemFont(ofSize: 15)], range: NSRange(location: offset, length: bullet.range.length))
            }
            if content.length > 8192 { continue }
            inlineStyles(output, range: NSRange(location: offset, length: content.length), size: size, hidden: &hidden)
        }
        collect(to: source.length)
        return Self(attributed: result, offsets: offsets, sourceLength: source.length)
    }

    private static func inlineStyles(_ output: NSMutableAttributedString, range: NSRange, size: CGFloat, hidden: inout IndexSet) {
        let source = output.mutableString
        let plain = source.substring(with: range)
        for token in inline.matches(in: plain, range: NSRange(location: 0, length: range.length)) {
            let tokenRange = NSRange(location: range.location + token.range.location, length: token.range.length)
            let value = source.substring(with: tokenRange)
            var edge = 1
            if value.hasPrefix("`") {
                output.addAttributes([.font: code, .backgroundColor: accent.withAlphaComponent(0.13)], range: tokenRange)
            } else if value.hasPrefix("**") || value.hasPrefix("__") {
                edge = 2
                output.addAttribute(.font, value: NSFont.boldSystemFont(ofSize: size), range: tokenRange)
            } else if value.hasPrefix("~~") {
                edge = 2
                output.addAttribute(.strikethroughStyle, value: NSUnderlineStyle.single.rawValue, range: tokenRange)
            } else if value.hasPrefix("[") {
                output.addAttribute(.foregroundColor, value: NSColor.linkColor, range: tokenRange)
                continue
            } else {
                output.addAttribute(.font, value: NSFontManager.shared.convert(.systemFont(ofSize: size), toHaveTrait: .italicFontMask), range: tokenRange)
            }
            for start in [tokenRange.location, NSMaxRange(tokenRange) - edge] {
                hidden.insert(integersIn: start..<(start + edge))
            }
        }
    }
}
