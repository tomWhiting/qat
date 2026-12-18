//! Stateless Codex app-server protocol. Callers own transport, IDs and decisions.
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
    Event,
    Callback,
    Reply,
    Error,
}

#[derive(Debug)]
#[expect(
    clippy::disallowed_types,
    reason = "one bounded method name, payloads borrow the input"
)]
pub struct Frame<'a> {
    pub raw: Value<'a>,
    pub id: Option<Value<'a>>,
    pub kind: Kind,
    pub name: String,
    pub body: Value<'a>,
}

fn valid_id(v: Value<'_>) -> bool {
    v.raw()[0] == b'"' || token(v).parse::<i64>().is_ok()
}

pub fn parse(line: &str) -> Result<Frame<'_>, &'static str> {
    let raw = harness_wire::parse(line)?;
    if raw.raw()[0] != b'{' {
        return Err("expected Codex object");
    }
    let (mut id, mut method, mut params, mut result, mut error) = (None, None, None, None, None);
    for field in raw.children() {
        let key = field.key.ok_or("invalid Codex header")?;
        let slot = if key.equals_str("id") {
            &mut id
        } else if key.equals_str("method") {
            &mut method
        } else if key.equals_str("params") {
            &mut params
        } else if key.equals_str("result") {
            &mut result
        } else if key.equals_str("error") {
            &mut error
        } else {
            continue;
        };
        if slot.replace(field.value).is_some() {
            return Err("duplicate Codex header");
        }
    }
    if id.is_some_and(|i| !valid_id(i)) {
        return Err("invalid Codex ID");
    }
    let (kind, body, name) = match (method, id, result, error) {
        (Some(m), _, None, None)
            if m.raw().first() == Some(&b'"') && (3..=1024).contains(&m.raw().len()) =>
        {
            (
                if id.is_some() {
                    Kind::Callback
                } else {
                    Kind::Event
                },
                params.unwrap_or(raw),
                harness_wire::json::decode(m),
            )
        }
        (None, Some(_), Some(r), None) if params.is_none() => (Kind::Reply, r, Default::default()),
        (None, Some(_), None, Some(e)) if params.is_none() => (Kind::Error, e, Default::default()),
        _ => return Err("invalid Codex envelope"),
    };
    Ok(Frame {
        raw,
        id,
        kind,
        name,
        body,
    })
}

/// Bind a top-level threadId to the selected conversation, never an adjacent slot.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one checked parameter object and bounded thread identifier"
)]
pub fn scoped(name: &str, params: &str, thread: &str) -> Result<String, &'static str> {
    let m = method(name).ok_or("unknown Codex method")?;
    if !m.outbound() {
        return Err("not an exported Codex request");
    }
    if params.trim() == "null" && !m.fields.contains(&"threadId") {
        return Ok("null".into());
    }
    let v = object(params)?;
    if let Some(given) = v.get("threadId") {
        if thread.is_empty() || !given.equals_str(thread) {
            return Err("threadId does not match selected slot");
        }
    } else if m.fields.contains(&"threadId")
        && (!thread.is_empty() || m.required.contains(&"threadId"))
    {
        if thread.is_empty() {
            return Err("this operation needs an open thread");
        }
        if thread.len() > 4096 {
            return Err("oversized thread ID");
        }
        let tail = token(v)[1..].trim_start();
        let comma = if tail == "}" { "" } else { "," };
        return bounded(format!(r#"{{"threadId":{}{comma}{tail}"#, quote(thread)));
    }
    Ok(token(v).into())
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one single-line request; untrusted JSON validated before framing"
)]
pub fn request(id: u64, name: &str, params: &str) -> Result<String, &'static str> {
    let m = method(name).ok_or("unknown Codex method")?;
    if !m.outbound() {
        return Err("not an exported Codex request");
    }
    if id > i64::MAX as u64 {
        return Err("Codex ID out of range");
    }
    if m.params.is_empty() {
        if params.trim() != "null" && object(params)?.children().next().is_some() {
            return Err("method takes no parameters");
        }
        return bounded(format!(r#"{{"id":{id},"method":"{name}"}}"#));
    }
    let params = if params.trim() == "null"
        && m.params
            .split('.')
            .next_back()
            .is_some_and(|t| t.starts_with("Nullable"))
    {
        "null"
    } else {
        let arg = object(params)?;
        m.check(arg)?;
        token(arg)
    };
    bounded(format!(
        r#"{{"id":{id},"method":"{name}","params":{params}}}"#
    ))
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one outbound notification"
)]
pub fn notify(name: &str, params: &str) -> Result<String, &'static str> {
    let m = method(name)
        .filter(|m| m.direction == Direction::Notification)
        .ok_or("not a client notification")?;
    let arg = object(params)?;
    m.check(arg)?;
    bounded(format!(r#"{{"method":"{name}","params":{}}}"#, token(arg)))
}

/// Preserve the exact numeric or quoted string ID supplied by the server.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one callback response or escaped diagnostic"
)]
pub fn reply(raw_id: &str, result: Result<&str, (i64, &str)>) -> Result<String, &'static str> {
    let id = harness_wire::parse(raw_id)?;
    if !valid_id(id) {
        return Err("invalid Codex ID");
    }
    let id = token(id);
    bounded(match result {
        Ok(value) => format!(
            r#"{{"id":{id},"result":{}}}"#,
            token(harness_wire::parse(value)?)
        ),
        Err((code, message)) => format!(
            r#"{{"id":{id},"error":{{"code":{code},"message":{}}}}}"#,
            quote(message)
        ),
    })
}

impl Frame<'_> {
    /// Incoming replies use the originating request ID instead of a method.
    pub fn descriptor(&self) -> Option<&'static Method> {
        method(&self.name).filter(|m| {
            matches!(
                (&self.kind, m.direction),
                (Kind::Callback, Direction::Callback) | (Kind::Event, Direction::Event)
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[expect(
        clippy::disallowed_macros,
        reason = "one synthetic header for each incoming declaration"
    )]
    fn every_notification_and_reverse_request_is_identifiable() {
        let mut count = 0;
        for m in METHODS {
            let id = match m.direction {
                Direction::Callback => r#""id":"123","#,
                Direction::Event => "",
                _ => continue,
            };
            let line = format!(r#"{{{id}"method":"{}","params":{{}}}}"#, m.name);
            let frame = parse(&line).unwrap();
            assert_eq!(frame.descriptor().unwrap().name, m.name);
            assert!(request(1, m.name, "{}").is_err());
            count += 1;
        }
        assert_eq!(count, 100);
    }
    #[test]
    fn check_envelopes_before_routing() {
        let raw = reply(r#""7""#, Ok(r#"{"ok":true}"#)).unwrap();
        let frame = parse(&raw).unwrap();
        assert!(frame.id.unwrap().equals_str("7"));
        assert_eq!(frame.kind, Kind::Reply);
        assert_eq!(
            parse(&reply("7", Err((-1, "failed"))).unwrap())
                .unwrap()
                .kind,
            Kind::Error
        );
        assert!(reply("true", Ok("{}")).is_err());
        assert!(parse(r#"{"id":1,"result":null,"error":{}}"#).is_err());
        assert!(parse(r#"{"id":1,"\u0069d":2,"result":true}"#).is_err());
        assert!(parse("{}\n{}").is_err());
        assert!(request(1, names::ACCOUNT_LOGOUT, r#"{"unwanted":1}"#).is_err());
        assert!(request(1, names::ACCOUNT_RATE_LIMITS_READ, "null").is_ok());
        assert!(scoped(names::THREAD_READ, r#"{"threadId":"wrong"}"#, "id").is_err());
    }
}
