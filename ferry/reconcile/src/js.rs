//! The parts of ECMAScript behaviour the reference output depends on.
//!
//! The reference was produced by a JavaScript program, so member order,
//! number text, string conversion and a handful of text operations follow
//! that language's rules. Each rule lives here, once.

use std::cmp::Ordering;

/// The array index a property key denotes, if it is a canonical one.
///
/// An object lists such keys first, in ascending numeric order, whatever
/// order they were written in.
pub fn index_key(key: &str) -> Option<u32> {
    let bytes = key.as_bytes();
    let canonical = match bytes {
        [] => false,
        [b'0'] => true,
        [b'1'..=b'9', rest @ ..] => rest.iter().all(u8::is_ascii_digit),
        _ => false,
    };
    if !canonical || bytes.len() > 10 {
        return None;
    }
    // The largest array index is 2^32 - 2.
    key.parse::<u32>().ok().filter(|&index| index < u32::MAX)
}

/// Members in the order an object would list them: a key assigned twice
/// keeps its first position and its last value, and index keys come first.
pub fn object_order<T>(members: Vec<(String, T)>) -> Vec<(String, T)> {
    let plain = members.iter().enumerate().all(|(at, (key, _))| {
        index_key(key).is_none() && members[..at].iter().all(|m| m.0 != *key)
    });
    if plain {
        return members;
    }
    let mut unique: Vec<(String, T)> = Vec::with_capacity(members.len());
    for (key, value) in members {
        match unique.iter_mut().find(|member| member.0 == key) {
            Some(member) => member.1 = value,
            None => unique.push((key, value)),
        }
    }
    let (mut indexed, named): (Vec<_>, Vec<_>) = unique
        .into_iter()
        .partition(|(key, _)| index_key(key).is_some());
    indexed.sort_by_key(|(key, _)| index_key(key));
    indexed.extend(named);
    indexed
}

/// The order `<` and the default `sort` give strings: by UTF-16 code unit.
pub fn compare(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Whether a character is white space or a line terminator to `trim`.
fn is_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{D}'
            | ' '
            | '\u{A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// Whether `.` in a pattern without the `s` flag would refuse the character.
pub fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// Case-insensitive search for an ASCII word, as `/word/i` tests.
pub fn contains_ignoring_case(text: &str, word: &str) -> bool {
    let (text, word) = (text.as_bytes(), word.as_bytes());
    !word.is_empty()
        && text
            .windows(word.len())
            .any(|window| window.eq_ignore_ascii_case(word))
}

/// `Number(text)` for the forms a pointer segment or a status can take.
///
/// Decimal, hexadecimal, octal and binary literals, the infinities and
/// white space are handled as the language does; anything else is NaN.
pub fn number(text: &str) -> f64 {
    let text = trim(text);
    if text.is_empty() {
        return 0.0;
    }
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ] {
        if let Some(digits) = text.strip_prefix(prefix) {
            if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
                return f64::NAN;
            }
            return digits
                .chars()
                .filter_map(|c| c.to_digit(radix))
                .fold(0.0, |value, digit| {
                    value * f64::from(radix) + f64::from(digit)
                });
        }
    }
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if unsigned == "Infinity" {
        return if text.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    if !decimal_literal(unsigned) {
        return f64::NAN;
    }
    text.parse().unwrap_or(f64::NAN)
}

/// Digits with an optional fraction and exponent, at least one digit in the
/// mantissa: `1`, `1.`, `.5`, `1.5e-3`.
fn decimal_literal(text: &str) -> bool {
    let (mantissa, exponent) = match text.find(['e', 'E']) {
        Some(at) => (&text[..at], Some(&text[at + 1..])),
        None => (text, None),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(fraction) || (whole.is_empty() && fraction.is_empty()) {
        return false;
    }
    match exponent {
        None => true,
        Some(exponent) => {
            let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
            !exponent.is_empty() && digits(exponent)
        }
    }
}

/// The element of an array a pointer segment selects, as `array[Number(s)]`.
pub fn array_index(segment: &str, length: usize) -> Option<usize> {
    let value = number(segment);
    if !value.is_finite() || value < 0.0 || value.fract() != 0.0 || value >= length as f64 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked above: a whole number from zero to below the length"
    )]
    Some(value as usize)
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// `decodeURIComponent`: `None` where it would throw, on a malformed escape
/// or escaped bytes that are not UTF-8.
pub fn decode_uri_component(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'%' {
            let rest = &text[at..];
            let end = rest.find('%').unwrap_or(rest.len());
            out.push_str(&rest[..end]);
            at += end;
            continue;
        }
        let mut run = Vec::new();
        while at < bytes.len() && bytes[at] == b'%' {
            let high = hex(*bytes.get(at + 1)?)?;
            let low = hex(*bytes.get(at + 2)?)?;
            run.push(high << 4 | low);
            at += 3;
        }
        out.push_str(std::str::from_utf8(&run).ok()?);
    }
    Some(out)
}

/// The name and value pairs of a query string, as `URLSearchParams` reads
/// them: `+` is a space, escapes are decoded and bytes that are not UTF-8
/// become U+FFFD.
pub fn query_pairs(query: &str) -> Vec<(String, String)> {
    let query = query.strip_prefix('?').unwrap_or(query);
    let decode = |part: &str| -> String {
        let bytes = part.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut at = 0;
        while at < bytes.len() {
            let escaped = (bytes[at] == b'%')
                .then(|| Some(hex(*bytes.get(at + 1)?)? << 4 | hex(*bytes.get(at + 2)?)?))
                .flatten();
            match (bytes[at], escaped) {
                (_, Some(byte)) => {
                    out.push(byte);
                    at += 3;
                }
                (b'+', None) => {
                    out.push(b' ');
                    at += 1;
                }
                (byte, None) => {
                    out.push(byte);
                    at += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    query
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            (decode(name), decode(value))
        })
        .collect()
}

/// A string as `JSON.stringify` writes it.
pub fn quote(text: &str) -> String {
    ferry_rt::Json::String(text.to_owned()).to_text()
}

/// A finite number as `Number::toString` writes it.
pub fn number_text(value: f64) -> Option<String> {
    ferry_rt::Number::from_f64(value).map(|number| number.as_str().to_owned())
}
