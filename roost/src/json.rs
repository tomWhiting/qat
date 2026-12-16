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
