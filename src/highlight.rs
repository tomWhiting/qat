//! Streaming lexer. Physical line endings and delivery cuts have distinct effects.

use std::io::{self, Write};

use qat_source::lines::{End, Fragment};

use crate::lang::{
    CHAR_LIFETIME, DECORATOR, DOLLAR_VAR, HASH_ATTR, KEY_COLON, KEY_EQUALS, Lang, MACRO_BANG,
    NESTED_COMMENTS, PREPROC, RAW_SINGLE_QUOTES, RAW_STRINGS, SECTIONS, TRIPLE_QUOTES, UPPER_TYPE,
    contains,
};
use crate::out::Out;
use crate::style::{Style, theme};

/// The longest fixed lookahead is a Rust raw string opener (two prefix
/// bytes, up to 255 hashes, one quote). Also allow a trailing CR.
const LOOKAHEAD: usize = 260;

/// What the lexer is inside of when a fragment ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Code,
    LineComment,
    Word {
        style: Style,
        dotted: bool,
    },
    Number {
        hex: bool,
        exponent: bool,
    },
    Attribute {
        depth: usize,
    },
    Variable {
        close: u8,
    },
    Directive,
    /// Inside a block comment, `depth` deep.
    Comment {
        depth: usize,
    },
    /// Inside a string opened by `quote`: three of them if `triple`, and
    /// followed by `hashes` `#`s if raw.
    Str {
        quote: u8,
        triple: bool,
        raw: bool,
        hashes: u8,
    },
}

/// What an identifier is about to name, after a keyword that introduces one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Next {
    Anything,
    Function,
    Type,
}

/// Facts about the part of the physical line already consumed.
#[derive(Clone, Copy)]
struct Prefix {
    indent: bool,
    key: bool,
    hash_allowed: bool,
}

impl Prefix {
    const EMPTY: Self = Self {
        indent: true,
        key: true,
        hash_allowed: true,
    };

    fn extend(&mut self, bytes: &[u8], lang: &Lang) {
        self.indent = self.indent
            && lang.has(PREPROC | SECTIONS)
            && bytes.iter().all(|&c| matches!(c, b' ' | b'\t'));
        self.key = self.key && lang.has(KEY_EQUALS) && key_prefix(bytes);
        self.hash_allowed = bytes.last().is_some_and(u8::is_ascii_whitespace);
    }
}

fn key_prefix(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|&c| matches!(c, b' ' | b'\t' | b'.') || is_ident(c))
}

/// Highlights code without retaining a borrowed slice between calls.
#[derive(Clone, Copy)]
pub struct Highlighter {
    lang: &'static Lang,
    state: State,
    next: Next,
    prefix: Prefix,
    open: bool,
    limit: usize,
}

const fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

const fn is_operator(b: u8) -> bool {
    matches!(
        b,
        b'=' | b'+'
            | b'-'
            | b'*'
            | b'/'
            | b'%'
            | b'<'
            | b'>'
            | b'!'
            | b'&'
            | b'|'
            | b'^'
            | b'~'
            | b'?'
            | b':'
    )
}

/// Bytes in the UTF-8 character that starts with `lead`.
const fn char_width(lead: u8) -> usize {
    match lead {
        0xF0.. => 4,
        0xE0.. => 3,
        0xC0.. => 2,
        _ => 1,
    }
}

/// Consume the backslash and at most one UTF-8 character. A malformed
/// multibyte lead cannot swallow a following ASCII delimiter.
fn escape_len(bytes: &[u8]) -> usize {
    let Some(&lead) = bytes.get(1) else { return 1 };
    let end = bytes.len().min(1 + char_width(lead));
    2 + run(&bytes[2..end], |c| c & 0xC0 == 0x80)
}

/// Length of the run at the start of `s` whose bytes satisfy `f`.
fn run(s: &[u8], f: impl Fn(u8) -> bool) -> usize {
    s.iter().position(|&b| !f(b)).unwrap_or(s.len())
}

/// The first byte after any spaces or tabs, if there is one.
fn next_visible(s: &[u8]) -> Option<u8> {
    s.iter().copied().find(|&b| b != b' ' && b != b'\t')
}

/// Number prefix including suffixes and exponents, stopping before `..`.
/// Start at one after the first digit or zero in a continuation.
fn number_len(rest: &[u8], mut n: usize, hex: bool, mut exponent: bool, limit: usize) -> usize {
    while n < limit {
        let c = rest[n];
        let fraction = c == b'.' && rest.get(n + 1).is_some_and(u8::is_ascii_digit);
        let sign = exponent && matches!(c, b'+' | b'-');
        if !(is_ident(c) || fraction || sign) {
            break;
        }
        exponent = !hex && matches!(c, b'e' | b'E');
        n += 1;
    }
    n
}

