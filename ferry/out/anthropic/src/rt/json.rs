//! A lossless JSON value, a strict parser and a `JSON.stringify`-compatible
//! writer.
//!
//! Objects keep member order and duplicate keys. Numbers keep their source
//! text, so a value that is parsed and written again is unchanged even when it
//! does not fit a double or an `i64`.

use std::fmt;

/// Deepest permitted nesting of arrays and objects when parsing.
pub const MAX_DEPTH: usize = 256;

/// A JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    Array(Vec<Json>),
    /// Members in source order. Duplicate keys are kept.
    Object(Vec<(String, Json)>),
}

/// A JSON number held as validated source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Number(String);

/// Why input was not accepted as JSON, with the byte offset of the failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError {
    pub offset: usize,
    pub message: &'static str,
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid JSON at byte {}: {}", self.offset, self.message)
    }
}

impl std::error::Error for JsonError {}

/// Returns the end of the RFC 8259 number starting at `start`, if one starts there.
fn scan_number(bytes: &[u8], start: usize) -> Option<usize> {
    let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    let mut i = start;
    if bytes.get(i) == Some(&b'-') {
        i += 1;
    }
    match bytes.get(i) {
        Some(b'0') => i += 1,
        Some(b'1'..=b'9') => {
            while digit(i) {
                i += 1;
            }
        }
        _ => return None,
    }
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        if !digit(i) {
            return None;
        }
        while digit(i) {
            i += 1;
        }
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(bytes.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        if !digit(i) {
            return None;
        }
        while digit(i) {
            i += 1;
        }
    }
    Some(i)
}

impl Number {
    /// Accepts exactly the RFC 8259 number grammar.
    pub fn parse(text: &str) -> Option<Number> {
        (scan_number(text.as_bytes(), 0) == Some(text.len())).then(|| Number(text.to_owned()))
    }

    pub fn from_i64(value: i64) -> Number {
        Number(value.to_string())
    }

    pub fn from_u64(value: u64) -> Number {
        Number(value.to_string())
    }

