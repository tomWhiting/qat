//! One inference child owns the transport session and the ordered Responses input.
//! Only a completed response can supply calls or a final answer. On restart,
//! the caller supplies pinned history again. Response IDs stay with their live session.
mod config;
pub(super) mod plan;
mod socket;
#[cfg(test)]
mod tests;

use super::{Request, events};
use crate::{Fields, Result, bad, json, quote};
use responses_sdk::{
    Builder, Client, Error, IntoJson, Json, Payload, Record, StreamKind, Transport,
    types::{
        CreateResponse, EasyInputMessage, FunctionCallOutputItemParam, FunctionToolParam,
        InputItem, InputTextContent, NamespaceToolParam,
    },
};
use std::{
    collections::{HashMap, HashSet},
    io,
};

pub(super) fn run(request: &Request<'_>) -> Result<String> {
    let websocket = config::websocket()?;
    let (mut client, model) = config::client(request, websocket)?;
    let options = crate::profile::response_options()?;
    if options.0 || (options.1 && !websocket) {
        return Err(io::Error::new(
            io::ErrorKind::ConnectionRefused,
            "ChatGPT requires responses_store=false and previous response IDs require WebSocket",
        ));
    }
    let mut session = Session::new(request, &model, config::input_bytes()?, options)?;
    session.add_prompt(request.context, request.prompt)?;
    if websocket {
        session.socket = Some(socket::Warm::open(&mut client).map_err(problem)?);
    }
    loop {
        let (answer, resolved) = session.turn(&mut client, request)?;
        let Some(prompt) = super::next(request, &answer, resolved.as_deref())? else {
            return Ok(answer);
        };
        session.add_prompt("", &prompt)?;
    }
}

fn message(context: &str, prompt: &str) -> Json {
    let parts = [context, prompt]
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| {
            InputTextContent::builder()
                .with_type("input_text")
                .with_text(s)
        })
        .collect::<Vec<_>>();
    EasyInputMessage::builder()
        .with_type("message")
        .with_role("user")
        .with_content(parts)
        .into_json()
}

fn declarations() -> Result<Vec<Builder<FunctionToolParam>>> {
    json::parse(&super::tools())?
        .children()
        .map(|entry| {
            let tool = entry.value;
            let schema = tool
                .get("inputSchema")
                .ok_or_else(|| bad("missing tool schema"))?;
            Ok(FunctionToolParam::builder()
                .with_type("function")
                .with_name(tool.need("name")?)
                .with_description(tool.need("description")?)
                .with_strict(false)
                .with_raw(
                    "parameters",
                    Json::parse(schema.raw()).map_err(|_| bad("bad tool schema"))?,
                ))
        })
        .collect()
}

struct Session {
    socket: Option<socket::Warm>,
    template: Builder<CreateResponse>,
    input: Vec<Record<InputItem>>,
    remaining: usize,
    chain: Option<usize>,
    calls: HashSet<String>,
}

impl Session {
    fn new(
        request: &Request<'_>,
        model: &str,
        limit: usize,
        (store, chain): (bool, bool),
    ) -> Result<Self> {
        let mut template = CreateResponse::builder()
            .with_model(model)
            .with_instructions(request.system)
            .with_stream(true)
            .with_store(store)
            .with_include(vec!["reasoning.encrypted_content"]);
        if request.tools {
            template = template.with_tools(vec![
                NamespaceToolParam::builder()
                    .with_type("namespace")
                    .with_name("touchstone")
                    .with_description("Longhand workspace and history tools")
                    .with_tools(declarations()?),
            ]);
        }
        Ok(Self {
            socket: None,
            template,
            input: Vec::new(),
            remaining: limit.saturating_sub(request.system.len()),
            chain: chain.then(|| limit.saturating_sub(request.system.len())),
            calls: HashSet::new(),
        })
    }

    // Only a prompt over budget is known to be unsent. An oversized tool
    // result can follow a real side effect, so its delivery stays uncertain.
    fn add_prompt(&mut self, context: &str, prompt: &str) -> Result<()> {
        self.push(message(context, prompt))
            .map_err(|e| io::Error::new(io::ErrorKind::ConnectionRefused, e))
    }

