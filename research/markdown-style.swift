// Swift 6, ReaderMarkdown.swift plus Mermaid.swift. Synthetic input only.
import AppKit

@main @MainActor
struct MarkdownStyle {
    static func main() {
        var failed = 0
        func check(_ valid: Bool, _ message: String) {
            if !valid { failed += 1; print("FAIL", message) }
        }
        func colour(_ token: String, in document: ReaderMarkdown) -> NSColor? {
            let r = (document.attributed.string as NSString).range(of: token)
            guard r.location != NSNotFound else { return nil }
            return document.attributed.attribute(.foregroundColor, at: r.location, effectiveRange: nil) as? NSColor
        }
        let examples = [
            ("rs", "fn", "fn garden() -> u32 { 42 } // 風", "//"),
            ("swift", "let", "let café = 42 // 🍃", "//"),
            ("js", "return", "return {word: '42'} // test", "//"),
            ("python", "def", "def garden(): return 42 # café", "#"),
            ("sql", "SELECT", "SELECT 42 FROM garden -- test", "--"),
            ("bash", "then", "if [ -n 42 ]; then exit; fi # test", "#"),
            ("", "func", "func garden() { seed(42) } // test", "//")
        ]
        for (language, key, content, comment) in examples {
            let source = "~~~\(language)\r\n\(content)\r\n~~~"
            let page = ReaderMarkdown.style(source)
            let attr = page.attributed
            check(attr.string.utf8.elementsEqual((content + "\r\n").utf8), language + " literal text")
            let r = (source as NSString).range(of: key)
            let shown = (attr.string as NSString).range(of: key)
            check(page.display(r) == shown && page.source(shown) == r, language + " source")
            let style = attr.attribute(.paragraphStyle, at: shown.location, effectiveRange: nil) as? NSParagraphStyle
            check(style?.textBlocks.first != nil, language + " rounded block")
            let font = attr.attribute(.font, at: shown.location, effectiveRange: nil) as! NSFont
            check(font.isFixedPitch, language + " code font")
            let colors = [key, "42", comment].compactMap { colour($0, in: page) }
            check(Set(colors).count == 3, language + " syntax")
        }
        let g = ReaderMarkdown.style("```json\n{\"value\": \"https://example.com\"}\n```")
        check(colour("value", in: g) != colour("example", in: g), "JSON keys and values")
        let mixed = "# 草\n\nA | B\n--- | ---\n🍃 | **wind**\n\n```sh\nls -lah\n```\n🌳"
        let page = ReaderMarkdown.style(mixed)
        for word in ["草","🍃","wind","ls","🌳"] {
            let r = (mixed as NSString).range(of: word)
            let shown = (page.attributed.string as NSString).range(of: word)
            check(page.display(r) == shown && page.source(shown) == r, "mixed source " + word)
        }
        let diagram = "```mermaid\r\nflowchart LR\r\nA[Walk] --> B[Talk] --> C[Listen]\r\n```"
        let source = "🌱\r\n\(diagram)\r\nNext"
        let graph = ReaderMarkdown.style(source)
        let icon = (graph.attributed.string as NSString).range(of: "\u{fffc}")
        let full = (source as NSString).range(of: diagram)
        let middle = (source as NSString).range(of: "Talk")
        check(icon.length == 1 && graph.display(full) == icon && graph.display(middle) == icon &&
              graph.source(icon) == full, "diagram stands for the complete source block")
        let after = (source as NSString).range(of: "Next")
        check(graph.display(after) == (graph.attributed.string as NSString).range(of: "Next"), "post-diagram range")
        if icon.length == 1, let image = graph.attributed.attribute(.attachment, at: icon.location,
                                                                    effectiveRange: nil) as? NSTextAttachment {
            let rect = image.attachmentBounds(for: nil, proposedLineFragment: NSRect(x: 0, y: 0, width: 144, height: 18),
                                              glyphPosition: .zero, characterIndex: icon.location)
            check(rect.width > 0 && rect.width <= 144 && rect.height > 0 &&
                  abs(rect.width / rect.height - image.bounds.width / image.bounds.height) < 0.001,
                  "diagram scales proportionally")
        } else { check(false, "image attachment") }
        let repeated = ReaderMarkdown.style(String(repeating: diagram + "\n", count: 9))
        check(repeated.attributed.string.filter { $0 == "\u{fffc}" }.count == 8 &&
              repeated.attributed.string.contains("A[Walk]"), "diagram limit and literal fallback")
        let unsupported = ReaderMarkdown.style("```mermaid\nnot a diagram\n```")
        check(unsupported.attributed.string == "not a diagram\n", "unrecognised diagram")
        let unfinished = "```swift\n// Not closed"
        check(ReaderMarkdown.style(unfinished).attributed.string == unfinished, "streaming fence")
        let empty = ReaderMarkdown.style("```swift\n```")
        check(empty.attributed.length == 0 && empty.display(NSRange(location: 0, length: 3)) == nil,
              "empty fence has no highlightable glyphs")
        let huge = String(repeating:"X",count:262145)
        let plain = ReaderMarkdown.style(huge)
        check(plain.attributed.string == huge, "large input fallback")
        if failed != 0 { exit(1) }
        print("Code styles and mixed-source mapping passed.")
    }
}
