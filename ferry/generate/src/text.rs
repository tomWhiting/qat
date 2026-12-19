//! Names, literals and text rules shared by every stage. Each function gives
//! the same text as the JavaScript it was first written in, including where
//! that depends on UTF-16 order or on a regular expression.

use std::cmp::Ordering;

use crate::error::Error;

const KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
    "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "yield", "try", "gen",
];

pub fn is_keyword(name: &str) -> bool {
    KEYWORDS.contains(&name)
}

/// The words of a name: runs of ASCII letters and digits, split again where a
/// lower-case letter or digit meets an upper-case letter and before the last
/// capital of a run of capitals that a lower-case letter follows.
pub fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for chunk in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        if chunk.is_empty() {
            continue;
        }
        let bytes = chunk.as_bytes();
        let mut spaced: Vec<u8> = Vec::with_capacity(bytes.len() + 4);
        for (at, byte) in bytes.iter().copied().enumerate() {
            spaced.push(byte);
            let lower = byte.is_ascii_lowercase() || byte.is_ascii_digit();
            if lower && bytes.get(at + 1).is_some_and(u8::is_ascii_uppercase) {
                spaced.push(b' ');
            }
        }
        let mut split: Vec<u8> = Vec::with_capacity(spaced.len() + 4);
        let mut at = 0;
        while at < spaced.len() {
            if !spaced[at].is_ascii_uppercase() {
                split.push(spaced[at]);
                at += 1;
                continue;
            }
            let mut end = at;
            while end < spaced.len() && spaced[end].is_ascii_uppercase() {
                end += 1;
            }
            let breaks = end - at >= 2 && spaced.get(end).is_some_and(u8::is_ascii_lowercase);
            if breaks {
                split.extend_from_slice(&spaced[at..end - 1]);
                split.push(b' ');
                split.push(spaced[end - 1]);
            } else {
                split.extend_from_slice(&spaced[at..end]);
            }
            at = end;
        }
        for word in split.split(|byte| *byte == b' ') {
            if !word.is_empty() {
                out.push(String::from_utf8_lossy(word).into_owned());
            }
        }
    }
    out
}

/// A Rust value identifier for a TypeScript name.
pub fn snake(text: &str) -> String {
    let mut name = words(text)
        .iter()
        .map(|word| word.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("_");
    if name.is_empty() {
        name.push('x');
    }
    if name.as_bytes()[0].is_ascii_digit() {
        name.insert(0, 'n');
    }
    if matches!(name.as_str(), "self" | "super" | "crate" | "Self") {
        return format!("{name}_");
    }
    if is_keyword(&name) {
        format!("r#{name}")
    } else {
        name
    }
}

/// A Rust type identifier for a TypeScript name or literal value.
pub fn pascal(text: &str) -> String {
    let mut name = String::new();
    for word in words(text) {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            name.push(first.to_ascii_uppercase());
            name.push_str(chars.as_str());
        }
    }
    if name.is_empty() {
        for ch in text.chars() {
            name.push_str(&format!("U{:x}", u32::from(ch)));
        }
        if name.is_empty() {
            name.push_str("Empty");
        }
    }
    if name.as_bytes()[0].is_ascii_digit() {
        name.insert(0, 'N');
    }
    if name == "Self" {
        "Self_".to_owned()
    } else {
        name
    }
}

/// A snake-case name without the raw-identifier prefix.
pub fn bare(name: &str) -> &str {
    name.strip_prefix("r#").unwrap_or(name)
}

/// A Rust string literal.
pub fn rs(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        let code = u32::from(ch);
        if ch == '"' || ch == '\\' {
            out.push('\\');
            out.push(ch);
        } else if !(0x20..=0x7e).contains(&code) {
            out.push_str(&format!("\\u{{{code:x}}}"));
        } else {
            out.push(ch);
        }
    }
    out.push('"');
    out
}

/// The Rust module a source file's declarations go to.
pub fn module_of(file: &str) -> Vec<String> {
    let file = file.strip_prefix("src/").unwrap_or(file);
    let stem = match file.rfind('.') {
        Some(dot)
            if dot + 1 < file.len()
                && file[dot + 1..].bytes().all(|b| b.is_ascii_lowercase()) =>
        {
            &file[..dot]
        }
        _ => file,
    };
    stem.split('/')
        .map(|part| {
            let name = snake(part);
            let name = bare(&name);
            if is_keyword(name) {
                format!("{name}_")
            } else {
                name.to_owned()
            }
        })
        .collect()
}

/// A module name for an accessor or method: a keyword gains an underscore.
pub fn mod_name(text: &str) -> String {
    let name = snake(text);
    match name.strip_prefix("r#") {
        Some(rest) => format!("{rest}_"),
        None => name,
    }
}