    fn push(&mut self, item: Json) -> Result<()> {
        self.remaining = self
            .remaining
            .checked_sub(item.to_bytes().len())
            .ok_or_else(|| bad("Responses input exceeds TOUCHSTONE_RESPONSES_INPUT_BYTES"))?;
        self.input.push(InputItem::view(item));
        Ok(())
    }

    // The server already has the preceding items when using a response ID.
    // Keep the tools and instructions on every request, including tool replies.
    fn advance(&mut self, response: &Json) -> Result<bool> {
        let Some(budget) = self.chain else {
            return Ok(false);
        };
        let id = need(response, "id")?;
        self.template = self.template.clone().with_previous_response_id(id);
        self.input.clear();
        self.remaining = budget.saturating_sub(id.len());
        Ok(true)
    }

    fn turn(
        &mut self,
        client: &mut Client<impl Transport>,
        request: &Request<'_>,
    ) -> Result<(String, Option<String>)> {
        let mut commentary = 0;
        loop {
            let body = self.template.clone().with_input(self.input.clone());
            let (response, mut reasoning) = if let Some(ws) = &mut self.socket {
                let mut response = Json::Null;
                let stream = ws.create(body).map_err(problem)?;
                let result = receive(stream, request.persistent, &mut commentary, &mut response);
                config::receipt(request, "websocket", None, &response)?;
                (response, result?)
            } else {
                exchange(client, request, body, &mut commentary)?
            };
            let model = response
                .get("model")
                .and_then(Json::as_str)
                .map(str::to_owned);
            let output = field(&response, "output")?
                .and_then(Json::as_array)
                .ok_or_else(|| bad("missing Responses output"))?;
            let (answer, calls) = inspect(output, request.tools, &mut self.calls)?;
            if !self.advance(&response)? {
                // Keep all ordered output items, including encrypted reasoning,
                // before the corresponding function outputs.
                for item in output {
                    let recorded = if need(item, "type")? == "reasoning" {
                        reasoning
                            .remove(need(item, "id")?)
                            .unwrap_or_else(|| item.clone())
                    } else {
                        replay(item)?
                    };
                    if let Err(error) = self.push(recorded) {
                        if !calls.is_empty() {
                            return Err(error);
                        }
                        // This answer is valid. The next send cannot fit the
                        // exact history, so reject it before any new request.
                        self.remaining = 0;
                        break;
                    }
                }
            }
            if calls.is_empty() {
                return Ok((answer, model));
            }
            for call in calls {
                self.push(call.invoke(request.persistent)?)?;
            }
        }
    }
}

// Some servers omit logprobs or annotations. The pinned schema requires
// both arrays when feeding a full output message back. Use the SDK's plain
// assistant message form in that case rather than inventing provider data.
fn replay(item: &Json) -> Result<Json> {
    if need(item, "type")? != "message" {
        return Ok(item.clone());
    }
    let parts = field(item, "content")?
        .and_then(Json::as_array)
        .ok_or_else(|| bad("missing Responses content"))?;
    if parts
        .iter()
        .all(|p| p.get("logprobs").is_some() && p.get("annotations").is_some())
    {
        return Ok(item.clone());
    }
    let mut message = EasyInputMessage::builder()
        .with_type("message")
        .with_role("assistant");
    if let Some(phase) = field(item, "phase")?.and_then(Json::as_str) {
        message = message.with_phase(phase);
    }
    Ok(message.with_content(text(parts)?).into_json())
}

fn text(parts: &[Json]) -> Result<String> {
    let mut result = String::new();
    for part in parts {
        match need(part, "type")? {
            "output_text" => result.push_str(
                field(part, "text")?
                    .and_then(Json::as_str)
                    .ok_or_else(|| bad("invalid Responses text"))?,
            ),
            "refusal" => return Err(bad("Responses refused this request")),
            _ => return Err(bad("unsupported Responses content")),
        }
    }
    Ok(result)
}

struct Call<'a> {
    id: &'a str,
    name: &'a str,
    arguments: &'a str,
}

