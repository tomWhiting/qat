import AppKit

@MainActor
enum ReaderTypography {
    static var family: String { UserDefaults.standard.string(forKey: "readerFontFamily") ?? "Palatino" }
    static var size: CGFloat {
        let value = UserDefaults.standard.double(forKey: "readerFontSize")
        return value.isFinite && value > 0 ? min(28, max(11, value)) : 16
    }

    static func font(_ size: CGFloat, bold: Bool = false, italic: Bool = false) -> NSFont {
        let face = family
        let manager = NSFontManager.shared
        let body = (face == "System" ? nil : manager.font(withFamily: face, traits: [], weight: 5, size: size))
            ?? NSFont.systemFont(ofSize: size)
        if bold { return manager.convert(body, toHaveTrait: .boldFontMask) }
        if italic { return manager.convert(body, toHaveTrait: .italicFontMask) }
        return body
    }
}

// TextKit sizes these surfaces with their paragraphs as the reader resizes.
// Drawing underneath the glyphs leaves temporary playback marks and selections intact.
private final class CodeSurface: NSTextBlock {
    override func drawBackground(withFrame rect: NSRect, in view: NSView, characterRange: NSRange,
                                 layoutManager: NSLayoutManager) {
        let path = NSBezierPath(roundedRect: rect.insetBy(dx: 0.5, dy: 2), xRadius: 9, yRadius: 9)
        NSColor.labelColor.withAlphaComponent(0.055).setFill()
        path.fill()
        NSColor.labelColor.withAlphaComponent(0.10).setStroke()
        path.lineWidth = 0.7
        path.stroke()
    }
}

private final class GridSurface: NSTextTable {
    var lastRow = 0

    override func drawBackground(for block: NSTextTableBlock, withFrame rect: NSRect, in view: NSView,
                                 characterRange: NSRange, layoutManager: NSLayoutManager) {
        let row = block.startingRow
        let radius = min(8, rect.height / 2, rect.width / 2)
        // Keep the four outer corners round and internal joints square.
        var shape = rect
        if block.startingColumn > 0 { shape.origin.x -= radius; shape.size.width += radius }
        if block.startingColumn + 1 < numberOfColumns { shape.size.width += radius }
        if row != 0 { shape.origin.y -= radius; shape.size.height += radius }
        if row != lastRow { shape.size.height += radius }
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        NSBezierPath(rect: rect).addClip()
        let path = NSBezierPath(roundedRect: shape, xRadius: radius, yRadius: radius)
        let color = row == 0 ? NSColor.systemTeal.withAlphaComponent(0.16)
            : NSColor.labelColor.withAlphaComponent(row.isMultiple(of: 2) ? 0.06 : 0.028)
        color.setFill()
        path.fill()
        path.addClip()
        NSColor.labelColor.withAlphaComponent(0.13).setStroke()
        let rules = NSBezierPath(rect: rect)
        rules.lineWidth = 0.6
        rules.stroke()
    }
}

private final class Diagram: NSTextAttachment {
    override func attachmentBounds(for textContainer: NSTextContainer?, proposedLineFragment line: NSRect,
                                   glyphPosition: NSPoint, characterIndex: Int) -> NSRect {
        let size = bounds.size
        guard size.width > 0, line.width > 0 else { return bounds }
        let scale = min(1, max(1, line.width - 4) / size.width)
        return NSRect(x: 0, y: 0, width: size.width * scale, height: size.height * scale)
    }
}

/// Keep a source position for each displayed UTF-16 unit. Hidden syntax
/// never changes the document used by playback, saved notes or rewriting.
@MainActor
struct ReaderMarkdown {
    let attributed: NSAttributedString
    private let offsets: [Int]
    private let sourceLength: Int
    private var diagrams: [Int: Int] = [:] // display attachment index → exclusive source end

    func source(_ r: NSRange) -> NSRange {
        guard !offsets.isEmpty, r.length > 0, NSMaxRange(r) <= offsets.count else { return r }
        let first = offsets[r.location]
        // AppKit terminates each table cell with a paragraph break, even
        // when the last source cell runs right up to the end of the document.
        let last = NSMaxRange(r) - 1
        let end = min(sourceLength, diagrams[last] ?? (offsets[last] + 1))
        return NSRange(location: first, length: end - first)
    }

