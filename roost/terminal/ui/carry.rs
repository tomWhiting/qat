//! What a page of a long item inherits from the pages before it. A page is
//! read and laid out alone, so a code fence that is open at its first line,
//! or a script's lexer part way through the script, has to be handed to it.
//!
//! [`Carry::after`] steps the state over one page of text and lays nothing
//! out. [`page`] lays one page out from the state it was handed. Both split
//! the page with [`parts`], so they cannot disagree about where a fence
//! ends, and every line is drawn the same wherever the page ends fall.
use super::*;
use message::Limited;
use roost_markup::highlight::{Highlighter, Tokens};

/// The state at the first line of a page.
#[derive(Clone, Copy)]
pub(super) enum Carry {
    /// The first page of an item, before its first line is seen.
    Start,
    /// Nothing is open.
    Prose,
    /// Inside a code fence, with its lexer where the code so far left it.
    /// `bare` until the fence has a line of code.
    Fence {
        marker: u8,
        size: usize,
        code: Option<Highlighter>,
        bare: bool,
    },
    /// The item is a script named by its first line. All of it is code.
    Script(Highlighter),
}

struct Discard;
impl Tokens for Discard {
    fn paint(&mut self, _: roost_markup::style::Style, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
}

/// Step a lexer over whole lines of code, drawing nothing.
fn run(code: &mut Option<Highlighter>, text: &str) {
    if let Some(code) = code {
        for line in text.split_inclusive('\n') {
            let _ = code.line(line.as_bytes(), &mut Discard);
        }
    }
}

/// The lexer for a fence's info string, as a whole fence chooses it.
fn lexer(info: &str) -> Option<Highlighter> {
    let name = info.split_ascii_whitespace().next().unwrap_or("code");
    roost_markup::lang::by_name(name.as_bytes())
        .filter(|lang| lang.kind == roost_markup::lang::Kind::Code)
        .map(Highlighter::new)
}

/// The marker, its length and the info string of a line that opens a fence.
fn opens(line: &str) -> Option<(u8, usize, &str)> {
    let trimmed = line.trim_start_matches(' ');
    let marker = *trimmed.as_bytes().first()?;
    let size = trimmed.bytes().take_while(|b| *b == marker).count();
    (matches!(marker, b'\x60' | b'~') && size >= 3).then(|| (marker, size, trimmed[size..].trim()))
}

fn closes(line: &str, marker: u8, size: usize) -> bool {
    let tail = line.trim();
    tail.len() >= size && tail.bytes().all(|b| b == marker)
}

/// One page, split where a fence crosses its first or its last line.
struct Parts<'a> {
    /// Code of a fence that was open before the page.
    inside: &'a str,
    /// The line that closes that fence. `None` leaves the rest empty.
    close: Option<&'a str>,
    /// Text whose fences all close within it.
    text: &'a str,
    /// A fence that opens and is still open at the end of the page: its
    /// marker, length, info string and the code so far.
    open: Option<(u8, usize, &'a str, &'a str)>,
}

fn parts(page: &str, fence: Option<(u8, usize)>) -> Parts<'_> {
    let (mut inside, mut close, mut from) = ("", None, 0);
    if let Some((marker, size)) = fence {
        let mut end = 0;
        close = page.split_inclusive('\n').find(|line| {
            let found = closes(line, marker, size);
            end += if found { 0 } else { line.len() };
            found
        });
        inside = &page[..end];
        from = end + close.map_or(0, str::len);
    }
    let rest = &page[from..];
    // The marker, length, info string, first byte and first byte of code.
    let mut open: Option<(u8, usize, &str, usize, usize)> = None;
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        match open {
            Some((marker, size, ..)) if closes(line, marker, size) => open = None,
            Some(_) => {}
            None => open = opens(line).map(|(m, n, info)| (m, n, info, at, at + line.len())),
        }
        at += line.len();
    }
    Parts {
        inside,
        close,
        text: open.map_or(rest, |(.., start, _)| &rest[..start]),
        open: open.map(|(marker, size, info, _, body)| (marker, size, info, &rest[body..])),
    }
}

impl Carry {
    /// Settle what the first line of an item makes of all of it.
    fn begin(self, page: &str) -> Self {
        match self {
            Self::Start if page.starts_with("#!") => {
                let lang = roost_markup::lang::detect(None, page.as_bytes());
                if lang.kind == roost_markup::lang::Kind::Code {
                    Self::Script(Highlighter::new(lang))
                } else {
                    Self::Prose
                }
            }
            Self::Start => Self::Prose,
            other => other,
        }
    }