impl Call<'_> {
    fn invoke(&self, display: bool) -> Result<Json> {
        if display {
            events::start(self.id, self.name, json::object(self.arguments)?)?;
        }
        let origin = format!("Responses-Call: {}\n", quote(self.id));
        let result = super::invoke(self.name, self.arguments, &origin);
        let failed = result.is_err();
        let text = result.unwrap_or_else(|e| e.to_string());
        if display {
            events::finish(self.id, failed, &text)?;
        }
        Ok(FunctionCallOutputItemParam::builder()
            .with_type("function_call_output")
            .with_call_id(self.id)
            .with_output(text)
            .into_json())
    }
}

// The SDK preserves duplicate fields. Ambiguous authority or answer fields
// cannot decide which tool runs or which bytes enter the conversation.
fn field<'a>(value: &'a Json, key: &str) -> Result<Option<&'a Json>> {
    let mut entries = value
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| k == key);
    let first = entries.next();
    if entries.next().is_some() {
        return Err(bad("ambiguous Responses field"));
    }
    Ok(first.map(|(_, value)| value))
}

fn need<'a>(value: &'a Json, key: &str) -> Result<&'a str> {
    field(value, key)?
        .and_then(Json::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| bad(&format!("missing Responses {key}")))
}

// Inspect the whole batch before running its first tool. A duplicate ID
// anywhere in the session must not execute the effect a second time.
fn inspect<'a>(
    output: &'a [Json],
    tools: bool,
    seen: &mut HashSet<String>,
) -> Result<(String, Vec<Call<'a>>)> {
    let mut calls = Vec::new();
    let mut unmarked = String::new();
    let mut final_text = None;
    for item in output {
        if field(item, "status")?.is_some_and(|s| s.as_str() != Some("completed")) {
            return Err(bad("incomplete Responses item"));
        }
        match need(item, "type")? {
            "reasoning" => (),
            "function_call" => {
                let id = need(item, "call_id")?;
                if !tools
                    || field(item, "namespace")?
                        .is_some_and(|v| !v.is_null() && v.as_str() != Some("touchstone"))
                {
                    return Err(bad("Responses tool unavailable"));
                }
                if !seen.insert(id.into()) {
                    return Err(bad("repeated Responses call ID"));
                }
                let arguments = need(item, "arguments")?;
                json::object(arguments)?;
                calls.push(Call {
                    id,
                    name: need(item, "name")?,
                    arguments,
                });
            }
            "message" => {
                if field(item, "role")?.is_some_and(|v| v.as_str() != Some("assistant")) {
                    return Err(bad("invalid Responses message role"));
                }
                let answer = match field(item, "phase")? {
                    Some(Json::String(s)) if s == "commentary" => continue,
                    Some(Json::String(s)) if s == "final_answer" => {
                        final_text.get_or_insert_with(String::new)
                    }
                    None | Some(Json::Null) => &mut unmarked,
                    _ => return Err(bad("invalid Responses message phase")),
                };
                let parts = field(item, "content")?
                    .and_then(Json::as_array)
                    .ok_or_else(|| bad("missing Responses content"))?;
                answer.push_str(&text(parts)?);
            }
            _ => return Err(bad("unsupported Responses output item")),
        }
    }
    let text = final_text.unwrap_or(unmarked);
    if calls.is_empty() && text.trim().is_empty() {
        return Err(bad("Responses completed without an answer"));
    }
    Ok((text, calls))
}

fn exchange(
    client: &mut Client<impl Transport>,
    request: &Request<'_>,
    body: Builder<CreateResponse>,
    commentary: &mut usize,
) -> Result<(Json, HashMap<String, Json>)> {
    let reply = match client.create(body) {
        Ok(reply) => reply,
        Err(e) => {
            if let Error::Http { meta, .. }
            | Error::Read { meta, .. }
            | Error::InvalidBody { meta, .. } = &e
            {
                config::receipt(request, "http", meta.request_id(), &Json::Null)?;
            }
            return Err(problem(e));
        }
    };
    let mut response = Json::Null;
    let result = match reply.body {
        Payload::Stream(events) => receive(events, request.persistent, commentary, &mut response),
        _ => Err(bad("expected a Responses event stream")),
    };
    config::receipt(request, "http", reply.meta.request_id(), &response)?;
    Ok((response, result?))
}

