use lodestone_json::Value;
use std::fmt::Write as _;
#[expect(
    clippy::disallowed_types,
    reason = "one encoded request field, bounded by the prompt or event size"
)]
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c)
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[expect(
    clippy::disallowed_types,
    reason = "decoded fields are owned independently of the RPC line"
)]
pub trait Json<'a> {
    fn get(self, k: &str) -> Option<Value<'a>>;
    fn text(self, k: &str) -> String;
    fn raw_id(self) -> String;
}
#[expect(
    clippy::disallowed_types,
    reason = "decode only selected fields from the bounded RPC line"
)]
impl<'a> Json<'a> for Value<'a> {
    fn get(self, k: &str) -> Option<Value<'a>> {
        self.children()
            .find(|c| c.key.is_some_and(|key| key.equals_str(k)))
            .map(|c| c.value)
    }
    fn text(self, k: &str) -> String {
        self.get(k).map(decode).unwrap_or_default()
    }
    fn raw_id(self) -> String {
        String::from_utf8_lossy(self.raw()).into_owned()
    }
}
#[expect(
    clippy::disallowed_types,
    reason = "scratch bytes for one field of the current event"
)]
pub fn decode(value: Value<'_>) -> String {
    let mut bytes = Vec::new();
    let _ = value.decode(|_, piece| bytes.extend_from_slice(piece));
    String::from_utf8(bytes).unwrap_or_default()
}

/// Whether two JSON values are written the same way apart from the spacing
/// between tokens. One pass over both, no lookups and nothing held, so the
/// work is at most their combined length. Members in another order, an
/// escape spelled differently or a repeated name make them differ, and a
/// caller in doubt keeps both.
pub fn same(a: Value<'_>, b: Value<'_>) -> bool {
    // Valid JSON has spacing only between tokens, never inside a string
    // unless it is part of the text.
    fn tokens(raw: &[u8]) -> impl Iterator<Item = u8> + '_ {
        let (mut text, mut escaped) = (false, false);
        raw.iter().copied().filter(move |&byte| {
            if text {
                (text, escaped) = (escaped || byte != b'"', !escaped && byte == b'\\');
                return true;
            }
            text = byte == b'"';
            !matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
        })
    }
    tokens(a.raw()).eq(tokens(b.raw()))
}

/// A string's text up to `limit` bytes with its full decoded length, or
/// that much of any other value as written. Nothing past the limit is held.
#[expect(
    clippy::disallowed_types,
    reason = "scratch for one value, bounded by the caller's limit"
)]
pub fn within(value: Value<'_>, limit: usize) -> (String, usize) {
    let raw = value.raw();
    let mut bytes = Vec::new();
    let mut size = 0;
    let mut take = |piece: &[u8]| {
        size += piece.len();
        let room = limit.saturating_sub(bytes.len());
        bytes.extend_from_slice(&piece[..piece.len().min(room)]);
    };
    if raw.first() == Some(&b'"') {
        let _ = value.decode(|_, piece| take(piece));
    } else {
        take(raw);
    }
    // A cut can fall inside a character.
    let valid = std::str::from_utf8(&bytes).map_or_else(|e| e.valid_up_to(), str::len);
    bytes.truncate(valid);
    (String::from_utf8(bytes).unwrap_or_default(), size)
}

/// Readable `name: value` lines for any JSON value, for showing a tool's
/// arguments or structured result without its envelope. Nested members are
/// named by path. A multi-line string follows its name, indented. Members
/// whose path is in `skip` are left out for a caller that shows them itself.
/// Names, indentation and line breaks count towards `limit`. A listing cut
/// there ends with a `…` line, which alone may pass it.
#[expect(
    clippy::disallowed_types,
    reason = "one bounded display section and the path of the member being written"
)]
pub fn fields(out: &mut String, value: Value<'_>, skip: &[&str], limit: usize) {
    outline(out, value, skip, limit, usize::MAX)
}

/// The same lines with each value held to `each` bytes and its full size
/// stated, so one long text cannot crowd out the members after it.
#[expect(clippy::disallowed_types, reason = "see `fields`")]
pub fn outline(out: &mut String, value: Value<'_>, skip: &[&str], limit: usize, each: usize) {
    let start = out.len();
    let mut path = String::new();
    if !walk(out, value, &mut path, skip, (start + limit, each), 0) {
        if out.len() > start && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push('…');
    }
    if out.ends_with('\n') {
        out.pop();
    }
}