    /// The state at the first line of the next page, given all of this one
    /// with the line feed that ends it.
    pub(super) fn after(self, page: &str) -> Self {
        let fence = match self.begin(page) {
            Self::Script(code) => {
                let mut code = Some(code);
                run(&mut code, page);
                return code.map_or(Self::Prose, Self::Script);
            }
            Self::Fence {
                marker,
                size,
                code,
                bare,
            } => Some((marker, size, code, bare)),
            Self::Start | Self::Prose => None,
        };
        let parts = parts(page, fence.map(|(marker, size, ..)| (marker, size)));
        if let (Some((marker, size, mut code, bare)), None) = (fence, parts.close) {
            run(&mut code, parts.inside);
            return Self::Fence {
                marker,
                size,
                code,
                bare: bare && parts.inside.is_empty(),
            };
        }
        let Some((marker, size, info, body)) = parts.open else {
            return Self::Prose;
        };
        let mut code = lexer(info);
        run(&mut code, body);
        Self::Fence {
            marker,
            size,
            code,
            bare: body.is_empty(),
        }
    }
}

/// Rows of code beside the rail of a fence. `fresh` when nothing has been
/// written on the first row yet.
#[expect(
    clippy::disallowed_types,
    reason = "one stretch of code within the page's formatting budget"
)]
fn rails(
    body: &str,
    code: Option<Highlighter>,
    cols: usize,
    fresh: bool,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut styled = Vec::new();
    let limit = body.len() * 8 + 2048;
    let bytes = match code {
        Some(code) if message::lexed(body, code, Limited(&mut styled, limit)).is_ok() => {
            &styled[..]
        }
        _ => body.as_bytes(),
    };
    Line::new(bytes, cols.saturating_sub(2), Label::Off)
        .with_breaks()
        .paint_rows(&mut blocks::Rail(out, fresh), 0, 0, usize::MAX)?;
    Ok(())
}

