//! One credential and connection pool per inference process. No provider
//! headers, body text or hidden output travel in the receipt.
use super::Request;
use crate::Result;
use responses_sdk::{Client, Connect, Json, Transport};
use std::{
    env,
    io::{self, Write},
};

#[cfg(feature = "responses-fixture")]
#[path = "../../tests/support/transport.rs"]
mod fixture;

fn reject(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionRefused, reason.to_owned())
}

fn setting(name: &str, fallback: &str) -> Result<String> {
    match env::var(name) {
        Ok(value) => Ok(value),
        Err(env::VarError::NotPresent) => Ok(fallback.into()),
        Err(_) => Err(reject(&format!("{name} must be UTF-8"))),
    }
}

fn limit(name: &str, default: usize, max: usize) -> Result<usize> {
    setting(name, &default.to_string())?
        .parse()
        .ok()
        .filter(|n| (1..=max).contains(n))
        .ok_or_else(|| reject(&format!("{name} must be from 1 to {max}")))
}

pub(super) fn input_bytes() -> Result<usize> {
    limit("TOUCHSTONE_RESPONSES_INPUT_BYTES", 4 << 20, 64 << 20)
}

pub(super) fn websocket() -> Result<bool> {
    let choice = crate::profile::setting("responses_transport")?;
    match setting(
        "TOUCHSTONE_RESPONSES_TRANSPORT",
        choice.as_deref().unwrap_or("http"),
    )?
    .as_str()
    {
        "http" => Ok(false),
        "websocket" => Ok(true),
        _ => Err(reject(
            "Expected responses_transport to be http or websocket",
        )),
    }
}

pub(super) fn client(
    request: &Request<'_>,
    websocket: bool,
) -> Result<(Client<impl Transport + Connect>, String)> {
    let model = request
        .model
        .map(|s| s.strip_prefix("responses/").unwrap_or(s).to_owned())
        .or_else(super::super::catalog::configured_model)
        .filter(|s| super::super::catalog::valid_id(s))
        .ok_or_else(|| reject("Run longhand login and select a Responses model in /model"))?;
    if env::var_os("TOUCHSTONE_RESPONSES_URL").is_some() {
        return Err(reject(
            "ChatGPT sign-in requires the official Responses URL",
        ));
    }
    let url = "https://api.openai.com/v1";
    let bytes = limit("TOUCHSTONE_RESPONSES_REPLY_BYTES", 16 << 20, 64 << 20)?;
    let config = responses_foundation::Foundation {
        timeout: std::time::Duration::from_secs(limit(
            "TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS",
            300,
            3600,
        )? as u64),
        max_message_bytes: bytes,
    };
    #[cfg(not(feature = "responses-fixture"))]
    let transport = config.pooled();
    #[cfg(feature = "responses-fixture")]
    let transport = {
        let _ = config;
        fixture::Peer
    };
    let transport = super::plan::Plan::new(transport)?;
    let mut headers = Vec::new();
    if !websocket {
        headers.push(("Accept".into(), "text/event-stream".into()));
    }
    Ok((Client::new(transport, url, headers, bytes), model))
}

fn count(value: Option<&Json>) -> String {
    if let Some(Json::Number(n)) = value
        && let Some(tokens) = n.as_u64()
    {
        return tokens.to_string();
    }
    "?".into()
}

pub(super) fn receipt(
    request: &Request<'_>,
    transport: &str,
    request_id: Option<&str>,
    response: &Json,
) -> Result<()> {
    let mut fields = vec![("transport".into(), Json::String(transport.into()))];
    if let Some(id) = request_id {
        fields.push(("request_id".into(), Json::String(id.to_owned())));
    }
    for field in ["id", "model", "status", "usage"] {
        if let Some(value) = response.get(field) {
            fields.push((field.into(), value.clone()));
        }
    }
    let json = Json::Object(fields).to_text();
    if request.persistent {
        let mut out = io::stdout().lock();
        writeln!(out, r#"{{"receipt":{json}}}"#)?;
        if let Some(usage) = response.get("usage").filter(|v| !v.is_null()) {
            let input = count(usage.get("input_tokens"));
            let cached = count(
                usage
                    .get("input_tokens_details")
                    .and_then(|v| v.get("cached_tokens")),
            );
            let output = count(usage.get("output_tokens"));
            writeln!(
                out,
                r#"{{"event":"usage","text":"{input} in · {cached} cached · {output} out"}}"#
            )?;
        }
        Ok(())
    } else {
        writeln!(io::stderr().lock(), "Responses: {json}")
    }
}