#[expect(clippy::disallowed_types, reason = "see `fields`")]
fn walk(
    out: &mut String,
    value: Value<'_>,
    path: &mut String,
    skip: &[&str],
    (end, each): (usize, usize),
    depth: usize,
) -> bool {
    let raw = value.raw();
    let nested = matches!(raw.first(), Some(b'{' | b'['));
    if nested && depth < 6 && value.children().next().is_some() {
        let list = raw[0] == b'[';
        for (n, child) in value.children().enumerate() {
            let mark = path.len();
            if list {
                let _ = write!(path, "[{n}]");
            } else {
                let name = child.key.map_or_else(String::new, |key| within(key, 256).0);
                if mark > 0 {
                    path.push('.');
                }
                path.extend(
                    name.chars()
                        .take(64)
                        .map(|c| if c.is_control() { ' ' } else { c }),
                );
                if skip.contains(&path.as_str()) {
                    path.truncate(mark);
                    continue;
                }
            }
            let more = walk(out, child.value, path, skip, (end, each), depth + 1);
            path.truncate(mark);
            if !more {
                return false;
            }
        }
        return true;
    }
    // Names, separators, indentation and line breaks all count, so what
    // is written never passes `end`. A name with no room for any of its
    // value is not written at all.
    let mark = out.len();
    if !path.is_empty() {
        out.push_str(path);
        out.push(':');
    }
    let named = out.len();
    if named >= end {
        out.truncate(mark);
        return false;
    }
    // Hold no more of a value than can be shown: its allowance, or one
    // byte past the room left, which is enough to know it did not fit.
    let room = end - out.len();
    let (mut text, size) = within(value, each.min(room.saturating_add(1)));
    let whole = size == text.len() || size > each;
    if size > each {
        text.truncate(text.floor_char_boundary(each));
        let _ = write!(text, "… ({size} bytes)");
    }
    if path.is_empty() {
        out.push_str(&text);
    } else if text.contains('\n') {
        for line in text.split('\n') {
            if out.len() > end {
                break;
            }
            out.push_str("\n  ");
            out.push_str(line);
        }
    } else {
        out.push(' ');
        out.push_str(&text);
    }
    if out.len() > end {
        out.truncate(out.floor_char_boundary(end));
        if out[named..].trim().is_empty() {
            out.truncate(mark);
        }
        return false;
    }
    out.push('\n');
    whole
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_value_is_told_by_its_tokens_alone() {
        let whole = r#"{"a":{"x":1,"y":[1,{"k":"v w"}]},"b":"two","c":null}"#;
        for (other, expected) in [
            (whole, true),
            (
                "{ \"a\" : {\"x\":1, \"y\": [ 1,\n{\"k\":\t\"v w\"} ] },\r\n \"b\":\"two\", \"c\":null }",
                true,
            ),
            // Spacing inside a string is part of the text.
            (
                r#"{"a":{"x":1,"y":[1,{"k":"vw"}]},"b":"two","c":null}"#,
                false,
            ),
            (
                r#"{"a":{"x":1,"y":[1,{"k":"v  w"}]},"b":"two","c":null}"#,
                false,
            ),
            // Another order, less, more or a repeated name is not the same.
            (
                r#"{"b":"two","a":{"x":1,"y":[1,{"k":"v w"}]},"c":null}"#,
                false,
            ),
            (r#"{"a":{"x":1,"y":[1,{"k":"v w"}]},"b":"two"}"#, false),
            (
                r#"{"a":{"x":1,"y":[1,{"k":"v w"}]},"b":"two","c":null,"c":1}"#,
                false,
            ),
            (
                r#"{"a":{"x":1.0,"y":[1,{"k":"v w"}]},"b":"two","c":null}"#,
                false,
            ),
        ] {
            let (a, b) = (whole.as_bytes(), other.as_bytes());
            assert_eq!(
                same(Value::parse(a).unwrap(), Value::parse(b).unwrap()),
                expected,
                "{other}"
            );
        }
        // A quote after an escaped backslash ends the string.
        let (a, b) = (br#"["a\\", "b c"]"#, br#"["a\\","b c" ]"#);
        assert!(same(Value::parse(a).unwrap(), Value::parse(b).unwrap()));
        let (a, b) = (br#"["a\" ,b"]"#, br#"["a\",b"]"#);
        assert!(!same(Value::parse(a).unwrap(), Value::parse(b).unwrap()));
    }

    #[test]
    #[expect(clippy::disallowed_types, reason = "one small rendered fixture")]
    fn fields_name_nested_members_and_state_their_limit() {
        let raw = br#"{"command":"ls","timeout":5,"flag":true,"none":null,"note":"a\nb","deep":{"list":[1,{"k":"v"}],"empty":{}},"tab\tkey":"x"}"#;
        let mut out = String::new();
        fields(&mut out, Value::parse(raw).unwrap(), &["command"], 4096);
        assert_eq!(
            out,
            "timeout: 5\nflag: true\nnone: null\nnote:\n  a\n  b\ndeep.list[0]: 1\ndeep.list[1].k: v\ndeep.empty: {}\ntab key: x"
        );
        let mut out = String::new();
        fields(&mut out, Value::parse(raw).unwrap(), &[], 24);
        assert_eq!(out, "command: ls\ntimeout: 5\n…");
        let mut out = String::new();
        fields(&mut out, Value::parse(raw).unwrap(), &[], 20);
        assert_eq!(out, "command: ls\n…");
        // An outline states the size of what it shortens and carries on.
        let long = br#"{"stdout":"0123456789abcdef","interrupted":false,"file":{"content":"line\nline\nline","lines":3}}"#;
        let mut out = String::new();
        outline(&mut out, Value::parse(long).unwrap(), &[], 4096, 8);
        assert_eq!(
            out,
            "stdout: 01234567… (16 bytes)\ninterrupted: false\nfile.content:\n  line\n  lin… (14 bytes)\nfile.lines: 3"
        );
        for (raw, text) in [
            ("\"plain\\ntext\"", "plain\ntext"),
            ("[]", "[]"),
            ("7", "7"),
        ] {
            let mut out = String::new();
            fields(&mut out, Value::parse(raw.as_bytes()).unwrap(), &[], 64);
            assert_eq!(out, text);
        }
        // A path names a nested member to leave out.
        let mut out = String::new();
        let skip = ["deep.list", "note", "list"];
        fields(&mut out, Value::parse(raw).unwrap(), &skip, 4096);
        assert_eq!(
            out,
            "command: ls\ntimeout: 5\nflag: true\nnone: null\ndeep.empty: {}\ntab key: x"
        );
        // Names, indentation and line breaks count towards the limit. Only
        // the mark that says a listing was cut may pass it.
        let lines = format!(r#"{{"first":1,"log":"{}","last":2}}"#, "ab\\n".repeat(400));
        for limit in [0, 1, 7, 8, 9, 12, 13, 14, 40, 41, 64, 1000] {
            let mut out = String::from("kept ");
            fields(
                &mut out,
                Value::parse(lines.as_bytes()).unwrap(),
                &[],
                limit,
            );
            let added = &out["kept ".len()..];
            assert!(
                added.ends_with('…') && added.len() <= limit + "\n…".len(),
                "{limit}: {added:?}"
            );
            // A name is written whole with some of its value, or not at all.
            assert!(
                ["…", "first: 1\n…"].contains(&added) || added.starts_with("first: 1\nlog:\n  a"),
                "{limit}: {added:?}"
            );
        }
        // A long value costs what is shown of it, whatever its size.
        let big = format!(r#"{{"a":"{}","b":1}}"#, "é".repeat(50_000));
        let value = Value::parse(big.as_bytes()).unwrap();
        let (held, size) = within(value.get("a").unwrap(), 9);
        assert_eq!((held.as_str(), size), ("éééé", 100_000));
        let mut out = String::new();
        outline(&mut out, value, &[], 64, 9);
        assert_eq!(out, "a: éééé… (100000 bytes)\nb: 1");
        let mut out = String::new();
        fields(&mut out, value, &[], 9);
        assert_eq!(out, "a: ééé\n…");
        // Past the depth bound a member is shown as it was written.
        let deep = br#"{"a":{"b":{"c":{"d":{"e":{"f":{"g":1}}}}}}}"#;
        let mut out = String::new();
        fields(&mut out, Value::parse(deep).unwrap(), &[], 64);
        assert_eq!(out, r#"a.b.c.d.e.f: {"g":1}"#);
    }
}