/// Lay out one page of an item of several pages. `page` is all of its text
/// and `more` says another page follows it. A fence that is open at either
/// end is drawn as the part of one fence that it is, so a fence the item
/// never closes is a box left open, not the plain text a short message
/// shows while it streams.
pub(super) fn page(
    page: &str,
    more: bool,
    cols: usize,
    enter: Carry,
    mut out: impl Write,
) -> io::Result<()> {
    // The line feed that ends a page another follows is not a row. One
    // that ends the item is an empty row, as it is for text.
    let shown = if more {
        page.strip_suffix('\n').unwrap_or(page)
    } else {
        page
    };
    let last = !more && page.ends_with('\n');
    let line = |code: &str| code.strip_suffix('\n').map_or(code.len(), str::len);
    let fence = match enter.begin(page) {
        Carry::Script(code) => return message::lexed(shown, code, out),
        Carry::Fence {
            marker,
            size,
            code,
            bare,
        } => Some((marker, size, code, bare)),
        Carry::Start | Carry::Prose => None,
    };
    let parts = parts(page, fence.map(|(marker, size, ..)| (marker, size)));
    let mut from = 0;
    if let Some((.., code, bare)) = fence {
        let mut body = &parts.inside[..line(parts.inside)];
        if parts.close.is_some() {
            body = body.strip_suffix('\r').unwrap_or(body);
        }
        // A whole fence with no code has one empty row between its ends.
        let rows = !parts.inside.is_empty() || (bare && parts.close.is_some());
        if rows {
            rails(body, code, cols, true, &mut out)?;
        }
        let Some(close) = parts.close else {
            return if last { writeln!(out) } else { Ok(()) };
        };
        write!(out, "{}{DIM}╰─{RESET}", if rows { "\n" } else { "" })?;
        from = parts.inside.len() + close.len();
        if close.ends_with('\n') && from <= shown.len() {
            writeln!(out)?;
        }
    }
    let text = &parts.text[..parts.text.len().min(shown.len() - from.min(shown.len()))];
    if !text.is_empty() {
        blocks::prose(text, cols, &mut out)?;
    }
    if let Some((_, _, info, body)) = parts.open {
        let name = if info.is_empty() || info.chars().any(char::is_control) {
            "code"
        } else {
            info
        };
        write!(out, "{BLUE}╭─ {name}{RESET}")?;
        if !body.is_empty() {
            rails(&body[..line(body)], lexer(info), cols, false, &mut out)?;
        }
        if last {
            writeln!(out)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "short fixtures and the rows they are drawn as"
)]
mod tests {
    use super::*;

    struct Rows(Vec<Vec<u8>>);
    impl RowSink for Rows {
        fn writer(&mut self, _: usize) -> io::Result<impl Write + '_> {
            self.0.push(Vec::new());
            Ok(self.0.last_mut().unwrap())
        }
    }
    /// Rows are drawn as text and style changes, both UTF-8.
    fn text(rows: Rows) -> Vec<String> {
        let rows = rows.0.into_iter();
        rows.map(|row| String::from_utf8(row).unwrap()).collect()
    }
    fn rows(styled: &[u8], cols: usize) -> Vec<String> {
        let mut rows = Rows(Vec::new());
        Line::new(styled, cols, Label::Off)
            .with_breaks()
            .paint_rows(&mut rows, 0, 0, usize::MAX)
            .unwrap();
        text(rows)
    }

    /// The rows of `text` laid out as pages that end at each of `ends`.
    fn paged(text: &str, ends: &[usize], cols: usize) -> Vec<String> {
        let (mut from, mut enter, mut all) = (0, Carry::Start, Vec::new());
        for &end in ends.iter().chain([&text.len()]) {
            let mut styled = Vec::new();
            page(
                &text[from..end],
                end != text.len(),
                cols,
                enter,
                &mut styled,
            )
            .unwrap();
            all.extend(rows(&styled, cols));
            enter = enter.after(&text[from..end]);
            from = end;
        }
        all
    }

    const TICKS: &str = "\x60\x60\x60";

    /// Split at every line start, and at every pair of them, each item is
    /// drawn as it is in one piece.
    #[test]
    fn every_page_end_leaves_the_rows_as_they_are_in_one_piece() {
        let fenced = format!(
            "# Title\n\nSome *prose* here.\n{TICKS}rust\nfn a() {{}}\n/* open\n**still** a comment\n\n   \
             closed */ let s = \"a\nb\";\n{TICKS}\nBetween.\n  ~~~~\n{TICKS}\n~~~\n# code\n  ~~~~~\n\
             {TICKS}\n{TICKS}\n\n{TICKS}\n\n{TICKS}\n{TICKS}\nplain code with a very long line that wraps past the width of the frame\n\
             {TICKS}{TICKS}  \r\n> a quote\n\n- an item\n{TICKS}python\ndef f():\n    \"\"\"never\n    closed\n"
        );
        let script = "#!/bin/sh\n# a comment\ncat <<EOF\nnot a $comment # here\nEOF\necho 'two\nlines' \"done\"\n";
        let unended = format!("Text.\n{TICKS}\ncode\n{TICKS}\nlast line with no end");
        let empty = format!("{TICKS}js\n{TICKS}\n{TICKS}\n");
        for text in [
            fenced.as_str(),
            script,
            &unended,
            &empty,
            "one line\n",
            "\n\n",
        ] {
            let starts: Vec<usize> = text.match_indices('\n').map(|(at, _)| at + 1).collect();
            let starts = &starts[..starts.len() - usize::from(text.ends_with('\n'))];
            for cols in [12, 80] {
                let whole = paged(text, &[], cols);
                for (n, &first) in starts.iter().enumerate() {
                    assert_eq!(paged(text, &[first], cols), whole, "split at {first}");
                    for &second in &starts[n + 1..] {
                        let split = paged(text, &[first, second], cols);
                        assert_eq!(split, whole, "split at {first} and {second}");
                    }
                }
            }
        }
        // A fence the item never closes is a box left open.
        let whole = paged(&fenced, &[], 80);
        let open = whole
            .iter()
            .rposition(|row| row.contains("╭─ python"))
            .unwrap();
        assert!(
            whole[open + 1..whole.len() - 1]
                .iter()
                .all(|row| row.starts_with("│ "))
        );
        assert_eq!(
            (whole.len() - open, whole.last().unwrap().as_str()),
            (5, "")
        );
        // The script is lexed from where the page before it stopped.
        let at = script.find("not a").unwrap();
        let mut styled = Vec::new();
        page(
            &script[at..],
            false,
            80,
            Carry::Start.after(&script[..at]),
            &mut styled,
        )
        .unwrap();
        let mut fresh = Vec::new();
        page(&script[at..], false, 80, Carry::Start, &mut fresh).unwrap();
        assert_ne!(styled, fresh);
    }

    /// Text whose fences all close is drawn as a short message draws it.
    #[test]
    fn whole_fences_are_drawn_as_a_short_message_draws_them() {
        let text = format!(
            "# Title\n\n{TICKS}rust\nfn a() {{}}\n{TICKS}\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n~~~\n{TICKS}\n~~~\n{TICKS}\n{TICKS}\nEnd.\n"
        );
        let script = "#!/usr/bin/env python3\nprint('x')\n";
        for text in [text.as_str(), script] {
            let mut short = Vec::new();
            message::render(text, 60, &mut short).unwrap();
            assert_eq!(paged(text, &[], 60), rows(&short, 60));
        }
    }
}
