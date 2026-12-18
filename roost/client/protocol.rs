//! Local inspection needs neither a working directory nor a running provider.
use crate::{json::quote, model::PROMPT, wire};
use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    time::Duration,
};

pub use harness_wire::Method;

// Only these known reads run immediately. Newly generated methods always open review.
pub fn quick(name: &str) -> Option<&'static str> {
    Some(match name {
        "get_context_usage" => "Show context usage",
        "get_session_cost" => "Show session cost",
        "get_usage" | "account/usage/read" => "Show account usage",
        "account/rateLimits/read" => "Show rate limits",
        "thread/read" => "Read current conversation",
        "thread/list" => "List saved threads",
        "model/list" | "list_models" => "List provider models",
        "mcp_status" | "mcpServerStatus/list" => "Show MCP server status",
        "get_settings" | "config/read" => "Show provider settings",
        _ => return None,
    })
}

pub fn read_request(m: &Method) -> &str {
    match m.name {
        "model/list" => r#"model/list {"includeHidden":false}"#,
        name => name,
    }
}

pub fn catalog(provider: &str) -> Option<(&'static str, &'static [harness_wire::Method])> {
    match provider {
        "codex" => Some((harness_codex::VERSION, harness_codex::METHODS)),
        "claude" => Some((harness_claude::VERSION, harness_claude::METHODS)),
        _ => None,
    }
}

// A running host may predate dynamic catalogues. Its existing Claude
// worker can still answer the two native controls without being replaced.
pub fn legacy_models(caps: &str) -> bool {
    let has = |key| caps.split_whitespace().any(|word| word == key);
    caps.split_whitespace().next() == Some("claude")
        && has("control")
        && !has("models")
        && !has("observe")
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "one bounded model page added to a legacy host listing"
)]
pub fn legacy_catalog(conn: &mut UnixStream, slot: usize) -> io::Result<String> {
    use std::fmt::Write as _;
    let mut listing = String::from("provider\tclaude\n");
    let result = wire::request(conn, "call", slot, "list_models {}")
        .and_then(|raw| crate::data::catalog::Choices::models(&raw).map_err(io::Error::other));
    match result {
        Ok(models) => models.emit("model", &mut listing),
        Err(e) => {
            let _ = writeln!(listing, "error\tmodel\t{}", wire::label(&e.to_string()));
        }
    }
    Ok(listing)
}

pub fn call_route(provider: &str, m: &harness_wire::Method) -> bool {
    m.outbound() && m.name != "initialize" && !(provider == "claude" && m.name == "interrupt")
}

fn namespace(provider: &str, m: &harness_wire::Method) -> &'static str {
    use harness_wire::{Direction, Exposure};
    match (provider, m.direction, m.exposure) {
        ("claude", Direction::Event, _) => "message",
        ("claude", _, _) => "control",
        (_, _, Exposure::Excluded) => "excluded",
        (_, Direction::Event, _) => "event",
        (_, Direction::Notification, _) => "signal",
        (_, Direction::Callback, _) => "ask",
        _ => "rpc",
    }
}

pub fn matches(m: &harness_wire::Method, query: &str) -> bool {
    query.is_empty()
        || [m.name, m.params, m.result]
            .into_iter()
            .chain(m.fields.iter().copied())
            .any(|s| s.to_ascii_lowercase().contains(query))
}

#[expect(
    clippy::disallowed_types,
    reason = "one bounded CLI filter and one descriptor at a time"
)]
pub fn list(args: &[String]) -> io::Result<()> {
    let (version, methods) = args
        .first()
        .filter(|_| args.len() <= 2)
        .and_then(|p| catalog(p))
        .ok_or_else(|| io::Error::other("expected protocol codex|claude [TEXT]"))?;
    let query = args
        .get(1)
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let mut out = io::stdout().lock();
    for m in methods {
        if !matches(m, &query) {
            continue;
        }
        // All members in the arrays are generated identifiers.
        writeln!(
            out,
            r#"{{"id":"{}:{}:{}","callRoute":{},"provider":{},"version":{},"name":{},"direction":"{:?}","exposure":"{:?}","outbound":{},"params":{},"result":{},"required":{:?},"fields":{:?}}}"#,
            args[0],
            namespace(&args[0], m),
            m.name,
            call_route(&args[0], m),
            quote(&args[0]),
            quote(version),
            quote(m.name),
            m.direction,
            m.exposure,
            m.outbound(),
            quote(m.params),
            quote(m.result),
            m.required,
            m.fields
        )?;
    }
    Ok(())
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one native request up to 128 KiB; response goes to the invoking client only"
)]
pub fn call(conn: &mut UnixStream, slot: usize, args: &[String]) -> io::Result<()> {
    if !(1..=2).contains(&args.len())
        || args[0].is_empty()
        || args[0].len() > 256
        || args[0].chars().any(char::is_whitespace)
    {
        return Err(io::Error::other("expected call N METHOD [JSON|-]"));
    }
    let mut params = match args.get(1).map(String::as_str) {
        Some("-") => {
            let mut raw = String::new();
            io::stdin()
                .take((PROMPT + 1) as u64)
                .read_to_string(&mut raw)?;
            raw
        }
        Some(s) => s.into(),
        None => "{}".into(),
    };
    if params.len() > PROMPT {
        return Err(io::Error::other("control parameters exceed 128 KiB"));
    }
    // Whitespace outside strings is insignificant, and only the local socket carries formatted JSON.
    let value = lodestone_json::Value::parse(params.as_bytes())
        .map_err(|_| io::Error::other("expected one JSON value"))?;
    if value.raw() != b"null" && value.raw()[0] != b'{' {
        return Err(io::Error::other("expected JSON object or null"));
    }
    params.retain(|c| !matches!(c, '\r' | '\n'));
    conn.set_read_timeout(Some(Duration::from_secs(15)))?;
    let reply = wire::request(conn, "call", slot, &format!("{} {params}", args[0]))?;
    writeln!(io::stdout().lock(), "{}", wire::safe(&reply))
}