/// Order of two strings by UTF-16 code units, as JavaScript compares them.
pub fn cmp_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// The first `units` UTF-16 code units of a text. A character that would be
/// cut in half is left out.
pub fn take_utf16(text: &str, units: usize) -> &str {
    let mut used = 0;
    for (at, ch) in text.char_indices() {
        used += ch.len_utf16();
        if used > units {
            return &text[..at];
        }
    }
    text
}

fn is_word(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// A reason without the probe values it was observed with. Those values
/// number themselves by position among all operations, so leaving them in
/// would change unrelated output whenever an operation is added.
pub fn calm(text: &str) -> String {
    const PROBE: &str = "<probe>";
    // `zq`, letters, digits, then `qz` if it follows.
    let chars: Vec<char> = text.chars().collect();
    let mut first = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        if chars[at] == 'z' && chars.get(at + 1) == Some(&'q') {
            let mut end = at + 2;
            while chars.get(end).is_some_and(char::is_ascii_lowercase) {
                end += 1;
            }
            let digits = end;
            while chars.get(end).is_some_and(char::is_ascii_digit) {
                end += 1;
            }
            if end > digits {
                if chars.get(end) == Some(&'q') && chars.get(end + 1) == Some(&'z') {
                    end += 2;
                }
                first.push_str(PROBE);
                at = end;
                continue;
            }
        }
        first.push(chars[at]);
        at += 1;
    }
    // A whole number of seven or more digits that starts with 7.
    let chars: Vec<char> = first.chars().collect();
    let mut second = String::with_capacity(first.len());
    let mut at = 0;
    while at < chars.len() {
        let boundary = at == 0 || !is_word(chars[at - 1]);
        if chars[at] == '7' && boundary {
            let mut end = at;
            while chars.get(end).is_some_and(char::is_ascii_digit) {
                end += 1;
            }
            if end - at >= 7 && !chars.get(end).is_some_and(|ch| is_word(*ch)) {
                second.push_str(PROBE);
                at = end;
                continue;
            }
        }
        second.push(chars[at]);
        at += 1;
    }
    // An instant in 2001 with no milliseconds, as probe dates are written.
    let chars: Vec<char> = second.chars().collect();
    let shape: Vec<char> = "2001-dd-ddTdd:dd:dd.000Z".chars().collect();
    let mut third = String::with_capacity(second.len());
    let mut at = 0;
    while at < chars.len() {
        let matches = chars.len() - at >= shape.len()
            && shape.iter().enumerate().all(|(n, want)| {
                let ch = chars[at + n];
                if *want == 'd' {
                    ch.is_ascii_digit()
                } else {
                    ch == *want
                }
            });
        if matches {
            third.push_str(PROBE);
            at += shape.len();
        } else {
            third.push(chars[at]);
            at += 1;
        }
    }
    third
}

/// How a URL part is percent-encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoding {
    /// Characters sent literally besides ASCII letters and digits.
    pub safe: String,
    /// Characters the SDK refused.
    pub rejected: String,
    pub space_as_plus: bool,
    /// Text beyond ASCII is passed on as given rather than percent-encoded.
    pub raw: bool,
    /// Why the encoding could not be derived, when it could not.
    pub unknown: Option<String>,
}

/// A name as the SDK would write it into a URL under an encoding.
pub fn encode_name(name: &str, encoding: &Encoding) -> String {
    let mut out = String::new();
    for byte in name.bytes() {
        let ch = char::from(byte);
        if byte.is_ascii_alphanumeric() || (byte < 0x80 && encoding.safe.contains(ch)) {
            out.push(ch);
        } else if byte == b' ' && encoding.space_as_plus {
            out.push('+');
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The subset of regular expressions the settings use: literal text of
/// letters, digits, `-`, `_` and spaces, optionally anchored with `^` at the
/// start and `$` at the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    literal: String,
    start: bool,
    end: bool,
}

impl Pattern {
    pub fn parse(pattern: &str) -> Result<Pattern, Error> {
        let (start, rest) = match pattern.strip_prefix('^') {
            Some(rest) => (true, rest),
            None => (false, pattern),
        };
        let (end, literal) = match rest.strip_suffix('$') {
            Some(literal) => (true, literal),
            None => (false, rest),
        };
        let plain = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | ' ');
        if !literal.chars().all(plain) {
            return Err(Error::Pattern {
                pattern: pattern.to_owned(),
                reason: "only literal letters, digits, '-', '_' and spaces between an optional ^ and $ are read",
            });
        }
        Ok(Pattern {
            literal: literal.to_owned(),
            start,
            end,
        })
    }

    pub fn test(&self, text: &str) -> bool {
        match (self.start, self.end) {
            (true, true) => text == self.literal,
            (true, false) => text.starts_with(&self.literal),
            (false, true) => text.ends_with(&self.literal),
            (false, false) => text.contains(&self.literal),
        }
    }
}