    /// Formats as ECMAScript `Number::toString` does. NaN and the infinities
    /// have no JSON form and give `None`.
    pub fn from_f64(value: f64) -> Option<Number> {
        if !value.is_finite() {
            return None;
        }
        if value == 0.0 {
            return Some(Number("0".to_owned()));
        }
        // `{:e}` yields the shortest digits that round-trip, as `d.ddde±x`.
        let scientific = format!("{:e}", value.abs());
        let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
        let exponent: i32 = exponent.parse().unwrap_or(0);
        let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
        let count = digits.len() as i32;
        let point = exponent + 1;

        let mut text = String::new();
        if value < 0.0 {
            text.push('-');
        }
        if count <= point && point <= 21 {
            text.push_str(&digits);
            text.extend(std::iter::repeat_n('0', (point - count) as usize));
        } else if 0 < point && point <= 21 {
            let (whole, fraction) = digits.split_at(point as usize);
            text.push_str(whole);
            text.push('.');
            text.push_str(fraction);
        } else if -6 < point && point <= 0 {
            text.push_str("0.");
            text.extend(std::iter::repeat_n('0', (-point) as usize));
            text.push_str(&digits);
        } else {
            let (first, rest) = digits.split_at(1);
            text.push_str(first);
            if !rest.is_empty() {
                text.push('.');
                text.push_str(rest);
            }
            text.push('e');
            text.push(if point - 1 < 0 { '-' } else { '+' });
            text.push_str(&(point - 1).unsigned_abs().to_string());
        }
        Some(Number(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The sign and magnitude when the text denotes an integer, found by
    /// decimal arithmetic on the text. `1.0` and `1e3` are integers.
    fn integer(&self) -> Option<(bool, u128)> {
        let text = self.0.as_bytes();
        let (negative, text) = match text.split_first() {
            Some((b'-', rest)) => (true, rest),
            _ => (false, text),
        };
        let (mantissa, exponent) = match text.iter().position(|b| matches!(b, b'e' | b'E')) {
            Some(at) => (&text[..at], &text[at + 1..]),
            None => (text, &text[text.len()..]),
        };
        let (whole, fraction) = match mantissa.iter().position(|b| *b == b'.') {
            Some(at) => (&mantissa[..at], &mantissa[at + 1..]),
            None => (mantissa, &mantissa[mantissa.len()..]),
        };
        let mut digits: Vec<u8> = whole
            .iter()
            .chain(fraction)
            .copied()
            .skip_while(|b| *b == b'0')
            .collect();
        if digits.is_empty() {
            return Some((negative, 0));
        }

        // A u128 holds at most 39 decimal digits, so larger exponents saturate.
        const LIMIT: i64 = 1_000_000;
        let (exponent_negative, exponent) = match exponent.split_first() {
            Some((b'-', rest)) => (true, rest),
            Some((b'+', rest)) => (false, rest),
            _ => (false, exponent),
        };
        let mut scale: i64 = 0;
        for byte in exponent {
            scale = (scale * 10 + i64::from(byte - b'0')).min(LIMIT);
        }
        if exponent_negative {
            scale = -scale;
        }
        scale -= i64::try_from(fraction.len()).unwrap_or(LIMIT).min(LIMIT);

        if scale < 0 {
            let cut = usize::try_from(-scale).ok()?;
            if cut >= digits.len() {
                return None;
            }
            let keep = digits.len() - cut;
            if digits[keep..].iter().any(|b| *b != b'0') {
                return None;
            }
            digits.truncate(keep);
        } else {
            let zeros = usize::try_from(scale).ok()?;
            if digits.len().saturating_add(zeros) > 39 {
                return None;
            }
            digits.extend(std::iter::repeat_n(b'0', zeros));
        }
        if digits.len() > 39 {
            return None;
        }
        let mut magnitude: u128 = 0;
        for digit in digits {
            magnitude = magnitude
                .checked_mul(10)?
                .checked_add(u128::from(digit - b'0'))?;
        }
        Some((negative, magnitude))
    }

    /// `Some` only when the text denotes an integer that an `i64` holds
    /// exactly. No floating-point rounding is involved.
    pub fn as_i64(&self) -> Option<i64> {
        let (negative, magnitude) = self.integer()?;
        if negative {
            0i64.checked_sub_unsigned(u64::try_from(magnitude).ok()?)
        } else {
            i64::try_from(magnitude).ok()
        }
    }

    /// `Some` only when the text denotes an integer that a `u64` holds exactly.
    pub fn as_u64(&self) -> Option<u64> {
        let (negative, magnitude) = self.integer()?;
        if negative && magnitude != 0 {
            return None;
        }
        u64::try_from(magnitude).ok()
    }

    /// The nearest double. Magnitudes beyond the double range give an infinity.
    pub fn as_f64(&self) -> f64 {
        self.0.parse().unwrap_or(f64::NAN)
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

impl Parser<'_> {
    fn fail<T>(&self, message: &'static str) -> Result<T, JsonError> {
        Err(JsonError {
            offset: self.pos,
            message,
        })
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Result<Json, JsonError> {
        if self.text.as_bytes()[self.pos..].starts_with(word.as_bytes()) {
            self.pos += word.len();
            Ok(value)
        } else {
            self.fail("expected a value")
        }
    }

    /// `depth` counts the arrays and objects that enclose this value.
    fn value(&mut self, depth: usize) -> Result<Json, JsonError> {
        match self.peek() {
            None => self.fail("unexpected end of input"),
            Some(b'n') => self.literal("null", Json::Null),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'"') => self.string().map(Json::String),
            Some(b'-' | b'0'..=b'9') => match scan_number(self.text.as_bytes(), self.pos) {
                Some(end) => {
                    let number = Number(self.text[self.pos..end].to_owned());
                    self.pos = end;
                    Ok(Json::Number(number))
                }
                None => self.fail("invalid number"),
            },
            Some(b'[') => {
                if depth >= MAX_DEPTH {
                    return self.fail("nesting too deep");
                }
                self.pos += 1;
                self.array(depth + 1)
            }
            Some(b'{') => {
                if depth >= MAX_DEPTH {
                    return self.fail("nesting too deep");
                }
                self.pos += 1;
                self.object(depth + 1)
            }
            Some(_) => self.fail("expected a value"),
        }
    }

    fn array(&mut self, depth: usize) -> Result<Json, JsonError> {
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            self.skip_whitespace();
            items.push(self.value(depth)?);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                None => return self.fail("unexpected end of input"),
                Some(_) => return self.fail("expected ',' or ']'"),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Json, JsonError> {
        let mut members = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(members));
        }
        loop {
            self.skip_whitespace();
            match self.peek() {
                Some(b'"') => {}
                None => return self.fail("unexpected end of input"),
                Some(_) => return self.fail("expected a member name"),
            }
            let key = self.string()?;
            self.skip_whitespace();
            match self.peek() {
                Some(b':') => self.pos += 1,
                None => return self.fail("unexpected end of input"),
                Some(_) => return self.fail("expected ':'"),
            }
            self.skip_whitespace();
            let value = self.value(depth)?;
            members.push((key, value));
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(members));
                }
                None => return self.fail("unexpected end of input"),
                Some(_) => return self.fail("expected ',' or '}'"),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let mut unit = 0;
        for _ in 0..4 {
            let digit = match self.peek().map(char::from).and_then(|c| c.to_digit(16)) {
                Some(digit) => digit,
                None => return self.fail("invalid unicode escape"),
            };
            unit = unit * 16 + digit;
            self.pos += 1;
        }
        Ok(unit)
    }

    /// Parses a string whose opening quote is at `self.pos`.
    fn string(&mut self) -> Result<String, JsonError> {
        self.pos += 1;
        let mut out = String::new();
        let mut run = self.pos;
        loop {
            match self.peek() {
                None => return self.fail("unterminated string"),
                Some(b'"') => {
                    out.push_str(&self.text[run..self.pos]);
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    out.push_str(&self.text[run..self.pos]);
                    self.pos += 1;
                    let escape = self.peek();
                    self.pos += usize::from(escape.is_some());
                    match escape {
                        Some(b'"') => out.push('"'),
                        Some(b'\\') => out.push('\\'),
                        Some(b'/') => out.push('/'),
                        Some(b'b') => out.push('\u{8}'),
                        Some(b'f') => out.push('\u{c}'),
                        Some(b'n') => out.push('\n'),
                        Some(b'r') => out.push('\r'),
                        Some(b't') => out.push('\t'),
                        Some(b'u') => out.push(self.unicode_escape()?),
                        None => return self.fail("unterminated string"),
                        Some(_) => {
                            self.pos -= 1;
                            return self.fail("invalid escape");
                        }
                    }
                    run = self.pos;
                }
                Some(byte) if byte < 0x20 => {
                    return self.fail("control character in string");
                }
                Some(_) => self.pos += 1,
            }
        }
    }

    /// Decodes the scalar whose `\u` has just been consumed.
    fn unicode_escape(&mut self) -> Result<char, JsonError> {
        let start = self.pos;
        let unpaired = JsonError {
            offset: start,
            message: "unpaired surrogate escape",
        };
        let high = self.hex4()?;
        let scalar = match high {
            0xD800..=0xDBFF => {
                if !self.text.as_bytes()[self.pos..].starts_with(b"\\u") {
                    return Err(unpaired);
                }
                self.pos += 2;
                let low = self.hex4()?;
                if !(0xDC00..=0xDFFF).contains(&low) {
                    return Err(unpaired);
                }
                0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00)
            }
            0xDC00..=0xDFFF => return Err(unpaired),
            unit => unit,
        };
        char::from_u32(scalar).ok_or(unpaired)
    }
}

fn write_string(text: &str, out: &mut Vec<u8>) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push(b'"');
    let bytes = text.as_bytes();
    let mut run = 0;
    for (at, byte) in bytes.iter().copied().enumerate() {
        let short = match byte {
            b'"' => b'"',
            b'\\' => b'\\',
            0x08 => b'b',
            0x09 => b't',
            0x0A => b'n',
            0x0C => b'f',
            0x0D => b'r',
            0x00..=0x1F => 0,
            _ => continue,
        };
        out.extend_from_slice(&bytes[run..at]);
        run = at + 1;
        if short == 0 {
            out.extend_from_slice(b"\\u00");
            out.push(HEX[usize::from(byte >> 4)]);
            out.push(HEX[usize::from(byte & 0x0F)]);
        } else {
            out.push(b'\\');
            out.push(short);
        }
    }
    out.extend_from_slice(&bytes[run..]);
    out.push(b'"');
}

