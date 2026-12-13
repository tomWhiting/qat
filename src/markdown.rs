//! Markdown, rendered for reading in the manner of termimad: markers hidden,
//! headings and emphasis styled, fenced code highlighted in its own language.

use std::io::{self, Write};

use qat_source::lines::{End, Fragment};

use crate::highlight::{Highlighter, Tokens};
use crate::out::Out;
use crate::style::{ITALIC, Style, theme};

mod fence;
mod ticks;
#[cfg(test)]
std::thread_local! {
    static PROBES: std::cell::Cell<usize> = const {std::cell::Cell::new(0)};
}
pub use fence::Closer;
use fence::Scan;

/// An open code fence.
#[derive(Clone, Copy)]
struct Fence {
    marker: u8,
    len: usize,
    code: Option<Highlighter>,
}

/// Renders Markdown one line at a time.
#[derive(Clone)]
pub struct Markdown {
    fence: Option<Fence>,
    scan: Scan,
}

/// How deeply inline spans may nest before the rest is shown as written.
const MAX_NESTING: u8 = 8;

enum Content {
    Nested(usize),
    Delimiter,
    PlainCode,
    Prose,
}

fn consumed(part: &Fragment<'_>) -> usize {
    part.bytes.len() - usize::from(part.end == End::Open && part.bytes.ends_with(b"\r"))
}

struct Discard;

impl Tokens for Discard {
    fn paint(&mut self, _: Style, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
}

impl Markdown {
    pub const fn new() -> Self {
        Self {
            fence: None,
            scan: Scan::Indent,
        }
    }

    /// Render a whole line or a bounded window of an oversized line.
    /// Unresolved prose stays literal through the next physical line end.
    ///
    /// # Errors
    /// Fails on a write error or if a fence length cannot be represented.
    pub fn fragment<W: Write>(
        &mut self,
        part: &Fragment<'_>,
        width: usize,
        out: &mut Out<W>,
    ) -> io::Result<usize> {
        let whole = part.starts_line && part.end != End::Open;
        let line = part.bytes;
        // Leave a provisional CR in the input window until LF or EOF is known.
        let consumed = consumed(part);
        let text = match part.end {
            End::CrLf => line.strip_suffix(b"\r\n").unwrap_or(line),
            End::Lf => line.strip_suffix(b"\n").unwrap_or(line),
            End::Open | End::Eof => &line[..consumed],
        };

        match self.lex(part, text, out)? {
            Content::Nested(used) => return Ok(used),
            Content::Delimiter => out.paint(theme::FENCE, text)?,
            Content::PlainCode => out.paint(
                Style {
                    bg: None,
                    ..theme::INLINE_CODE
                },
                text,
            )?,
            Content::Prose if whole => {
                let indent = text.iter().take_while(|&&b| b == b' ').count();
                out.paint(Style::PLAIN, &text[..indent])?;
                Self::block(&text[indent..], width.saturating_sub(indent), out)?;
            }
            Content::Prose => out.paint(Style::PLAIN, text)?,
        }
        if matches!(part.end, End::Lf | End::CrLf) {
            out.paint(Style::PLAIN, b"\n")?;
        }
        Ok(consumed)
    }

    // Paint and semantic walks must consume exactly the same suffix and
    // leave interchangeable checkpoints, including inside a long line.
    fn lex(
        &mut self,
        part: &Fragment<'_>,
        text: &[u8],
        out: &mut impl Tokens,
    ) -> io::Result<Content> {
        if part.starts_line {
            self.scan = Scan::begin(self.fence.as_ref());
        }
        let complete = part.end != End::Open;
        let whole = part.starts_line && complete;
        // Until the last byte a possible closer can still be code.
        if !whole && let Some(code) = self.fence.as_mut().and_then(|f| f.code.as_mut()) {
            let used = code.fragment(part, out)?;
            self.scan.push(&text[..used.min(text.len())])?;
            if complete {
                self.scan.finish(&mut self.fence);
            }
            return Ok(Content::Nested(used));
        }
        let fenced = self.fence.is_some();
        self.scan.push(text)?;
        let delimiter = complete && self.scan.finish(&mut self.fence);
        if whole && delimiter {
            return Ok(Content::Delimiter);
        }
        if !fenced {
            return Ok(Content::Prose);
        }
        if let Some(code) = self.fence.as_mut().and_then(|f| f.code.as_mut()) {
            code.line(part.bytes, out)?;
            return Ok(Content::Nested(part.bytes.len()));
        }
        Ok(Content::PlainCode)
    }