    func display(_ r: NSRange) -> NSRange? {
        // Empty fenced blocks have source bytes but no selectable glyphs.
        // Only the large-document plain-text fallback is an identity map.
        guard !offsets.isEmpty else { return attributed.length == sourceLength ? r : nil }
        func lower(_ target: Int) -> Int {
            var lo = 0, hi = offsets.count
            while lo < hi {
                let mid = (lo + hi) / 2
                if offsets[mid] < target { lo = mid + 1 } else { hi = mid }
            }
            return lo
        }
        var start = lower(r.location)
        if let end = diagrams[start - 1], r.location < end { start -= 1 }
        let end = lower(NSMaxRange(r))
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

    private static func table(_ src: NSString, at start: Int, bodyColor:NSColor, accent:NSColor, remaining: inout Int,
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
        let grid = GridSurface()
        grid.lastRow = rows.count - 1
        grid.numberOfColumns = columns
        grid.layoutAlgorithm = .fixedLayoutAlgorithm
        grid.collapsesBorders = true
        grid.setContentWidth(100, type: .percentageValueType)
        let point = max(11, ReaderTypography.size - 1)
        let headingFont = ReaderTypography.font(point, bold: true)
        let cellFont = ReaderTypography.font(point)
        for (r, data) in rows.enumerated() {
            for (c, range) in data.cells.enumerated() {
                let cell = NSTextTableBlock(table: grid, startingRow: r, rowSpan: 1, startingColumn: c, columnSpan: 1)
                cell.setContentWidth(100 / CGFloat(columns), type: .percentageValueType)
                cell.setWidth(6, type: .absoluteValueType, for: .padding)
                let paragraph = NSMutableParagraphStyle()
                paragraph.textBlocks = [cell]
                let align = src.substring(with: rule.cells[c])
                if align.hasSuffix(":") { paragraph.alignment = align.hasPrefix(":") ? .center : .right }
                let value = NSMutableAttributedString(string: src.substring(with: range) + "\n", attributes: [
                    .font: r == 0 ? headingFont : cellFont,
                    .foregroundColor: bodyColor, .paragraphStyle: paragraph
                ])
                var hidden = IndexSet()
                inlineStyles(value, range: NSRange(location: 0, length: range.length), size: point, hidden: &hidden, accent:accent)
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
    private static func code(_ size: CGFloat) -> NSFont {
        .monospacedSystemFont(ofSize: max(11, size * 0.87), weight: .regular)
    }
    private static let muted = NSColor.secondaryLabelColor

    static func style(_ text: String, bodyColor:NSColor = .labelColor, accent:NSColor = .systemTeal) -> ReaderMarkdown {
        let point = ReaderTypography.size
        let mono = code(point)
        let body = NSMutableParagraphStyle()
        body.lineSpacing = 3.5
        let output = NSMutableAttributedString(string: text, attributes: [
            .font: ReaderTypography.font(point), .foregroundColor: bodyColor,
            .paragraphStyle: body
        ])
        // Large history entries can still be opened and selected immediately.
        guard text.utf8.count <= 262144 else { return Self(attributed: output, offsets: [], sourceLength: output.length) }
        let source = text as NSString
        let result = NSMutableAttributedString()
        var offsets = [Int](), hidden = IndexSet()
        var i = 0, remaining = 12000, start = 0, skipUntil = 0
        var images = [Int: Int]()
        var imageBudget = 8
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
            remaining -= 1
            if clean.hasPrefix("```") || clean.hasPrefix("~~~") {
                let marker = plain.prefix(while: { $0 == plain.first })
                let language = plain.dropFirst(marker.count).split(whereSeparator: \.isWhitespace).first?.lowercased() ?? ""
                let from = end
                var to = from, closed = false, fenceEnd = from
                while end < source.length {
                    to = end
                    source.getLineStart(nil, end: &end, contentsEnd: &fenceEnd, for: NSRange(location: to, length: 0))
                    let candidate = source.substring(with: NSRange(location: to, length: fenceEnd - to))
                        .trimmingCharacters(in: .whitespaces)
                    if candidate.hasPrefix(marker), candidate.allSatisfy({ $0 == marker.first }) {
                        closed = true
                        break
                    }
                }
                if !closed { to = end }
                let codeRange = NSRange(location: from, length: to - from)
                if closed, language == "mermaid", imageBudget > 0, codeRange.length <= 8192 {
                    imageBudget -= 1
                    if let image = Mermaid.render(source.substring(with: codeRange)) {
                        collect(to: i)
                        let attachment = Diagram()
                        attachment.image = image
                        attachment.bounds = NSRect(origin: .zero, size: image.size)
                        result.append(NSAttributedString(attachment: attachment))
                        images[offsets.count] = fenceEnd
                        offsets.append(i)
                        start = fenceEnd
                        continue
                    }
                }
                let block = CodeSurface()
                block.setWidth(10, type: .absoluteValueType, for: .padding)
                block.setContentWidth(100, type: .percentageValueType)
                let style = NSMutableParagraphStyle()
                style.textBlocks = [block]
                style.lineSpacing = 2
                output.addAttributes([.font: mono, .paragraphStyle: style],
                                     range: NSRange(location: i, length: end - i))
                if closed {
                    hidden.insert(integersIn: i..<from)
                    hidden.insert(integersIn: to..<end)
                } else {
                    // While streaming, keep an incomplete opener visible.
                    output.addAttribute(.foregroundColor, value: muted, range: range)
                }
                CodeInk.highlight(language, output, codeRange, budget: &remaining)
                continue
            }
            if i >= skipUntil, line.contains("|"), i < end, end < source.length {
                let cells = NSMutableAttributedString()
                var locations = [Int]()
                if let next = table(source, at: i, bodyColor:bodyColor, accent:accent, remaining: &remaining, skipUntil: &skipUntil, output: cells, map: &locations) {
                    collect(to: i)
                    result.append(cells)
                    offsets += locations
                    end = next
                    start = next
                    continue
                }
            }
            let hashes = clean.prefix(while: { $0 == "#" }).count
            var size = point
            if (1...6).contains(hashes), clean.dropFirst(hashes).first == " " {
                size = point * [1.60, 1.36, 1.2, 1.10, 1, 1][hashes - 1]
                let style = NSMutableParagraphStyle()
                style.paragraphSpacingBefore = i == 0 ? 0 : 7
                style.paragraphSpacing = 4
                output.addAttributes([.font: ReaderTypography.font(size, bold: true), .paragraphStyle: style], range: range)
                hidden.insert(integersIn: offset..<(offset + hashes + 1))
            } else if clean.hasPrefix(">") {
                let style = NSMutableParagraphStyle()
                style.firstLineHeadIndent = 6
                style.headIndent = 19
                style.lineSpacing = 3
                output.addAttributes([.paragraphStyle: style, .foregroundColor: bodyColor,
                                      .font: ReaderTypography.font(point, italic: true)], range: range)
                hidden.insert(integersIn: offset..<(offset + (clean.hasPrefix("> ") ? 2 : 1)))
            } else if clean.hasPrefix("|") {
                output.addAttributes([.font: mono, .backgroundColor: accent.withAlphaComponent(0.065)], range: range)
            } else if let bullet = list.firstMatch(in: plain, range: content) {
                let style = NSMutableParagraphStyle()
                style.lineSpacing = 3
                style.headIndent = CGFloat(15 + min(40, offset - i) * 4)
                output.addAttribute(.paragraphStyle, value: style, range: range)
                output.addAttributes([.foregroundColor: accent, .font: ReaderTypography.font(point, bold: true)], range: NSRange(location: offset, length: bullet.range.length))
            }
            if content.length > 8192 { continue }
            inlineStyles(output, range: NSRange(location: offset, length: content.length), size: size, hidden: &hidden, accent:accent)
        }
        collect(to: source.length)
        return Self(attributed: result, offsets: offsets, sourceLength: source.length, diagrams: images)
    }

    private static func inlineStyles(_ output: NSMutableAttributedString, range: NSRange, size: CGFloat, hidden: inout IndexSet, accent:NSColor) {
        let source = output.mutableString
        let plain = source.substring(with: range)
        for token in inline.matches(in: plain, range: NSRange(location: 0, length: range.length)) {
            let tokenRange = NSRange(location: range.location + token.range.location, length: token.range.length)
            let value = source.substring(with: tokenRange)
            var edge = 1
            if value.hasPrefix("`") {
                output.addAttributes([.font: code(size), .backgroundColor: accent.withAlphaComponent(0.13)], range: tokenRange)
            } else if value.hasPrefix("**") || value.hasPrefix("__") {
                edge = 2
                output.addAttribute(.font, value: ReaderTypography.font(size, bold: true), range: tokenRange)
            } else if value.hasPrefix("~~") {
                edge = 2
                output.addAttribute(.strikethroughStyle, value: NSUnderlineStyle.single.rawValue, range: tokenRange)
            } else if value.hasPrefix("[") {
                output.addAttribute(.foregroundColor, value: NSColor.linkColor, range: tokenRange)
                continue
            } else {
                output.addAttribute(.font, value: ReaderTypography.font(size, italic: true), range: tokenRange)
            }
            for start in [tokenRange.location, NSMaxRange(tokenRange) - edge] {
                hidden.insert(integersIn: start..<(start + edge))
            }
        }
    }
}

/// Colour is a presentation hint. Unsupported languages keep their exact
/// source and get only common token classes. No code is evaluated.
@MainActor
private enum CodeInk {
    private static func ink(_ light: Int, _ dark: Int) -> NSColor {
        NSColor(name: nil) { appearance in
            let rgb = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light
            return NSColor(srgbRed: CGFloat(rgb >> 16) / 255, green: CGFloat(rgb >> 8 & 255) / 255,
                           blue: CGFloat(rgb & 255) / 255, alpha: 1)
        }
    }
    private static let keyword = ink(0x853688, 0xf1a4de)
    private static let literal = ink(0x20643c, 0xa4d995)
    private static let number = ink(0xa3461b, 0xffba8a)
    private static let call = ink(0x214f9a, 0x99bdf8)
    private static let type = ink(0x05636a, 0x78d2d7)
    private static let comment = ink(0x586274, 0xb1b8c7)
    private static let variable = ink(0xa53550, 0xf499a6)

    private static let words: Set<String> = Set("""
        as async await break case catch class const continue def defer do else enum extension false final fn
        for from func fun function go guard if impl import in interface is lambda let match mod module mut
        new nil none null of package private protected pub public raise repeat return self static struct
        switch then throw throws trait true try type typealias use var where while with yield export macro
        select distinct as create table index and or not join on inner outer left right having by order
        group limit desc asc update set delete insert values into primary key end when like union all count
        elif fi done esac local echo exit pass except finally nonlocal typeof consteval
        """.split(whereSeparator: \.isWhitespace).map(String.init))
    private static let types: Set<String> = ["int", "bool", "str", "char", "void", "float", "long", "double",
        "string", "number", "usize", "u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64", "f32", "f64"]

    private static func tokens(_ comments: String) -> NSRegularExpression {
        let literals = #""(?:[^"\\\r\n]|\\.)*"|'(?:[^'\\\r\n]|\\.)*'|`[^`\r\n]*`"#
        let names = #"0[xX][a-fA-F0-9_]+|[0-9][0-9_]*(?:\.[0-9_]+)?|[$@]?[\p{L}_][\p{L}\p{N}_]*"#
        return try! NSRegularExpression(pattern: comments + "|" + literals + "|" + names)
    }
    private static let slash = tokens(#"//[^\r\n]*|/\*[\s\S]*?(?:\*/|\z)"#)
    private static let hash = tokens("#[^\\r\\n]*")
    private static let dash = tokens(#"--[^\r\n]*|/\*[\s\S]*?(?:\*/|\z)"#)
    private static let general = tokens(#"//[^\r\n]*|#[^\r\n]*|--[^\r\n]*"#)
    private static let hints: Set<String> = ["sh", "bash", "zsh", "shell", "py", "python", "rb", "ruby", "yaml", "yml", "toml", "r"]

    static func highlight(_ language: String, _ output: NSMutableAttributedString, _ range: NSRange,
                          budget: inout Int) {
        guard range.length > 0, budget > 0 else { return }
        let style = hints.contains(language) ? hash : ["sql", "sqlite", "lua"].contains(language) ? dash :
            language.isEmpty ? general : slash
        let plain = output.mutableString.substring(with: range)
        let src = plain as NSString
        var remaining = budget
        style.enumerateMatches(in: plain, range: NSRange(location: 0, length: src.length)) { match, _, stop in
            guard let r = match?.range, remaining > 0 else { stop.pointee = true; return }
            remaining -= 1
            let first = src.character(at: r.location)
            var next = NSMaxRange(r)
            while next < src.length && [9,32].contains(src.character(at: next)) { next += 1 }
            let after = next < src.length ? src.character(at: next) : 0
            let color: NSColor
            switch first {
            case 35, 45, 47: color = comment
            case 34, 39, 96: color = after == 58 ? type : literal
            case 48...57: color = number
            case 36, 64: color = variable
            default:
                let token = src.substring(with: r)
                if words.contains(token.lowercased()) { color = keyword }
                else if after == 40 { color = call }
                else if after == 58 || types.contains(token) || token.first?.isUppercase == true { color = type }
                else { return }
            }
            output.addAttribute(.foregroundColor, value: color,
                                range: NSRange(location: range.location + r.location, length: r.length))
        }
        budget = remaining
    }
}