fn receive(
    stream: impl Iterator<Item = std::result::Result<responses_sdk::Event, Error>>,
    display: bool,
    commentary: &mut usize,
    response: &mut Json,
) -> Result<HashMap<String, Json>> {
    let mut previews = HashMap::new();
    let mut reasoning = HashMap::new();
    let mut available = config::input_bytes()?;
    for event in stream {
        let event = event.map_err(problem)?;
        let kind = event.stream_kind();
        let data = &event.raw;
        match kind {
            StreamKind::ResponseCreated
            | StreamKind::ResponseCompleted
            | StreamKind::ResponseFailed
            | StreamKind::ResponseIncomplete => {
                let value =
                    field(data, "response")?.ok_or_else(|| bad("missing Responses response"))?;
                if let Some(id) = response.get("id")
                    && value.get("id") != Some(id)
                {
                    return Err(bad("Responses ID changed mid-stream"));
                }
                *response = value.clone();
                if kind == StreamKind::ResponseCreated {
                    continue;
                }
                if kind != StreamKind::ResponseCompleted || need(value, "status")? != "completed" {
                    return Err(bad("Responses failed or incomplete"));
                }
                return Ok(reasoning);
            }
            StreamKind::Error => return Err(bad("Responses stream error")),
            StreamKind::ResponseOutputItemAdded if display => {
                let Some(item) = field(data, "item")? else {
                    continue;
                };
                if item.get("type").and_then(Json::as_str) == Some("function_call") {
                    events::proposed(need(item, "call_id")?, need(item, "name")?)?;
                } else if item.get("phase").and_then(Json::as_str) == Some("commentary") {
                    *commentary += 1;
                    let id = need(item, "id")?;
                    available = available
                        .checked_sub(id.len())
                        .ok_or_else(|| bad("excessive Responses preview IDs"))?;
                    previews.insert(id.to_owned(), *commentary);
                }
            }
            StreamKind::ResponseOutputTextDelta if display => {
                let number = data
                    .get("item_id")
                    .and_then(Json::as_str)
                    .and_then(|id| previews.get(id))
                    .copied()
                    .unwrap_or(events::ANSWER);
                let delta = field(data, "delta")?
                    .and_then(Json::as_str)
                    .ok_or_else(|| bad("invalid Responses delta"))?;
                events::text("delta", number, json::parse(&quote(delta))?)?;
            }
            StreamKind::ResponseOutputItemDone => {
                if let Some(item) = field(data, "item")?
                    && let Some(id) = field(item, "id")?.and_then(Json::as_str)
                {
                    previews.remove(id);
                    // Only the done event has the complete encrypted item
                    // for a stateless continuation. Never use the added item.
                    if need(item, "type")? == "reasoning"
                        && field(item, "encrypted_content")?
                            .and_then(Json::as_str)
                            .is_some()
                    {
                        available = available
                            .checked_sub(item.to_bytes().len())
                            .ok_or_else(|| bad("excessive Responses reasoning"))?;
                        if reasoning.insert(id.to_owned(), item.clone()).is_some() {
                            return Err(bad("duplicate Responses reasoning item"));
                        }
                    }
                }
            }
            _ => (),
        }
    }
    Err(bad("Responses stream interrupted"))
}

// Keep raw error bodies and transport messages out of history.
fn problem(error: Error) -> io::Error {
    match error {
        Error::Schema(v) => bad(&format!(
            "invalid Responses request at {} ({})",
            v.pointer, v.rule
        )),
        Error::Invalid(_) | Error::Missing(_) => bad("invalid Responses request"),
        Error::Http { meta, .. } if matches!(meta.status, 401 | 403) => io::Error::new(
            io::ErrorKind::ConnectionRefused,
            format!(
                "ChatGPT refused access (HTTP {}). Check plan access or run longhand login.",
                meta.status
            ),
        ),
        Error::Http { meta, .. } => io::Error::new(
            if (400..500).contains(&meta.status) {
                io::ErrorKind::ConnectionRefused
            } else {
                io::ErrorKind::Other
            },
            format!("Responses HTTP {}", meta.status),
        ),
        Error::Read { error, .. } | Error::Transport(error) => {
            bad(&format!("Responses transport error ({:?})", error.kind))
        }
        Error::Interrupted => bad("Responses stream interrupted"),
        _ => bad("invalid Responses reply"),
    }
}