    pub(crate) const fn continues_comment(&self) -> bool {
        matches!(self.fence, Some(Fence { code: Some(code), .. }) if code.continues_comment())
    }

    /// Search supplies fragments without row terminators and preflights
    /// split closing lines. Their speculative code tokens must stay hidden.
    pub(crate) fn comments(
        &mut self,
        part: &Fragment<'_>,
        closing: bool,
        out: &mut impl Tokens,
    ) -> io::Result<usize> {
        let n = consumed(part);
        let text = &part.bytes[..n];
        let content = if closing {
            self.lex(part, text, &mut Discard)?
        } else {
            self.lex(part, text, out)?
        };
        let used = match content {
            Content::Nested(used) => used,
            _ => n,
        };
        if closing {
            out.paint(Style::PLAIN, &part.bytes[..used])?;
        }
        Ok(used)
    }

    /// Renders a line outside any fence, its indentation already written.
    fn block<W: Write>(body: &[u8], width: usize, out: &mut Out<W>) -> io::Result<()> {
        let hashes = body.iter().take_while(|&&b| b == b'#').count();
        if (1..=6).contains(&hashes) && (body.len() == hashes || body[hashes] == b' ') {
            let title = body[hashes..].trim_ascii();
            // A closing run of `#`s is decoration, if a space sets it apart.
            let bare =
                &title[..title.len() - title.iter().rev().take_while(|&&b| b == b'#').count()];
            let title = if bare.is_empty() || bare.ends_with(b" ") {
                bare.trim_ascii_end()
            } else {
                title
            };
            return heading(hashes, title, out);
        }

        if is_rule(body) {
            return out.repeat(theme::RULE, "─".as_bytes(), width.max(1));
        }

        if let Some(mut quote) = body.strip_prefix(b">") {
            out.paint(theme::QUOTE_MARK, "▐ ".as_bytes())?;
            while let Some(inner) = quote.trim_ascii_start().strip_prefix(b">") {
                out.paint(theme::QUOTE_MARK, "▐ ".as_bytes())?;
                quote = inner;
            }
            return inline(quote.trim_ascii_start(), theme::QUOTE, out, 0);
        }

        if let Some((bullet, rest)) = list_item(body) {
            out.paint(theme::BULLET, bullet)?;
            return inline(rest, Style::PLAIN, out, 0);
        }

        if body.first() == Some(&b'|') {
            return table_row(body, out);
        }

        inline(body, Style::PLAIN, out, 0)
    }
}

/// A heading, left-aligned like the rest of the text.
fn heading<W: Write>(level: usize, title: &[u8], out: &mut Out<W>) -> io::Result<()> {
    let style = match level {
        1 => theme::HEADING,
        2 => theme::HEADING_2,
        3 => theme::HEADING_MINOR,
        _ => theme::HEADING_MINOR.with(ITALIC),
    };
    inline(title, style, out, 0)
}

/// Whether `body` is a thematic break: three or more of one of `-*_`, with
/// optional spaces between.
fn is_rule(body: &[u8]) -> bool {
    let Some(&first) = body.first() else {
        return false;
    };
    matches!(first, b'-' | b'*' | b'_')
        && body.iter().all(|&b| b == first || b == b' ')
        && count(body, first) >= 3
}

/// How often `byte` occurs in `text`.
fn count(text: &[u8], byte: u8) -> usize {
    text.iter().fold(0, |n, &b| n + usize::from(b == byte))
}

/// Task-list boxes, and the glyphs drawn for them.
const TASKS: [(&[u8], &str); 3] = [(b"[ ] ", "☐ "), (b"[x] ", "☑ "), (b"[X] ", "☑ ")];

/// The bullet to show for a list item, and the item's text.
fn list_item(body: &[u8]) -> Option<(&[u8], &[u8])> {
    let (bullet, rest): (&[u8], &[u8]) = if let [b'-' | b'*' | b'+', b' ', rest @ ..] = body {
        ("• ".as_bytes(), rest)
    } else {
        // Ordered items keep their numbers, painted as bullets.
        let digits = body.iter().take_while(|b| b.is_ascii_digit()).count();
        let [b'.' | b')', b' ', rest @ ..] = &body[digits..] else {
            return None;
        };
        if !(1..=9).contains(&digits) {
            return None;
        }
        (&body[..digits + 2], rest)
    };
    let task = TASKS
        .iter()
        .find_map(|(box_, glyph)| Some((glyph.as_bytes(), rest.strip_prefix(*box_)?)));
    Some(task.unwrap_or((bullet, rest)))
}

/// A table row, with its pipes drawn as rules.
fn table_row<W: Write>(body: &[u8], out: &mut Out<W>) -> io::Result<()> {
    let is_separator = body.iter().all(|&b| matches!(b, b'|' | b'-' | b':' | b' '));
    if is_separator {
        let last = body.len() - 1;
        for (k, &b) in body.iter().enumerate() {
            let glyph = match b {
                b'|' if k == 0 => "├",
                b'|' if k == last => "┤",
                b'|' => "┼",
                b':' => "╌",
                _ => "─",
            };
            out.paint(theme::TABLE, glyph.as_bytes())?;
        }
        return Ok(());
    }
    for (k, cell) in body.split(|&b| b == b'|').enumerate() {
        if k > 0 {
            out.paint(theme::TABLE, "│".as_bytes())?;
        }
        inline(cell, Style::PLAIN, out, 0)?;
    }
    Ok(())
}

/// The index of the first `close` in `text[from..]` that can end a span:
/// not preceded by a space, and with something between it and the opener.
fn find_close(text: &[u8], from: usize, close: &[u8]) -> Option<usize> {
    let mut k = from + 1;
    while k + close.len() <= text.len() {
        #[cfg(test)]
        PROBES.set(PROBES.get() + 1);
        if text[k] == b'\\' {
            k += 2;
            continue;
        }
        if text[k..].starts_with(close) && !text[k - 1].is_ascii_whitespace() {
            // In a run like `***`, the span closes at the run's end.
            while text.get(k + close.len()) == Some(&close[0]) {
                k += 1;
            }
            return Some(k);
        }
        k += 1;
    }
    None
}

/// Renders inline spans: code, strong, emphasis, strikethrough and links.
fn inline<W: Write>(text: &[u8], base: Style, out: &mut Out<W>, depth: u8) -> io::Result<()> {
    let mut next_link = 0;
    let mut ticks = None;
    let mut exhausted = [[false; 2]; 3];
    let mut plain_from = 0;
    let mut i = 0;
    while i < text.len() {
        let b = text[i];
        let rest = &text[i..];
        let rendered = match b {
            b'\\' if rest.get(1).is_some_and(u8::is_ascii_punctuation) => {
                out.paint(base, &text[plain_from..i])?;
                out.paint(base, &rest[1..2])?;
                Some(2)
            }
            b'`' => {
                let width = ticks::width(rest);
                let end = i + width;
                let index = ticks.get_or_insert_with(|| ticks::Ticks::new(text));
                let Some((used, close)) = index.span(text, end, width) else {
                    i = end;
                    continue;
                };
                out.paint(base, &text[plain_from..end - used])?;
                let code = &text[end..close];
                let code = if code.len() > 2 && code.starts_with(b" ") && code.ends_with(b" ") {
                    &code[1..code.len() - 1]
                } else {
                    code
                };
                out.paint(base.under(theme::INLINE_CODE), code)?;
                Some(close + used - i)
            }
            b'*' | b'_' | b'~' if depth < MAX_NESTING => {
                let double = rest.get(1) == Some(&b);
                let delim = if double { &rest[..2] } else { &rest[..1] };
                let opens = rest
                    .get(delim.len())
                    .is_some_and(|c| !c.is_ascii_whitespace());
                // `snake_case` is not emphasis.
                let word_inside = b == b'_' && i > 0 && text[i - 1].is_ascii_alphanumeric();
                let style = match (b, double) {
                    (b'~', true) => Some(theme::STRUCK),
                    (b'~', false) => None,
                    (_, true) => Some(theme::STRONG),
                    (_, false) => Some(theme::EMPHASIS),
                };
                let kind = match b {
                    b'*' => 0,
                    b'_' => 1,
                    _ => 2,
                };
                let absent = &mut exhausted[kind][usize::from(double)];
                match style {
                    Some(style) if opens && !word_inside && !*absent => {
                        // Only a complete miss rules out this delimiter in
                        // the suffix. An empty pair says nothing about it.
                        let close = find_close(rest, delim.len() - 1, delim);
                        *absent = close.is_none();
                        close.filter(|&c| c > delim.len()).map(|close| {
                            out.paint(base, &text[plain_from..i])
                                .and_then(|()| {
                                    inline(
                                        &rest[delim.len()..close],
                                        base.under(style),
                                        out,
                                        depth + 1,
                                    )
                                })
                                .map(|()| close + delim.len())
                        })
                    }
                    _ => None,
                }
                .transpose()?
            }
            b'[' | b'!' if depth < MAX_NESTING && i >= next_link => {
                link(text, i, plain_from, base, out, depth, &mut next_link)?
            }
            _ => None,
        };
        if let Some(len) = rendered {
            i += len;
            plain_from = i;
        } else {
            i += 1;
        }
    }
    out.paint(base, &text[plain_from..])
}

/// Renders a `[text](url)` link or `![alt](src)` image at `text[i..]`, if
/// there is one, returning how many bytes it took.
fn link<W: Write>(
    text: &[u8],
    i: usize,
    plain_from: usize,
    base: Style,
    out: &mut Out<W>,
    depth: u8,
    next_link: &mut usize,
) -> io::Result<Option<usize>> {
    let rest = &text[i..];
    let image = rest[0] == b'!';
    let open = usize::from(image);
    if rest.get(open) != Some(&b'[') {
        return Ok(None);
    }
    // Every opener up to the first ']' shares its fate. Suppress only
    // link probes, so emphasis and escapes in a rejected label still render.
    let Some(label_end) = rest.iter().position(|&b| b == b']') else {
        *next_link = text.len();
        return Ok(None);
    };
    if rest.get(label_end + 1) != Some(&b'(') {
        *next_link = i + label_end + 1;
        return Ok(None);
    }
    let Some(url_len) = rest[label_end + 2..].iter().position(|&b| b == b')') else {
        *next_link = text.len();
        return Ok(None);
    };
    let url = &rest[label_end + 2..label_end + 2 + url_len];
    let label = &rest[open + 1..label_end];

    out.paint(base, &text[plain_from..i])?;
    if image {
        out.paint(theme::URL, "▣ ".as_bytes())?;
    }
    inline(label, base.under(theme::LINK), out, depth + 1)?;
    if !url.is_empty() && url != label {
        out.paint(base.under(theme::URL), b" <")?;
        out.paint(base.under(theme::URL), url)?;
        out.paint(base.under(theme::URL), b">")?;
    }
    Ok(Some(label_end + 3 + url_len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{BOLD, Depth, SGR_MAX, sgr};

    /// Renders `src` and marks each styled run as `<name>text</>`.
    fn marked(src: &str) -> String {
        let mut out = Box::new(Out::new(Vec::new(), Depth::TrueColor));
        let mut md = Markdown::new();
        let mut input = src.as_bytes();
        let mut buffer = [0; crate::reader::CHUNK];
        let len = qat_source::stream::read(&mut input, &mut buffer).expect("read in-memory input");
        let mut windows = qat_source::stream::Windows::new(&mut buffer, len).expect("window");
        while windows
            .visit(&mut input, |part| md.fragment(part, 20, &mut out))
            .expect("write to memory")
        {}
        out.reset().expect("write to memory");
        let raw = String::from_utf8(out.into_inner()).expect("UTF-8");
        let names = [
            (theme::HEADING, "h1"),
            (theme::HEADING_2, "h2"),
            (theme::HEADING_MINOR, "h3"),
            (theme::HEADING_MINOR.with(ITALIC), "h4"),
            (theme::BULLET, "bullet"),
            (theme::QUOTE_MARK, "mark"),
            (theme::QUOTE, "quote"),
            (theme::RULE, "rule"),
            (theme::INLINE_CODE, "code"),
            (theme::STRONG, "b"),
            (Style::PLAIN.with(ITALIC), "i"),
            (Style::PLAIN.with(BOLD | ITALIC), "bi"),
            (theme::STRUCK, "s"),
            (theme::LINK, "link"),
            (theme::URL, "url"),
            (theme::KEYWORD, "kw"),
            (theme::FUNCTION, "fn"),
            (theme::PUNCT, "p"),
            (theme::HEADING.under(theme::INLINE_CODE), "h1code"),
        ];
        let mut result = String::new();
        let mut open = false;
        for (k, seg) in raw.split('\x1b').enumerate() {
            if k == 0 {
                result.push_str(seg);
                continue;
            }
            let m = seg.find('m').expect("SGR ends in m");
            let code = &seg[..=m];
            if open {
                result.push_str("</>");
                open = false;
            }
            if code != "[0m" {
                let name = names
                    .iter()
                    .find(|(s, _)| {
                        let mut buf = [0; SGR_MAX];
                        let len = sgr(*s, Depth::TrueColor, &mut buf);
                        buf[1..len] == *code.as_bytes()
                    })
                    .map_or("?", |(_, n)| n);
                result.push('<');
                result.push_str(name);
                result.push('>');
                open = true;
            }
            result.push_str(&seg[m + 1..]);
        }
        result
    }

    #[test]
    fn headings_hide_their_hashes() {
        assert_eq!(marked("# Title\n"), "<h1>Title</>\n");
        assert_eq!(
            marked("## Sub ##\n### Three\n#### Four"),
            "<h2>Sub</>\n<h3>Three</>\n<h4>Four</>"
        );
        assert_eq!(marked("#hashtag"), "#hashtag");
    }

    #[test]
    fn heading_with_code() {
        assert_eq!(marked("# `x`"), "<h1code>x</>");
        assert_eq!(marked("# C#"), "<h1>C#</>");
        assert_eq!(marked("# #"), "");
    }

    #[test]
    fn emphasis() {
        assert_eq!(
            marked("a **b** *c* _d_ ~~e~~ ***f***"),
            "a <b>b</> <i>c</> <i>d</> <s>e</> <bi>f</>"
        );
    }

    #[test]
    fn not_emphasis() {
        assert_eq!(
            marked("snake_case_name 2 * 3 * 4 **"),
            "snake_case_name 2 * 3 * 4 **"
        );
        assert_eq!(marked("a ** b"), "a ** b");
        assert_eq!(marked("\\*x\\*"), "*x*");
    }

    #[test]
    fn failed_emphasis_lookups_have_linear_work() {
        for token in [" *x", " _x", " ~~x"] {
            let text = token.repeat(512);
            PROBES.set(0);
            assert_eq!(marked(&text), text);
            assert!(
                PROBES.get() <= text.len() * 3,
                "{} candidates",
                PROBES.get()
            );
        }
    }

    #[test]
    fn unmatched_ticks_have_linear_work() {
        let text = format!("x{}{}", "`".repeat(512), "y".repeat(1024));
        PROBES.set(0);
        assert_eq!(marked(&text), text);
        assert!(
            PROBES.get() <= text.len() * 3,
            "{} candidates",
            PROBES.get()
        );
        assert_eq!(marked("x```a`b``"), "x`<code>a`b</>");
    }

    #[test]
    fn inline_code_is_literal() {
        assert_eq!(
            marked("use `a *b*` and ``x`y``"),
            "use <code>a *b*</> and <code>x`y</>"
        );
        assert_eq!(marked("`unclosed"), "`unclosed");
    }

    #[test]
    fn lists_and_tasks() {
        assert_eq!(
            marked("- a\n  * b\n- [ ] c\n- [x] d\n"),
            "<bullet>• </>a\n  <bullet>• </>b\n<bullet>☐ </>c\n<bullet>☑ </>d\n"
        );
        assert_eq!(
            marked("1. one\n10) ten"),
            "<bullet>1. </>one\n<bullet>10) </>ten"
        );
        assert_eq!(marked("2. [x] done"), "<bullet>☑ </>done");
    }

    #[test]
    fn quotes() {
        assert_eq!(
            marked("> a *b*\n>> c"),
            "<mark>▐ </><quote>a b</>\n<mark>▐ ▐ </><quote>c</>"
        );
    }

    #[test]
    fn rules() {
        assert_eq!(marked("---\n"), format!("<rule>{}</>\n", "─".repeat(20)));
        assert_eq!(marked("- - -"), format!("<rule>{}</>", "─".repeat(20)));
        assert_eq!(marked("--"), "--");
    }

    #[test]
    fn links_and_images() {
        assert_eq!(
            marked("see [docs](https://x.y) now"),
            "see <link>docs</><url> <https://x.y></> now"
        );
        assert_eq!(
            marked("![alt](a.png)"),
            "<url>▣ </><link>alt</><url> <a.png></>"
        );
        assert_eq!(marked("[a] (b) [c"), "[a] (b) [c");
    }

    #[test]
    fn unmatched_openers_rule_out_the_entire_suffix() {
        let input = [b'['; 16_384];
        let mut out = Out::new(io::sink(), Depth::None);
        let mut next = 0;
        let found = link(&input, 0, 0, Style::PLAIN, &mut out, 0, &mut next).expect("sink");
        assert_eq!(found, None);
        assert_eq!(next, input.len());
    }

    #[test]
    fn rejected_labels_keep_inline_formatting_and_later_links() {
        assert_eq!(
            marked("[[*a*] [ok](url)"),
            "[[<i>a</>] <link>ok</><url> <url></>"
        );
        assert_eq!(
            marked("!![x] [[bad] ![alt](img)"),
            "!![x] [[bad] <url>▣ </><link>alt</><url> <img></>"
        );
    }

    #[test]
    fn fenced_code_is_highlighted() {
        assert_eq!(
            marked("```rust\nfn a() {}\n```\n*x*"),
            "<mark>```rust</>\n<kw>fn</> <fn>a</><p>()</> <p>{}</>\n<mark>```</>\n<i>x</>"
        );
    }

    #[test]
    fn fence_contents_are_not_markdown() {
        let out = marked("~~~\n# not a heading\n~~~~\n");
        assert!(out.contains("# not a heading"), "{out}");
    }

    #[test]
    fn tables() {
        assert_eq!(
            marked("|a|b|\n|-|:-|"),
            "<mark>│</>a<mark>│</>b<mark>│</>\n<mark>├─┼╌─┤</>"
        );
    }

    #[test]
    fn crlf_lines() {
        assert_eq!(marked("## A\r\n"), "<h2>A</>\n");
    }

    #[test]
    fn oversized_prose_stays_literal_through_its_final_fragment() {
        let prefix = "x".repeat(16_384);
        let text = format!("{prefix}```rust\n{prefix}# **Title**\n# Real\n");
        assert_eq!(
            marked(&text),
            format!("{prefix}```rust\n{prefix}# **Title**\n<h1>Real</>\n")
        );
        let body = "x".repeat(16_383);
        assert_eq!(marked(&format!("{body}\r\n")), format!("{body}\n"));
        assert_eq!(marked(&format!("{body}\r!")), format!("{body}\r!"));
    }

    #[test]
    fn split_language_name_selects_the_nested_lexer() {
        let spaces = " ".repeat(16_379);
        let text = format!(
            "```{spaces}rust,ignore\n// {}fn\nfn x\n```\n# Real",
            "x".repeat(16_382)
        );
        let rendered = marked(&text);
        assert_eq!(rendered.matches("<kw>fn</>").count(), 1);
        assert!(rendered.contains("<kw>fn</> <fn>x</>"));
        assert!(rendered.ends_with("<h1>Real</>"));
    }

    #[test]
    fn late_backtick_invalidates_an_apparent_opener() {
        let text = format!("```rust {}`\n# Real", "x".repeat(16_384));
        assert!(marked(&text).ends_with("<h1>Real</>"));
    }

    #[test]
    fn long_fences_require_the_full_run_and_a_valid_tail() {
        let run = "~".repeat(16_385);
        let input = format!("{run}\n~~~\n# a\n{run}!\n# b\n{run}\r\n# c");
        let rendered = marked(&input);
        assert!(rendered.contains("# a"));
        assert!(rendered.contains("# b"));
        assert!(rendered.ends_with("<h1>c</>"));
    }

    #[test]
    fn deep_nesting_is_bounded() {
        let src = "*".repeat(64) + "x" + &"*".repeat(64);
        let out = marked(&src);
        assert!(out.contains('x'));
    }

    proptest::proptest! {
        /// Compare against attempting every candidate, including ones inside
        /// a rejected label. Limit the alphabet to links and literal text.
        #[test]
        fn skipped_link_probes_preserve_styled_bytes(src in r"[!\[\]a() ]{0,100}") {
            let text = src.as_bytes();
            let mut actual = Out::new(Vec::new(), Depth::TrueColor);
            inline(text, Style::PLAIN, &mut actual, 0).expect("render");
            let mut reference = Out::new(Vec::new(), Depth::TrueColor);
            let mut start = 0;
            for (i, &b) in text.iter().enumerate() {
                if i < start || !matches!(b, b'!' | b'[') {
                    continue;
                }
                let mut ignored = 0;
                if let Some(used) = link(text, i, start, Style::PLAIN, &mut reference, 0, &mut ignored)
                    .expect("try link")
                {
                    start = i + used;
                }
            }
            reference.paint(Style::PLAIN, &text[start..]).expect("tail");
            proptest::prop_assert_eq!(actual.into_inner(), reference.into_inner());
        }

        /// Rendering never panics, and keeps every alphanumeric character.
        #[test]
        fn rendering_keeps_words(src in "[ -~\n]{0,200}") {
            let out = marked(&src);
            let words = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).count();
            proptest::prop_assert!(words(&out) >= words(&src));
        }
    }
}
