//! Claude Code stream-json. Transport and approval policy belong to the caller.
#![forbid(unsafe_code)]
mod generated;
pub use generated::*;
pub use harness_wire::{Direction, Exposure, Method, Value};
use harness_wire::{
    bounded,
    json::{Json, quote},
    object, token,
};

pub fn method(name: &str) -> Option<&'static Method> {
    Method::find(METHODS, name)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    Callback,
    Reply,
    Error,
    Event,
    Cancel,
}

#[derive(Debug)]
#[expect(
    clippy::disallowed_types,
    reason = "one request identifier and type per frame"
)]
pub struct Frame<'a> {
    pub kind: Kind,
    pub raw: Value<'a>,
    pub name: String,
    pub id: String,
    pub body: Value<'a>,
}

fn check_id(id: &str) -> Result<(), &'static str> {
    if id.is_empty() || id.len() > 4096 {
        return Err("invalid Claude request ID");
    }
    Ok(())
}

pub fn parse(line: &str) -> Result<Frame<'_>, &'static str> {
    let raw = object(line)?;
    let mut name = raw.text("type");
    let mut id = raw.text("request_id");
    let (kind, body) = match name.as_str() {
        "control_request" => {
            let req = object(token(raw.get("request").ok_or("missing Claude request")?))?;
            name = req.text("subtype");
            if name.is_empty() {
                return Err("missing Claude request subtype");
            }
            (Kind::Callback, req)
        }
        "control_response" => {
            let res = object(token(raw.get("response").ok_or("missing Claude response")?))?;
            id = res.text("request_id");
            match res.text("subtype").as_str() {
                "success" => (
                    Kind::Reply,
                    res.get("response")
                        .unwrap_or(Value::parse(b"{}").expect("literal")),
                ),
                "error" => (Kind::Error, res.get("error").ok_or("missing Claude error")?),
                _ => return Err("unknown Claude response subtype"),
            }
        }
        "control_cancel_request" => (Kind::Cancel, raw),
        "" => return Err("missing Claude message type"),
        _ => (Kind::Event, raw),
    };
    if kind != Kind::Event {
        check_id(&id)?
    }
    Ok(Frame {
        kind,
        raw,
        name,
        id,
        body,
    })
}

/// Encode only verified outbound controls. Caller cannot supply a second discriminator.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one bounded outgoing control"
)]
pub fn request(id: &str, name: &str, params: &str) -> Result<String, &'static str> {
    check_id(id)?;
    let m = method(name)
        .filter(|m| m.outbound())
        .ok_or("not a known outbound Claude control")?;
    let arg = object(params)?;
    if arg.get("subtype").is_some() {
        return Err("subtype is set by the control method");
    }
    m.check(arg)?;
    let tail = token(arg)[1..].trim_start();
    let comma = if tail == "}" { "" } else { "," };
    bounded(format!(
        r#"{{"type":"control_request","request_id":{},"request":{{"subtype":"{name}"{comma}{tail}}}"#,
        quote(id)
    ))
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one bounded control response"
)]
pub fn reply(id: &str, result: Result<&str, &str>) -> Result<String, &'static str> {
    check_id(id)?;
    let id = quote(id);
    bounded(match result {
        Ok(value) => format!(
            r#"{{"type":"control_response","response":{{"subtype":"success","request_id":{id},"response":{}}}}}"#,
            token(harness_wire::parse(value)?)
        ),
        Err(message) => format!(
            r#"{{"type":"control_response","response":{{"subtype":"error","request_id":{id},"error":{}}}}}"#,
            quote(message)
        ),
    })
}

/// Resolve the declared SDK variant without discarding unknown future events.
impl Frame<'_> {
    pub fn descriptor(&self) -> Option<&'static Method> {
        match self.kind {
            Kind::Callback => method(&self.name)
                .filter(|m| matches!(m.direction, Direction::Callback | Direction::Duplex)),
            Kind::Event => {
                let sub = self.raw.text("subtype");
                let replay = self.raw.get("isReplay").is_some_and(|v| v.raw() == b"true");
                let (_, _, sdk) = MESSAGES.iter().find(|(kind, subtype, name)| {
                    *kind == self.name
                        && (subtype.is_empty() || *subtype == sub)
                        && (*kind != "user" || replay == (*name == names::SDK_USER_MESSAGE_REPLAY))
                })?;
                method(sdk)
            }
            _ => None,
        }
    }
}

/// Form a normal input without interpreting a leading slash or interpolating JSON.
#[expect(clippy::disallowed_types, reason = "one escaped user message")]
pub fn user_text(text: &str) -> Result<String, &'static str> {
    user_message(text, "")
}

/// Claude reports when an identified input is queued, started and completed.
/// A caller needs that to tell its own turn from one Claude began unprompted.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one escaped user message"
)]
pub fn user_message(text: &str, id: &str) -> Result<String, &'static str> {
    if text.len() > harness_wire::FRAME_LIMIT {
        return Err("message too long");
    }
    if id.len() > 128 || id.chars().any(char::is_control) {
        return Err("invalid Claude message ID");
    }
    let label = if id.is_empty() {
        String::new()
    } else {
        format!(r#","uuid":{}"#, quote(id))
    };
    bounded(format!(
        r#"{{"type":"user","message":{{"role":"user","content":{}}},"parent_tool_use_id":null{label}}}"#,
        quote(text)
    ))
}

#[cfg(test)]
mod tests;
