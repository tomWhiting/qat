//! Build a snapshot in a disposable client helper. Only the currently pinned
//! host and a peer in its project are asked for saved history. Other projects
//! contribute live addresses, never a launch or a history request per row.
use crate::{
    device,
    endpoint::Endpoint,
    json::{Json, quote},
    launch, wire,
};
use std::io;

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one pinned roster and one native page, each bounded by the wire"
)]
fn source(pin: &Endpoint, scope: &str, cursor: &str, query: &str) -> io::Result<String> {
    let mut conn = pin.connect()?;
    let caps = wire::request(&mut conn, "capabilities", 0, "")?;
    let host = if launch::can_route(&caps) {
        device::describe(&pin.path(), &mut conn)?
    } else {
        // Preserve provider-specific history without enabling device routing.
        String::from("null")
    };
    let page = if cursor == "-" {
        String::from("null")
    } else {
        let token = cursor.strip_prefix('+').unwrap_or(cursor);
        match wire::request(
            &mut conn,
            "sessions",
            0,
            &format!("{scope}\t{token}\t{query}"),
        ) {
            Ok(data) => data,
            Err(e) if host != "null" => format!(r#"{{"error":{}}}"#, quote(&format!("{e}"))),
            Err(e) => return Err(e),
        }
    };
    if Endpoint::stamp(&pin.path())? != pin.stamp {
        return Err(io::Error::other("Host changed. Refresh sessions."));
    }
    Ok(format!(r#"{{"host":{host},"page":{page}}}"#))
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one bounded device snapshot and at most two native pages and their rosters"
)]
pub fn snapshot(pin: &Endpoint, request: &str) -> io::Result<String> {
    if let Some(id) = request.strip_prefix("open\t") {
        if id.is_empty()
            || id.len() > 128
            || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(io::Error::other("invalid session ID"));
        }
        return wire::request(&mut pin.connect()?, "open", 0, id);
    }
    let mut fields = request.split('\t');
    let scope = match fields.next() {
        Some("here" | "") => "here",
        Some("all") => "all",
        _ => return Err(io::Error::other("invalid project scope")),
    };
    let query = fields.next().unwrap_or("");
    let current = fields.next().unwrap_or("");
    let peer = fields.next().unwrap_or("");
    let action = fields.next().unwrap_or("");
    if fields.next().is_some() || query.len() > 4096 || query.chars().any(char::is_control) {
        return Err(io::Error::other("expected a single title up to 4096 bytes"));
    }
    let first = source(pin, scope, current, query)?;
    let here = device::parse(&first).and_then(|s| s.get("host"));
    let active = here.map(|v| v.text("provider")).unwrap_or_default();
    let other = launch::BUILTINS.iter().find(|b| b.key != active);
    let mut roster = String::from(r#"{"hosts":[]}"#);
    let mut second = String::from("null");
    let mut offer = "";
    if launch::builtin(&active).is_some()
        && let Some(other) = other
    {
        if let Ok(data) = device::list() {
            roster = data;
        }
        let registered = device::parse(&roster)
            .and_then(|d| d.get("hosts"))
            .and_then(|hosts| {
                hosts.children().find_map(|h| {
                    let record = h.value;
                    let endpoint = Endpoint::from_record(record)?;
                    (record.text("provider") == other.key && endpoint.cwd == pin.cwd)
                        .then_some(endpoint)
                })
            });
        // An opaque cursor belongs to the exact peer which issued it. Also
        // keep an explicitly attached peer when the registry is disabled.
        let target = if let Some((lane, stamp)) = action.split_once(' ') {
            Ok(Some(Endpoint {
                cwd: pin.cwd.clone(),
                lane: crate::endpoint::lane(lane)?,
                stamp: stamp.into(),
            }))
        } else if let Some(endpoint) = registered {
            Ok(Some(endpoint))
        } else if action == "connect" {
            launch::connect(
                launch::socket(false)?,
                "route",
                "0",
                false,
                Some(other.key),
                None,
            )
            .and_then(|(path, _)| Endpoint::local(&path))
            .map(Some)
        } else {
            Ok(None)
        };
        match target.and_then(|target| {
            target
                .map(|pin| source(&pin, scope, peer, query))
                .transpose()
        }) {
            Ok(Some(data))
                if device::parse(&data)
                    .and_then(|r| r.get("host"))
                    .is_some_and(|h| h.text("provider") == other.key) =>
            {
                second = data
            }
            Ok(None) => offer = other.key,
            _ => {
                offer = other.key;
                second = format!(r#"{{"error":"{} unavailable"}}"#, other.key);
            }
        }
    }
    Ok(format!(
        r#"{{"all":{},"query":{},"offer":"{offer}","sources":[{first},{second}],"device":{roster}}}"#,
        scope == "all",
        quote(query)
    ))
}
