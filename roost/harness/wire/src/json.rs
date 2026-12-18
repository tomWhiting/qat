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

/// Whether `whole` already states everything `part` does: each member of
/// an object in `part` is in `whole` with a value it covers, lists agree
/// item for item and anything else is the same text or the same token.
/// Member order and spacing do not matter. `1` and `1.0` are not the same
/// token, and nesting past 32 levels is not followed, so a doubt reads as
/// something more to show.
pub fn covers(whole: Value<'_>, part: Value<'_>) -> bool {
    fn at(whole: Value<'_>, part: Value<'_>, depth: usize) -> bool {
        let (a, b) = (whole.raw(), part.raw());
        match (a.first(), b.first()) {
            (Some(b'{'), Some(b'{')) if depth < 32 => part.children().all(|member| {
                member.key.is_some_and(|key| {
                    whole
                        .get(&decode(key))
                        .is_some_and(|held| at(held, member.value, depth + 1))
                })
            }),
            (Some(b'['), Some(b'[')) if depth < 32 => {
                let mut rest = whole.children();
                part.children()
                    .all(|p| rest.next().is_some_and(|w| at(w.value, p.value, depth + 1)))
                    && rest.next().is_none()
            }
            (Some(b'"'), Some(b'"')) => decode(whole) == decode(part),
            (Some(b'{' | b'[' | b'"'), _) | (_, Some(b'{' | b'[' | b'"')) => false,
            _ => a == b,
        }
    }
    at(whole, part, 0)
}

/// Readable `name: value` lines for any JSON value, for showing a tool's
/// arguments or structured result without its envelope. Nested members are
/// named by path. A multi-line string follows its name, indented. Top-level
/// members named in `skip` are left out for a caller that shows them itself.
/// Stops with a final `…` line at `limit` bytes.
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
                let name = child.key.map(decode).unwrap_or_default();
                if depth == 0 && skip.contains(&name.as_str()) {
                    continue;
                }
                if mark > 0 {
                    path.push('.');
                }
                path.extend(
                    name.chars()
                        .take(64)
                        .map(|c| if c.is_control() { ' ' } else { c }),
                );
            }
            let more = walk(out, child.value, path, skip, (end, each), depth + 1);
            path.truncate(mark);
            if !more {
                return false;
            }
        }
        return true;
    }
    if out.len() >= end {
        return false;
    }
    let mut text = if raw.first() == Some(&b'"') {
        decode(value)
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };
    if text.len() > each {
        let size = text.len();
        text.truncate(text.floor_char_boundary(each));
        let _ = write!(text, "… ({size} bytes)");
    }
    let room = end - out.len();
    let keep = &text[..text.floor_char_boundary(text.len().min(room))];
    if path.is_empty() {
        out.push_str(keep);
    } else if keep.contains('\n') {
        out.push_str(path);
        out.push(':');
        for line in keep.split('\n') {
            out.push_str("\n  ");
            out.push_str(line);
        }
    } else {
        out.push_str(path);
        out.push_str(": ");
        out.push_str(keep);
    }
    out.push('\n');
    keep.len() == text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        fields(&mut out, Value::parse(raw).unwrap(), &[], 20);
        assert_eq!(out, "command: ls\ntimeout: 5\n…");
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
        // One value covers another that says no more than it does.
        let whole = r#"{"a":{"x":1,"y":[1,{"k":"v\u0041"}]},"b":"two","c":null}"#;
        for (part, covered) in [
            (
                r#"{ "c" : null, "a" : { "y" : [1, {"k": "vA"}], "x" : 1 }, "b":"two" }"#,
                true,
            ),
            (r#"{"a":{"x":1}}"#, true),
            ("{}", true),
            (r#"{"a":{"x":1,"z":0}}"#, false),
            (r#"{"a":{"y":[1]}}"#, false),
            (r#"{"a":{"y":[1,{"k":"vA"},2]}}"#, false),
            (r#"{"b":2}"#, false),
            (r#"{"a":{"x":1.0}}"#, false),
            (r#"{"a":{"x":"1"}}"#, false),
            (r#"{"c":"null"}"#, false),
            (r#"["a"]"#, false),
            ("null", false),
        ] {
            let (w, p) = (whole.as_bytes(), part.as_bytes());
            assert_eq!(
                covers(Value::parse(w).unwrap(), Value::parse(p).unwrap()),
                covered,
                "{part}"
            );
        }
        // Past the depth bound a member is shown as it was written.
        let deep = br#"{"a":{"b":{"c":{"d":{"e":{"f":{"g":1}}}}}}}"#;
        let mut out = String::new();
        fields(&mut out, Value::parse(deep).unwrap(), &[], 64);
        assert_eq!(out, r#"a.b.c.d.e.f: {"g":1}"#);
    }
}
