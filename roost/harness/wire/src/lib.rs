//! Provider-neutral metadata and single-line JSON framing. No I/O or scheduling.
#![forbid(unsafe_code)]
mod calls;
pub use calls::Calls;
pub mod json;
use json::Json;
pub use lodestone_json::Value;

pub const FRAME_LIMIT: usize = 16 << 20;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Direction {
    Request,
    Notification,
    Callback,
    Event,
    Duplex,
    Unknown,
}
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Exposure {
    Default,
    Experimental,
    Excluded,
}
#[derive(Debug)]
pub struct Method {
    pub name: &'static str,
    pub direction: Direction,
    pub exposure: Exposure,
    pub params: &'static str,
    pub result: &'static str,
    pub required: &'static [&'static str],
    pub fields: &'static [&'static str],
}

impl Method {
    pub fn find(methods: &'static [Self], name: &str) -> Option<&'static Self> {
        methods
            .binary_search_by(|m| m.name.cmp(name))
            .ok()
            .map(|i| &methods[i])
    }
    pub fn outbound(&self) -> bool {
        matches!(self.direction, Direction::Request | Direction::Duplex)
            && self.exposure != Exposure::Excluded
    }
    /// Check the top-level contract. Nested unions and field values belong to the provider.
    pub fn check(&self, value: Value<'_>) -> Result<(), &'static str> {
        if self.required.iter().any(|key| value.get(key).is_none()) {
            return Err("missing required parameter");
        }
        Ok(())
    }
}

/// Newlines are framing bytes. Accept one terminal LF or CRLF on input only.
pub fn parse(raw: &str) -> Result<Value<'_>, &'static str> {
    let line = raw
        .strip_suffix("\r\n")
        .or_else(|| raw.strip_suffix('\n'))
        .unwrap_or(raw);
    if line.len() > FRAME_LIMIT || line.contains(['\n', '\r']) {
        return Err("expected one JSON line up to 16 MiB");
    }
    Value::parse(line.as_bytes()).map_err(|_| "malformed JSON")
}

/// Extract a validated token without the whitespace outside the token.
pub fn token(value: Value<'_>) -> &str {
    std::str::from_utf8(value.raw()).expect("validated JSON is UTF-8")
}

/// Reject duplicate names even when one spelling uses Unicode escapes.
/// Only control envelopes and parameters need this scan, never nested payloads.
#[expect(
    clippy::disallowed_types,
    reason = "at most 256 distinct top-level parameter names in one bounded frame"
)]
pub fn object(raw: &str) -> Result<Value<'_>, &'static str> {
    let v = parse(raw)?;
    if v.raw()[0] != b'{' {
        return Err("expected JSON object");
    }
    let mut keys = std::collections::BTreeSet::new();
    for child in v.children() {
        let key = child.key.ok_or("expected field")?;
        if keys.len() == 256 || key.raw().len() > 1024 {
            return Err("too many fields or oversized field name");
        }
        if !keys.insert(json::decode(key)) {
            return Err("ambiguous duplicate JSON key");
        }
    }
    Ok(v)
}

#[expect(clippy::disallowed_types, reason = "one encoded JSON line")]
pub fn bounded(line: String) -> Result<String, &'static str> {
    if line.len() > FRAME_LIMIT {
        Err("frame exceeds 16 MiB")
    } else {
        Ok(line)
    }
}
