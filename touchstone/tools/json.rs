//! One bounded argument object and one receipt per invocation.
use super::{Result, Value, bad};
use std::fmt::Write;

pub fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => write!(out, "\\u{:04x}", u32::from(c)).expect("string write"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

pub fn parse(s: &str) -> Result<Value<'_>> {
    Value::parse(s.as_bytes()).map_err(|_| bad("invalid JSON"))
}

pub fn object(s: &str) -> Result<Value<'_>> {
    let v = parse(s)?;
    if v.raw()[0] != b'{' {
        return Err(bad("expected an object"));
    }
    Ok(v)
}

pub fn decode(v: Value<'_>) -> Result<String> {
    let mut bytes = Vec::new();
    v.decode(|_, piece| bytes.extend_from_slice(piece))
        .map_err(|_| bad("expected a Unicode string"))?;
    String::from_utf8(bytes).map_err(|_| bad("invalid string"))
}

pub fn raw(v: Value<'_>) -> &str {
    std::str::from_utf8(v.raw()).expect("JSON parsed from str")
}

pub trait Fields<'a> {
    fn check(self, fields: &[&str]) -> Result<()>;
    fn get(self, name: &str) -> Option<Value<'a>>;
    fn text(self, name: &str) -> Result<Option<String>>;
    fn need(self, name: &str) -> Result<String>;
}

impl<'a> Fields<'a> for Value<'a> {
    fn check(self, fields: &[&str]) -> Result<()> {
        let mut seen = 0u32;
        for entry in self.children() {
            let key = entry.key.ok_or_else(|| bad("expected named fields"))?;
            let i = fields
                .iter()
                .position(|s| key.equals_str(s))
                .ok_or_else(|| bad("unknown field"))?;
            if seen & (1 << i) != 0 {
                return Err(bad("repeated field"));
            }
            seen |= 1 << i;
        }
        Ok(())
    }
    fn get(self, name: &str) -> Option<Self> {
        self.children()
            .find(|c| c.key.is_some_and(|k| k.equals_str(name)))
            .map(|c| c.value)
    }
    fn text(self, name: &str) -> Result<Option<String>> {
        self.get(name).map(decode).transpose()
    }
    fn need(self, name: &str) -> Result<String> {
        self.text(name)?
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| bad(&format!("missing {name}")))
    }
}