impl Json {
    /// Parses exactly one RFC 8259 value with optional surrounding whitespace.
    ///
    /// Rejected: invalid UTF-8, unpaired surrogate escapes (a Rust string
    /// cannot hold them) and nesting beyond [`MAX_DEPTH`].
    pub fn parse(bytes: &[u8]) -> Result<Json, JsonError> {
        let text = std::str::from_utf8(bytes).map_err(|error| JsonError {
            offset: error.valid_up_to(),
            message: "invalid UTF-8",
        })?;
        let mut parser = Parser { text, pos: 0 };
        parser.skip_whitespace();
        let value = parser.value(0)?;
        parser.skip_whitespace();
        if parser.pos != text.len() {
            return parser.fail("unexpected data after the value");
        }
        Ok(value)
    }

    /// Appends the compact form, byte-identical to `JSON.stringify` for the
    /// same value: only `"`, `\` and U+0000..U+001F are escaped and numbers
    /// are written verbatim.
    pub fn write(&self, out: &mut Vec<u8>) {
        match self {
            Json::Null => out.extend_from_slice(b"null"),
            Json::Bool(true) => out.extend_from_slice(b"true"),
            Json::Bool(false) => out.extend_from_slice(b"false"),
            Json::Number(number) => out.extend_from_slice(number.0.as_bytes()),
            Json::String(text) => write_string(text, out),
            Json::Array(items) => {
                out.push(b'[');
                for (at, item) in items.iter().enumerate() {
                    if at > 0 {
                        out.push(b',');
                    }
                    item.write(out);
                }
                out.push(b']');
            }
            Json::Object(members) => {
                out.push(b'{');
                for (at, (key, value)) in members.iter().enumerate() {
                    if at > 0 {
                        out.push(b',');
                    }
                    write_string(key, out);
                    out.push(b':');
                    value.write(out);
                }
                out.push(b'}');
            }
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }

    pub fn to_text(&self) -> String {
        // The writer copies whole `str` slices and adds ASCII only.
        String::from_utf8(self.to_bytes()).unwrap_or_default()
    }

    /// The JSON kind, as named in decode errors.
    pub fn kind(&self) -> &'static str {
        match self {
            Json::Null => "null",
            Json::Bool(_) => "boolean",
            Json::Number(_) => "number",
            Json::String(_) => "string",
            Json::Array(_) => "array",
            Json::Object(_) => "object",
        }
    }

    /// The first member with this key, when the value is an object.
    pub fn get(&self, key: &str) -> Option<&Json> {
        self.as_object()?
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, Json)]> {
        match self {
            Json::Object(members) => Some(members),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }
}