/// Length of the text at the start of `rest` up to the `]` that balances
/// its first `[`, or to the end of the line if none does.
const fn bracketed_len(rest: &[u8], mut depth: usize) -> (usize, usize) {
    let mut n = 0;
    while n < rest.len() && rest[n] != b'\n' {
        match rest[n] {
            b'[' => depth += 1,
            b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return (n + 1, 0);
                }
            }
            _ => {}
        }
        n += 1;
    }
    (n, depth)
}

/// Length of the shell-style variable at the start of `rest`, which starts with `$`.
fn variable_len(rest: &[u8]) -> usize {
    match rest.get(1) {
        Some(&open @ (b'{' | b'(')) => {
            let close = if open == b'{' { b'}' } else { b')' };
            rest.iter().position(|&c| c == close).map_or(2, |p| p + 1)
        }
        Some(&c) if is_ident(c) => 1 + run(&rest[1..], is_ident),
        Some(b'@' | b'*' | b'#' | b'?' | b'$' | b'!' | b'-' | b'<' | b'^') => 2,
        _ => 1,
    }
}

/// The lexer delivers source bytes in order. A new comment is distinct
/// even when it immediately follows another with the same paint.
pub trait Tokens {
    fn paint(&mut self, style: Style, bytes: &[u8]) -> io::Result<()>;

    fn comment(&mut self, bytes: &[u8], _begins: bool) -> io::Result<()> {
        self.paint(theme::COMMENT, bytes)
    }
}

impl<W: Write> Tokens for Out<W> {
    fn paint(&mut self, style: Style, bytes: &[u8]) -> io::Result<()> {
        Self::paint(self, style, bytes)
    }
}

impl Highlighter {
    pub const fn new(lang: &'static Lang) -> Self {
        Self {
            lang,
            state: State::Code,
            next: Next::Anything,
            prefix: Prefix::EMPTY,
            open: false,
            limit: 0,
        }
    }

    /// Does the next lexer fragment continue the same comment?
    pub(crate) const fn continues_comment(&self) -> bool {
        matches!(self.state, State::LineComment | State::Comment { .. })
    }

    const fn start_line(&mut self) {
        if self.lang.has(crate::lang::RECORD_LINES) {
            self.state = State::Code;
            self.next = Next::Anything;
        }
        self.prefix = Prefix::EMPTY;
    }

    /// Highlights one complete line, including its newline if present.
    ///
    /// # Errors
    /// Reports output errors and unrepresentable nesting depths.
    pub fn line(&mut self, line: &[u8], out: &mut impl Tokens) -> io::Result<()> {
        self.start_line();
        self.open = false;
        self.limit = line.len();
        self.scan(line, out).map(drop)
    }

