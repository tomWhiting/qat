import AppKit

@main @MainActor
struct ReaderMarkup {
    static func main() {
        var failed = 0
        func check(_ valid: Bool, _ name: String) {
            print(valid ? "PASS" : "FAIL", name)
            if !valid { failed += 1 }
        }
        let source = "# Heading\r\n\r\nPlace | Fruit\r\n--- | ---\r\nHere | 🍊"
        let page = ReaderMarkdown.style(source)
        let visible = page.attributed.string as NSString
        check(visible.hasPrefix("Heading") && !visible.contains("|"), "heading and table syntax hidden")
        for word in ["Heading", "Fruit", "Here", "🍊"] {
            let raw = (source as NSString).range(of: word)
            let shown = visible.range(of: word)
            check(shown.location != NSNotFound && page.display(raw) == shown && page.source(shown) == raw,
                  "round trip " + word)
        }
        check(page.source(NSRange(location: visible.length - 1, length: 1)).length == 0,
              "synthetic final break has no source character")
        let full = page.source(NSRange(location: 0, length: visible.length))
        check(NSMaxRange(full) == source.utf16.count, "whole display ends at source boundary")
        check(ReaderMarkdown.style("*value_").attributed.string == "*value_", "literal mismatched emphasis")
        check(ReaderMarkdown.style("**one** _two_ *three*").attributed.string == "one two three", "paired emphasis")
        let literal = "```\n# literal | *literal*\n```"
        let code = ReaderMarkdown.style(literal)
        let rendered = code.attributed.string
        check(rendered == "# literal | *literal*\n", "only the two fence lines disappear")
        let body = (literal as NSString).range(of: rendered)
        let span = NSRange(location: 0, length: rendered.utf16.count)
        check(code.source(span) == body && code.display(body) == span, "literal code body maps to original")
        check(code.display(NSRange(location: 0, length: 3)) == nil, "hidden opening fence")
        let oversized = String(repeating: "| --- | --- |\n", count: 1026)
        let start = ContinuousClock.now
        let fallback = ReaderMarkdown.style(oversized)
        print("Oversized table", start.duration(to: .now))
        check(fallback.attributed.string == oversized, "oversized table stays literal throughout")
        if failed > 0 { exit(1) }
    }
}