    /// Return the length consumed. Replay any untouched suffix with more input.
    /// An open window guarantees enough lookahead for every fixed delimiter.
    ///
    /// # Errors
    /// Reports an undersized open window, output errors and depth overflow.
    pub fn fragment(&mut self, part: &Fragment<'_>, out: &mut impl Tokens) -> io::Result<usize> {
        let bytes = part.bytes;
        if part.starts_line {
            self.start_line();
        }
        self.open = part.end == End::Open;
        if !self.open {
            self.limit = bytes.len();
            return self.scan(bytes, out);
        }
        if bytes.len() <= LOOKAHEAD {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.limit = bytes.len() - LOOKAHEAD;
        let used = self.scan(bytes.strip_suffix(b"\r").unwrap_or(bytes), out)?;
        self.prefix.extend(&bytes[..used], self.lang);
        Ok(used)
    }

    fn scan(&mut self, line: &[u8], out: &mut impl Tokens) -> io::Result<usize> {
        let mut i = match std::mem::replace(&mut self.state, State::Code) {
            State::Code => 0,
            State::LineComment => self.line_comment(line, false, out)?,
            State::Word { style, dotted } => {
                let n = run(line, |c| is_ident(c) || (dotted && c == b'.'));
                self.word(line, n, style, dotted, out)?
            }
            State::Number { hex, exponent } => self.number(line, 0, 0, hex, exponent, out)?,
            State::Attribute { depth } => self.attribute(line, depth, out)?,
            State::Variable { close } => self.variable(line, close, out)?,
            State::Directive => self.directive(line, 0, out)?,
            State::Comment { depth } => self.block_comment(line, 0, depth, out)?,
            State::Str {
                quote,
                triple,
                raw,
                hashes,
            } => self.string(line, 0, 0, quote, triple, raw, hashes, out)?,
        };
        while i < self.limit {
            i = self.token(line, i, out)?;
        }
        Ok(i)
    }

    fn line_comment(
        &mut self,
        line: &[u8],
        begins: bool,
        out: &mut impl Tokens,
    ) -> io::Result<usize> {
        if self.open {
            self.state = State::LineComment;
        }
        out.comment(line, begins)?;
        Ok(line.len())
    }

    fn word(
        &mut self,
        line: &[u8],
        end: usize,
        style: Style,
        dotted: bool,
        out: &mut impl Tokens,
    ) -> io::Result<usize> {
        if end == line.len() && self.open {
            self.state = State::Word { style, dotted };
        }
        out.paint(style, &line[..end])?;
        Ok(end)
    }

    fn directive(&mut self, line: &[u8], start: usize, out: &mut impl Tokens) -> io::Result<usize> {
        let n = start + run(&line[start..], |c| c == b' ' || c == b'\t');
        if n == line.len() && self.open {
            self.state = State::Directive;
            out.paint(theme::KEYWORD, line)?;
            return Ok(n);
        }
        let n = n + run(&line[n..], is_ident);
        self.word(line, n, theme::KEYWORD, false, out)
    }

    fn number(
        &mut self,
        line: &[u8],
        i: usize,
        start: usize,
        hex: bool,
        exponent: bool,
        out: &mut impl Tokens,
    ) -> io::Result<usize> {
        let limit = self.limit - i;
        let n = number_len(&line[i..], start, hex, exponent, limit);
        let end = i + n;
        if end == self.limit && self.open {
            self.state = State::Number {
                hex,
                exponent: !hex && matches!(line[end - 1], b'e' | b'E'),
            };
        }
        out.paint(theme::NUMBER, &line[i..end])?;
        Ok(end)
    }

    fn attribute(&mut self, line: &[u8], depth: usize, out: &mut impl Tokens) -> io::Result<usize> {
        if depth.checked_add(line.len()).is_none() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let (n, depth) = bracketed_len(line, depth);
        if depth > 0 && self.open {
            self.state = State::Attribute { depth };
        }
        out.paint(theme::ATTRIBUTE, &line[..n])?;
        Ok(n)
    }

    fn variable(&mut self, line: &[u8], close: u8, out: &mut impl Tokens) -> io::Result<usize> {
        let n = line.iter().position(|&b| b == close).map_or_else(
            || {
                if self.open {
                    self.state = State::Variable { close };
                }
                line.len()
            },
            |i| i + 1,
        );
        out.paint(theme::VARIABLE, &line[..n])?;
        Ok(n)
    }

    /// Highlights the token at `line[i..]`, returning where the next one starts.
    fn token(&mut self, line: &[u8], i: usize, out: &mut impl Tokens) -> io::Result<usize> {
        let lang = self.lang;
        let rest = &line[i..];
        let b = rest[0];
        let at_line_start =
            || self.prefix.indent && line[..i].iter().all(|&c| c == b' ' || c == b'\t');

        if b.is_ascii_whitespace() {
            let n = run(rest, |c| c.is_ascii_whitespace());
            out.paint(Style::PLAIN, &rest[..n])?;
            return Ok(i + n);
        }

        for &token in lang.line_comments {
            // A `#` inside a word, as in `$#` or `a#b`, does not start a comment.
            let bounded = token != b"#"
                || if i == 0 {
                    self.prefix.hash_allowed
                } else {
                    line[i - 1].is_ascii_whitespace()
                };
            if rest.starts_with(token) && bounded {
                return self.line_comment(rest, true, out).map(|n| i + n);
            }
        }

        if let Some((open, _)) = lang
            .block_comment
            .filter(|(open, _)| rest.starts_with(open))
        {
            out.comment(open, true)?;
            return self.block_comment(line, i + open.len(), 1, out);
        }

        if lang.quotes.contains(&b) {
            return self.open_string(line, i, out);
        }

        if is_ident(b) && !b.is_ascii_digit() {
            return self.identifier(line, i, out);
        }

        if b.is_ascii_digit() {
            return self.number(line, i, 1, rest.starts_with(b"0x"), false, out);
        }

        if b == b'#'
            && lang.has(HASH_ATTR)
            && (rest[1..].starts_with(b"[") || rest[1..].starts_with(b"!["))
        {
            return self.attribute(rest, 0, out).map(|n| i + n);
        }

        if b == b'#' && lang.has(PREPROC) && at_line_start() {
            return self.directive(rest, 1, out).map(|n| i + n);
        }

        let section = if b == b'[' && lang.has(SECTIONS) && at_line_start() {
            rest.iter().rposition(|&c| c == b']')
        } else {
            None
        };
        if let Some(close) = section {
            out.paint(theme::TYPE.with(crate::style::BOLD), &rest[..=close])?;
            return Ok(i + close + 1);
        }

        if b == b'@' && lang.has(DECORATOR) && rest.get(1).is_some_and(|&c| is_ident(c)) {
            let n = 1 + run(&rest[1..], |c| is_ident(c) || c == b'.');
            return self
                .word(rest, n, theme::ATTRIBUTE, true, out)
                .map(|n| i + n);
        }

        if b == b'$' && lang.has(DOLLAR_VAR) {
            if self.open
                && let Some(&ch @ (b'{' | b'(')) = rest.get(1)
            {
                let close = if ch == b'{' { b'}' } else { b')' };
                return self.variable(rest, close, out).map(|n| i + n);
            }
            let n = variable_len(rest);
            return self
                .word(rest, n, theme::VARIABLE, false, out)
                .map(|n| i + n);
        }

        if is_operator(b) {
            // Only the first byte has been checked for an opening delimiter.
            // Reconsider every slash and dash, even within operator runs.
            let n = 1 + run(&line[i + 1..self.limit], |c| {
                is_operator(c) && !matches!(c, b'/' | b'-')
            });
            out.paint(theme::OPERATOR, &rest[..n])?;
            return Ok(i + n);
        }

        out.paint(theme::PUNCT, &rest[..1])?;
        Ok(i + 1)
    }

    fn identifier(&mut self, line: &[u8], i: usize, out: &mut impl Tokens) -> io::Result<usize> {
        let lang = self.lang;
        let rest = &line[i..];
        let n = run(rest, is_ident);
        let word = &rest[..n];
        let after = &rest[n..];

        if lang.has(RAW_STRINGS) && matches!(word, b"r" | b"br" | b"b" | b"c" | b"cr") {
            let hashes = run(after, |c| c == b'#');
            let raw = word.ends_with(b"r");
            if after.get(hashes) == Some(&b'"')
                && (raw || hashes == 0)
                && let Ok(hashes) = u8::try_from(hashes)
            {
                let open = n + usize::from(hashes) + 1;
                return self.string(line, i + open, i, b'"', false, raw, hashes, out);
            }
            if word == b"b" && after.first() == Some(&b'\'') {
                out.paint(theme::STRING, word)?;
                return self.open_string(line, i + 1, out);
            }
        }

        let next = std::mem::replace(&mut self.next, Next::Anything);
        let followed_by = next_visible(after);
        let style = if lang.has_keyword(word) {
            self.next = match word {
                b"fn" | b"def" | b"func" | b"function" | b"fun" => Next::Function,
                b"struct" | b"enum" | b"class" | b"trait" | b"interface" | b"union" | b"type" => {
                    Next::Type
                }
                _ => Next::Anything,
            };
            theme::KEYWORD
        } else if contains(lang.constants, word) {
            theme::CONSTANT
        } else if contains(lang.types, word) {
            theme::TYPE
        } else if lang.has(MACRO_BANG)
            && after.first() == Some(&b'!')
            && after.get(1) != Some(&b'=')
        {
            out.paint(theme::MACRO, &rest[..=n])?;
            return Ok(i + n + 1);
        } else if (lang.has(KEY_COLON)
            && followed_by == Some(b':')
            && !after.trim_ascii_start().starts_with(b"::"))
            || (lang.has(KEY_EQUALS)
                && followed_by == Some(b'=')
                && self.prefix.key
                && key_prefix(&line[..i]))
        {
            theme::KEY
        } else if next == Next::Function {
            theme::FUNCTION
        } else if next == Next::Type {
            theme::TYPE
        } else if followed_by == Some(b'(') {
            theme::FUNCTION
        } else if lang.has(UPPER_TYPE) && word[0].is_ascii_uppercase() {
            if n > 1 && word.iter().all(|&c| !c.is_ascii_lowercase()) {
                theme::CONSTANT
            } else {
                theme::TYPE
            }
        } else {
            Style::PLAIN
        };
        self.word(rest, n, style, false, out).map(|n| i + n)
    }

    /// Opens the string, character or lifetime whose quote is at `line[i]`.
    fn open_string(&mut self, line: &[u8], i: usize, out: &mut impl Tokens) -> io::Result<usize> {
        let rest = &line[i..];
        let quote = rest[0];

        if quote == b'\'' && self.lang.has(CHAR_LIFETIME) {
            let is_char = match rest.get(1) {
                Some(b'\\') => true,
                Some(&lead) => rest.get(1 + char_width(lead)) == Some(&b'\''),
                None => false,
            };
            if !is_char {
                let n = 1 + run(&rest[1..], is_ident);
                return self
                    .word(rest, n, theme::LIFETIME, false, out)
                    .map(|n| i + n);
            }
        }

        let triple =
            self.lang.has(TRIPLE_QUOTES) && rest.len() >= 3 && rest[1] == quote && rest[2] == quote;
        let open = if triple { 3 } else { 1 };
        self.string(line, i + open, i, quote, triple, false, 0, out)
    }

    /// Highlights a string from `line[body..]`, whose opening delimiter starts
    /// at `start`, up to and including its close. Returns where it ended.
    #[expect(
        clippy::too_many_arguments,
        reason = "the string's whole lexical state, passed by value to stay in registers"
    )]
    fn string(
        &mut self,
        line: &[u8],
        body: usize,
        start: usize,
        quote: u8,
        triple: bool,
        raw: bool,
        hashes: u8,
        out: &mut impl Tokens,
    ) -> io::Result<usize> {
        let closer_len = if triple { 3 } else { 1 } + usize::from(hashes);
        let closes = |at: usize| {
            let s = &line[at..];
            s.len() >= closer_len
                && s[..if triple { 3 } else { 1 }].iter().all(|&c| c == quote)
                && s[if triple { 3 } else { 1 }..closer_len]
                    .iter()
                    .all(|&c| c == b'#')
        };
        // Single quotes in shell, and raw strings anywhere, have no escapes.
        let escapes = !(raw || (quote == b'\'' && self.lang.has(RAW_SINGLE_QUOTES)));

        // Find the end first, so a string used as a key can be styled as one.
        let mut end = None;
        let mut j = body;
        while j < self.limit {
            if escapes && line[j] == b'\\' {
                j += escape_len(&line[j..]);
                continue;
            }
            if closes(j) {
                end = Some(j + closer_len);
                break;
            }
            j += 1;
        }

        let style = match end {
            Some(e)
                if body > 0
                    && self.lang.has(KEY_COLON)
                    && next_visible(&line[e..]) == Some(b':') =>
            {
                theme::KEY
            }
            _ => theme::STRING,
        };
        out.paint(style, &line[start..body])?;

        let stop = end.unwrap_or(j);
        let content_end = end.map_or_else(
            || stop - usize::from(line[..stop].ends_with(b"\n")),
            |e| e - closer_len,
        );
        let mut k = body;
        let mut from = body;
        while escapes && k < content_end {
            if line[k] == b'\\' {
                out.paint(style, &line[from..k])?;
                let len = escape_len(&line[k..content_end]);
                out.paint(theme::ESCAPE, &line[k..k + len])?;
                k += len;
                from = k;
            } else {
                k += 1;
            }
        }
        out.paint(style, &line[from..content_end])?;
        out.paint(style, &line[content_end..stop])?;

        self.state = if end.is_some()
            || !(self.open || triple || raw || self.lang.multiline_quotes.contains(&quote))
        {
            State::Code
        } else {
            State::Str {
                quote,
                triple,
                raw,
                hashes,
            }
        };
        Ok(stop)
    }

    /// Highlights a block comment from `line[i..]`, `depth` deep, up to and
    /// including its close. Returns where it ended.
    fn block_comment(
        &mut self,
        line: &[u8],
        i: usize,
        depth: usize,
        out: &mut impl Tokens,
    ) -> io::Result<usize> {
        let Some((open, close)) = self.lang.block_comment else {
            self.state = State::Code;
            return Ok(i);
        };
        let nested = self.lang.has(NESTED_COMMENTS);
        let mut depth = depth;
        let mut j = i;
        while j < self.limit {
            if line[j..].starts_with(close) {
                j += close.len();
                depth -= 1;
                if depth == 0 {
                    break;
                }
            } else if nested && line[j..].starts_with(open) {
                j += open.len();
                depth = depth.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
            } else {
                j += 1;
            }
        }
        out.comment(&line[i..j], false)?;
        self.state = if depth == 0 {
            State::Code
        } else {
            State::Comment { depth }
        };
        Ok(j)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang;
    use crate::style::Depth;
    use std::fmt::Write as _;

    /// Highlights `src` and returns it with each styled run marked as
    /// `<name>text</>`, so tests read as what the user sees.
    fn marked(lang: &'static Lang, src: &str) -> String {
        marked_in_windows(lang, src, usize::MAX)
    }

    fn marked_in_windows(lang: &'static Lang, src: &str, window: usize) -> String {
        let mut out = Box::new(Out::new(Vec::new(), Depth::TrueColor));
        let mut h = Highlighter::new(lang);
        for line in src.split_inclusive('\n') {
            if line.len() <= window {
                h.line(line.as_bytes(), out.as_mut())
                    .expect("write to memory");
                continue;
            }
            let mut rest = line.as_bytes();
            while rest.len() > window {
                let part = Fragment {
                    bytes: &rest[..window],
                    starts_line: rest.len() == line.len(),
                    end: End::Open,
                };
                let used = h
                    .fragment(&part, out.as_mut())
                    .expect("write open fragment");
                assert!((window - LOOKAHEAD..=window).contains(&used));
                if part.bytes.ends_with(b"\r") {
                    assert!(used < window);
                }
                rest = &rest[used..];
            }
            let end = if line.ends_with("\r\n") {
                End::CrLf
            } else if line.ends_with('\n') {
                End::Lf
            } else {
                End::Eof
            };
            let part = Fragment {
                bytes: rest,
                starts_line: false,
                end,
            };
            assert_eq!(
                h.fragment(&part, out.as_mut()).expect("finish line"),
                rest.len()
            );
        }
        out.reset().expect("write to memory");
        let raw = String::from_utf8(out.into_inner()).expect("UTF-8");
        let names = [
            (theme::KEYWORD, "kw"),
            (theme::TYPE, "ty"),
            (theme::TYPE.with(crate::style::BOLD), "section"),
            (theme::FUNCTION, "fn"),
            (theme::MACRO, "macro"),
            (theme::STRING, "str"),
            (theme::ESCAPE, "esc"),
            (theme::NUMBER, "num"),
            (theme::COMMENT, "comment"),
            (theme::ATTRIBUTE, "attr"),
            (theme::LIFETIME, "life"),
            (theme::VARIABLE, "var"),
            (theme::KEY, "key"),
            (theme::OPERATOR, "op"),
            (theme::PUNCT, "p"),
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
                        let mut buf = [0; crate::style::SGR_MAX];
                        let len = crate::style::sgr(*s, Depth::TrueColor, &mut buf);
                        buf[1..len] == *code.as_bytes()
                    })
                    .map_or("?", |(_, n)| n);
                // Constants and numbers share a colour; tests call both `num`.
                write!(result, "<{name}>").expect("write to String");
                open = true;
            }
            result.push_str(&seg[m + 1..]);
        }
        result
    }

    #[test]
    fn rust_function() {
        assert_eq!(
            marked(&lang::RUST, "pub fn main() -> u8 { 0 }\n"),
            "<kw>pub</> <kw>fn</> <fn>main</><p>()</> <op>-></> <ty>u8</> <p>{</> <num>0</> <p>}</>\n"
        );
    }

    #[test]
    fn rust_strings_and_escapes() {
        assert_eq!(
            marked(&lang::RUST, r#"x = "a\nb";"#),
            r#"x <op>=</> <str>"a</><esc>\n</><str>b"</><p>;</>"#
        );
    }

    #[test]
    fn rust_raw_and_byte_strings() {
        assert_eq!(
            marked(&lang::RUST, r##"r#"a"b"# b"x\0""##),
            r##"<str>r#"a"b"#</> <str>b"x</><esc>\0</><str>"</>"##
        );
        assert_eq!(marked(&lang::RUST, r"b'a'"), r"<str>b'a'</>");
    }

    #[test]
    fn rust_chars_and_lifetimes() {
        assert_eq!(
            marked(&lang::RUST, "'a' 'é' '\\n' &'a str"),
            "<str>'a'</> <str>'é'</> <str>'</><esc>\\n</><str>'</> <op>&</><life>'a</> <ty>str</>"
        );
    }

    #[test]
    fn rust_macros_attributes_types() {
        assert_eq!(
            marked(
                &lang::RUST,
                "#[derive(Debug)]\nstruct Foo; println!(x != y); MAX\n"
            ),
            "<attr>#[derive(Debug)]</>\n<kw>struct</> <ty>Foo</><p>;</> <macro>println!</><p>(</>x <op>!=</> y<p>);</> <num>MAX</>\n"
        );
    }

    #[test]
    fn nested_block_comments_span_lines() {
        assert_eq!(
            marked(&lang::RUST, "a /* b /* c */\nd */ e\n"),
            "a <comment>/* b /* c */</>\n<comment>d */</> e\n"
        );
    }

    #[test]
    fn comments_adjacent_to_operators() {
        assert_eq!(
            marked(&lang::RUST, "=/*a*/+//b\n"),
            "<op>=</><comment>/*a*/</><op>+</><comment>//b</>\n"
        );
        assert_eq!(marked(&lang::SQL, "+--x"), "<op>+</><comment>--x</>");
    }

    #[test]
    fn block_depth_is_checked() {
        let mut out = Box::new(Out::new(Vec::new(), Depth::TrueColor));
        let mut h = Highlighter::new(&lang::RUST);
        h.state = State::Comment { depth: usize::MAX };
        let err = h
            .line(b"/*", out.as_mut())
            .expect_err("unrepresentable nesting");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn delimiters_and_escapes_straddle_the_scan_limit() {
        let hashes = "#".repeat(255);
        let pad = " ".repeat(300);
        let raw = format!("br{hashes}\"/*\"{hashes} fn f");
        for (lang, body) in [
            (&lang::RUST, "fn /* a /* b */ c */ name() // fn\nfn f"),
            (&lang::RUST, raw.as_str()),
            (&lang::PYTHON, "'''a\\é''b''' # def\nclass T"),
            (&lang::C, "\"escaped \\\" and \\\\ and \\🦀\" #include"),
            (&lang::C, "\"unterminated\nint x"),
            (&lang::RUST, "0.5e-2+0xe-2+1..2;"),
        ] {
            // A trailing pad keeps the delimiters inside an open window.
            let padded = body.replace('\n', &format!("{pad}\n"));
            let src = format!("{pad}{padded}{pad}");
            let expected = marked(lang, &src);
            for offset in 0..=body.len() {
                let window = LOOKAHEAD + pad.len() + offset;
                assert_eq!(
                    marked_in_windows(lang, &src, window),
                    expected,
                    "cut {offset}"
                );
            }
        }
    }

    #[test]
    fn long_tokens_carry_their_class_and_line_context() {
        let x = "x".repeat(800);
        for (lang, body) in [
            (&lang::RUST, format!("{x}fn /*{x}*/ fn f()")),
            (&lang::RUST, format!("#[{x}[{x}] fn] fn f()")),
            (&lang::C, format!("{x} #include\n#    {x}")),
            (
                &lang::SHELL,
                format!("{x}#echo ${{{x} echo}} # {x}\r\necho"),
            ),
            (&lang::PYTHON, format!("@{x}.def\n# {x}\r\ndef f")),
            (&lang::TOML, format!("+{x} field = 1")),
            (&lang::RUST, format!("//{x}fn\r\nfn f()")),
        ] {
            let expected = marked(lang, &body);
            for window in [LOOKAHEAD + 1, 351, 400, 800, 801, 803] {
                assert_eq!(
                    marked_in_windows(lang, &body, window),
                    expected,
                    "window {window}"
                );
            }
        }
    }

    #[test]
    fn unnested_block_comments() {
        assert_eq!(
            marked(&lang::C, "/* a /* b */ c"),
            "<comment>/* a /* b */</> c"
        );
    }

    #[test]
    fn line_comments() {
        assert_eq!(
            marked(&lang::RUST, "x // y \"z\"\nw"),
            "x <comment>// y \"z\"</>\nw"
        );
        assert_eq!(
            marked(&lang::SHELL, "echo $# # c"),
            "<kw>echo</> <var>$#</> <comment># c</>"
        );
    }

    #[test]
    fn multiline_strings_carry_over() {
        assert_eq!(
            marked(&lang::RUST, "\"a\nb\" c"),
            "<str>\"a</>\n<str>b\"</> c"
        );
        assert_eq!(marked(&lang::C, "\"a\nb"), "<str>\"a</>\nb");
    }

    #[test]
    fn python_triple_quotes_and_decorators() {
        assert_eq!(
            marked(&lang::PYTHON, "@app.route\ndef f(): '''x\ny'''\n"),
            "<attr>@app.route</>\n<kw>def</> <fn>f</><p>()</><op>:</> <str>'''x</>\n<str>y'''</>\n"
        );
    }

    #[test]
    fn shell_variables_and_single_quotes() {
        assert_eq!(
            marked(&lang::SHELL, "x=${HOME} '$a\\' \"$b\"\n"),
            "x<op>=</><var>${HOME}</> <str>'$a\\'</> <str>\"$b\"</>\n"
        );
    }

    #[test]
    fn toml_keys_and_sections() {
        assert_eq!(
            marked(&lang::TOML, "[package]\nname = \"kat\"\nlto = true\n"),
            "<section>[package]</>\n<key>name</> <op>=</> <str>\"kat\"</>\n<key>lto</> <op>=</> <num>true</>\n"
        );
    }

    #[test]
    fn json_keys() {
        assert_eq!(
            marked(&lang::JSON, "{\"a\": [1.5e-3, null]}"),
            "<p>{</><key>\"a\"</><op>:</> <p>[</><num>1.5e-3</><p>,</> <num>null</><p>]}</>"
        );
    }

    #[test]
    fn jsonl_resets_at_records_but_preserves_long_string_fragments() {
        let tail = "{\"id\":true}\n";
        let input = format!("/*\n\"{}\"\r\n{tail}", "x".repeat(4097));
        let complete = marked(&lang::JSONL, &input);
        assert!(complete.ends_with(&marked(&lang::JSONL, tail)));
        for window in [261, 511, 1024] {
            assert_eq!(marked_in_windows(&lang::JSONL, &input, window), complete);
        }
    }

    #[test]
    fn yaml_keys_not_paths() {
        assert_eq!(marked(&lang::YAML, "name: x"), "<key>name</><op>:</> x");
        assert_eq!(marked(&lang::RUST, "a::b"), "a<op>::</>b");
    }

    #[test]
    fn c_preprocessor() {
        assert_eq!(
            marked(&lang::C, "#include <x.h>"),
            "<kw>#include</> <op><</>x<p>.</>h<op>></>"
        );
        assert_eq!(marked(&lang::C, "a # b"), "a <p>#</> b");
    }

    #[test]
    fn numbers_stop_at_ranges() {
        assert_eq!(
            marked(&lang::RUST, "0..10 0x1F_u8"),
            "<num>0</><p>..</><num>10</> <num>0x1F_u8</>"
        );
    }

    #[test]
    fn escapes_keep_characters_whole() {
        assert_eq!(
            marked(&lang::C, "\"\\é\""),
            "<str>\"</><esc>\\é</><str>\"</>"
        );
    }

    #[test]
    fn hash_bang_is_not_an_attribute() {
        assert_eq!(marked(&lang::RUST, "#!/x ]"), "<p>#</><op>!/</>x <p>]</>");
    }

    #[test]
    fn malformed_escape_cannot_swallow_a_delimiter() {
        assert_eq!(escape_len(b"\\\xf0\x9f\""), 3);
        assert_eq!(escape_len(b"\\\xff\""), 2);
    }

    #[test]
    fn unterminated_escape_at_line_end() {
        assert_eq!(marked(&lang::C, "\"a\\"), "<str>\"a</><esc>\\</>");
    }

    #[test]
    fn plain_has_no_escapes() {
        let mut out = Box::new(Out::new(Vec::new(), Depth::None));
        let mut h = Highlighter::new(&lang::RUST);
        h.line(b"fn x() {}\n", out.as_mut())
            .expect("write to memory");
        assert_eq!(out.into_inner(), b"fn x() {}\n");
    }

    #[test]
    fn go_backtick_strings_span_lines() {
        assert_eq!(marked(&lang::GO, "`a\nb`"), "<str>`a</>\n<str>b`</>");
    }

    #[test]
    fn sql_is_upper_case() {
        assert_eq!(
            marked(&lang::SQL, "SELECT x -- y"),
            "<kw>SELECT</> x <comment>-- y</>"
        );
        assert_eq!(marked(&lang::SQL, "select x"), "<kw>select</> x");
    }

    #[test]
    fn token_lengths() {
        assert_eq!(number_len(b"12.5e+3x;", 1, false, false, 9), 8);
        assert_eq!(number_len(b"0x1e+2", 1, true, false, 6), 4);
        assert_eq!(number_len(b"1..2", 1, false, false, 4), 1);
        assert_eq!(number_len(b"7", 1, false, false, 1), 1);
        assert_eq!(bracketed_len(b"#[a[b]]c", 0).0, 7);
        assert_eq!(bracketed_len(b"#[a\nb]", 0).0, 3);
        assert_eq!(variable_len(b"${a}b"), 4);
        assert_eq!(variable_len(b"$(cmd) x"), 6);
        assert_eq!(variable_len(b"${open"), 2);
        assert_eq!(variable_len(b"$name-x"), 5);
        assert_eq!(variable_len(b"$?"), 2);
        assert_eq!(variable_len(b"$ "), 1);
        assert_eq!(variable_len(b"$"), 1);
    }

    proptest::proptest! {
        /// Highlighting only ever adds escape sequences: strip them and the
        /// input comes back byte for byte, in every language.
        #[test]
        fn highlighting_preserves_text(src in "[ -~\n\té]{0,200}", which in 0..lang::ALL.len()) {
            let lang = lang::ALL[which];
            let mut out = Box::new(Out::new(Vec::new(), Depth::TrueColor));
            let mut h = Highlighter::new(lang);
            for line in src.split_inclusive('\n') {
                h.line(line.as_bytes(), out.as_mut()).expect("write to memory");
            }
            out.reset().expect("write to memory");
            let raw = String::from_utf8(out.into_inner()).expect("UTF-8");
            let mut stripped = String::new();
            for (k, seg) in raw.split('\x1b').enumerate() {
                stripped.push_str(if k == 0 { seg } else { &seg[seg.find('m').expect("SGR ends in m") + 1..] });
            }
            proptest::prop_assert_eq!(stripped, src);
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    const LEN: usize = 8;

    fn any_bytes() -> ([u8; LEN], usize) {
        let bytes: [u8; LEN] = kani::any();
        let len: usize = kani::any();
        kani::assume(len >= 1 && len <= LEN);
        (bytes, len)
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn number_len_in_bounds() {
        let (bytes, len) = any_bytes();
        let start = usize::from(kani::any::<bool>());
        let limit: usize = kani::any();
        kani::assume(start <= limit && limit <= len);
        let n = number_len(&bytes[..len], start, kani::any(), kani::any(), limit);
        assert!(n >= start && n <= limit);
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn bracketed_len_in_bounds() {
        let (bytes, len) = any_bytes();
        let depth: usize = kani::any();
        kani::assume(depth <= usize::MAX - len);
        let (n, remaining) = bracketed_len(&bytes[..len], depth);
        assert!(n <= len && remaining <= depth + len);
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn variable_len_in_bounds() {
        let (bytes, len) = any_bytes();
        let n = variable_len(&bytes[..len]);
        assert!(n >= 1 && n <= len);
    }
}
