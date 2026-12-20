//! A Touchstone worker without tools. It answers one assignment with one
//! Responses API request and prints the answer. `TOUCHSTONE.md` beside the
//! crate manifest states the contract, the settings and the limits.
#![forbid(unsafe_code)]
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "each owned value is bounded by the input or reply budget read at start"
)]

use responses_foundation::Foundation;
use responses_sdk::{
    Builder, Client, Error, Json, Payload, Record, Transport,
    rt::TransportErrorKind,
    types::{CreateResponse, EasyInputMessage, InputTextContent, Response},
};
use std::{
    env,
    fmt::Write as _,
    io::{self, IsTerminal as _, Read as _, Write as _},
    process::ExitCode,
    time::Duration,
};

const NAME: &str = "touchstone-responses";
const DEFAULT_URL: &str = "https://api.openai.com/v1";
const DEFAULT_SECONDS: u64 = 300;
const MAX_SECONDS: u64 = 3600;
const DEFAULT_INPUT_BYTES: usize = 4 << 20;
const DEFAULT_REPLY_BYTES: usize = 16 << 20;
const MAX_BYTES: usize = 64 << 20;

/// Dispatch was attempted. The server may or may not have received it.
const FAILED: u8 = 1;
/// Nothing was sent.
const REFUSED: u8 = 2;

/// Why the worker stops without an answer. `why` never holds a setting's
/// value, a header or any part of a reply body other than receipt fields.
#[derive(Debug, PartialEq, Eq)]
struct Stop {
    code: u8,
    why: String,
}

fn refuse(why: impl Into<String>) -> Stop {
    Stop {
        code: REFUSED,
        why: why.into(),
    }
}

fn fail(why: impl Into<String>) -> Stop {
    Stop {
        code: FAILED,
        why: why.into(),
    }
}

struct Config {
    key: String,
    model: String,
    instructions: String,
    base: String,
    timeout: Duration,
    input_bytes: usize,
    reply_bytes: usize,
}

impl Config {
    /// Reads every setting through `var`, which returns a variable's value
    /// when it is set and is UTF-8.
    fn read(var: &dyn Fn(&str) -> Option<String>) -> Result<Self, Stop> {
        let required =
            |name: &str| var(name).ok_or_else(|| refuse(format!("{name} is not set or not UTF-8")));
        let key = required("OPENAI_API_KEY")?;
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(refuse(
                "OPENAI_API_KEY must be visible ASCII without spaces",
            ));
        }
        let model = required("TOUCHSTONE_MODEL")?;
        if model.is_empty() || model.chars().any(char::is_control) {
            return Err(refuse("TOUCHSTONE_MODEL must name a model"));
        }
        let instructions = required("TOUCHSTONE_SYSTEM_PROMPT")?;
        if instructions.is_empty() {
            return Err(refuse("TOUCHSTONE_SYSTEM_PROMPT must be nonempty UTF-8"));
        }
        let base = var("TOUCHSTONE_RESPONSES_URL").unwrap_or_else(|| DEFAULT_URL.to_owned());
        if !base_allowed(&base) {
            return Err(refuse(
                "TOUCHSTONE_RESPONSES_URL must be https://HOST/PATH or http://127.0.0.1:PORT/PATH, without a query or credentials",
            ));
        }
        let seconds = number(var, "TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS", DEFAULT_SECONDS)?;
        if !(1..=MAX_SECONDS).contains(&seconds) {
            return Err(refuse(format!(
                "TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS must be from 1 to {MAX_SECONDS}"
            )));
        }
        let bytes = |name: &str, default: usize| {
            let value = number(var, name, default as u64)?;
            usize::try_from(value)
                .ok()
                .filter(|n| (1..=MAX_BYTES).contains(n))
                .ok_or_else(|| refuse(format!("{name} must be from 1 to {MAX_BYTES}")))
        };
        Ok(Self {
            key,
            model,
            instructions,
            base,
            timeout: Duration::from_secs(seconds),
            input_bytes: bytes("TOUCHSTONE_RESPONSES_INPUT_BYTES", DEFAULT_INPUT_BYTES)?,
            reply_bytes: bytes("TOUCHSTONE_RESPONSES_REPLY_BYTES", DEFAULT_REPLY_BYTES)?,
        })
    }
}

fn number(var: &dyn Fn(&str) -> Option<String>, name: &str, default: u64) -> Result<u64, Stop> {
    match var(name) {
        None => Ok(default),
        Some(text) => text
            .parse()
            .map_err(|_| refuse(format!("{name} must be a whole number"))),
    }
}

/// TLS anywhere, or cleartext to the loopback address a local peer listens on.
/// A query, fragment or user part could carry a secret into an error, so none
/// is accepted.
fn base_allowed(url: &str) -> bool {
    let host = url.strip_prefix("https://").or_else(|| {
        url.strip_prefix("http://")
            .filter(|rest| rest.split(['/', ':']).next() == Some("127.0.0.1"))
    });
    host.is_some_and(|host| !host.is_empty() && !host.starts_with('/'))
        && url
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'?' | b'#' | b'@' | b'\\'))
}

/// The answer and the line that identifies the exchange that produced it.
#[derive(Debug, PartialEq, Eq)]
struct Answer {
    text: String,
    receipt: String,
}

fn text(value: &str) -> Builder<InputTextContent> {
    InputTextContent::builder()
        .with_type("input_text")
        .with_text(value)
}

/// One user message. The selected rows come first as their own part, then the
/// assignment. Each is one JSON string holding the bytes received.
fn request(config: &Config, prompt: &str, rows: &str) -> Builder<CreateResponse> {
    let mut parts = Vec::with_capacity(2);
    if !rows.is_empty() {
        parts.push(text(rows));
    }
    parts.push(text(prompt));
    CreateResponse::builder()
        .with_model(config.model.as_str())
        .with_instructions(config.instructions.as_str())
        .with_input(vec![
            EasyInputMessage::builder()
                .with_role("user")
                .with_content(parts),
        ])
        .with_store(false)
}

/// Sends the assignment once and returns the completed answer.
fn ask<T: Transport>(
    config: &Config,
    prompt: &str,
    rows: &str,
    transport: T,
) -> Result<Answer, Stop> {
    if prompt.is_empty() {
        return Err(refuse("the assignment is empty"));
    }
    let sent = prompt.len() + rows.len() + config.instructions.len();
    if sent > config.input_bytes {
        return Err(refuse(format!(
            "the assignment, selected rows and instructions hold {sent} bytes, over the limit of {}",
            config.input_bytes
        )));
    }
    let headers = vec![("Authorization".to_owned(), format!("Bearer {}", config.key))];
    let mut client = Client::new(transport, &config.base, headers, config.reply_bytes);
    let reply = client
        .create(request(config, prompt, rows))
        .map_err(|error| stopped(config, error))?;
    let Payload::Json(response) = reply.body else {
        let mut why = format!("HTTP {} carried no JSON response", reply.meta.status);
        field(&mut why, "request", reply.meta.request_id());
        return Err(fail(why));
    };
    let (json, request_id) = (response.as_json(), reply.meta.request_id());
    let Ok(status) = only(json, "status") else {
        let receipt = receipt(&response, None, request_id);
        return Err(fail(format!(
            "the response states its status twice;{receipt}"
        )));
    };
    let status = status.and_then(Json::as_str);
    let receipt = receipt(&response, status, request_id);
    if status != Some("completed") {
        let mut why = "the response did not complete".to_owned();
        field(
            &mut why,
            "reason",
            member(response.incomplete_details(), "reason"),
        );
        field(&mut why, "error", member(response.error(), "code"));
        return Err(fail(format!("{why};{receipt}")));
    }
    let text = final_text(json).map_err(|why| fail(format!("{why};{receipt}")))?;
    if text.is_empty() {
        return Err(fail(format!(
            "the completed response holds no final text;{receipt}"
        )));
    }
    Ok(Answer { text, receipt })
}

fn member<'a>(part: Option<&'a Json>, key: &str) -> Option<&'a str> {
    part?.get(key)?.as_str()
}

/// The member of this name. A name given twice has no single meaning.
fn only<'a>(value: &'a Json, key: &str) -> Result<Option<&'a Json>, ()> {
    let mut found = value
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, _)| name == key);
    match (found.next(), found.next()) {
        (first, None) => Ok(first.map(|(_, value)| value)),
        _ => Err(()),
    }
}

/// The text of the messages marked as the final answer. When no message is
/// marked so, the text of the messages that carry no phase. Commentary is
/// never part of the answer. Anything that would make the text a guess or a
/// fragment is an error: a refusal beside it, a part that is not text, or an
/// output that is not the documented shape.
fn final_text(response: &Json) -> Result<String, &'static str> {
    let output = only(response, "output")
        .map_err(|()| "the response gives its output twice")?
        .and_then(Json::as_array)
        .ok_or("the response has no output list")?;
    let (mut marked, mut unmarked, mut any_marked) = (String::new(), String::new(), false);
    for item in output {
        let get = |key| only(item, key).map_err(|()| "ambiguous message field");
        match get("type")?.and_then(Json::as_str) {
            Some("message") => {}
            Some(_) => continue,
            None => return Err("an output item has no type"),
        }
        let text = match get("phase")? {
            None | Some(Json::Null) => &mut unmarked,
            Some(Json::String(phase)) if phase == "final_answer" => {
                any_marked = true;
                &mut marked
            }
            // Commentary, or a phase introduced later that is not the answer.
            Some(Json::String(_)) => continue,
            Some(_) => return Err("a message phase is not text"),
        };
        if get("status")?.is_some_and(|status| status.as_str() != Some("completed")) {
            return Err("an answer message did not complete");
        }
        let parts = get("content")?
            .and_then(Json::as_array)
            .ok_or("a message has no content list")?;
        for part in parts {
            let value = |key| only(part, key).map_err(|()| "ambiguous answer part");
            match value("type")?.and_then(Json::as_str) {
                Some("output_text") => text.push_str(
                    value("text")?
                        .and_then(Json::as_str)
                        .ok_or("an output text part has no text")?,
                ),
                Some("refusal") => return Err("the answer holds a refusal"),
                _ => return Err("an answer part is not text"),
            }
        }
    }
    Ok(if any_marked { marked } else { unmarked })
}

/// Identifiers, then whichever usage counts the reply reports.
fn receipt(response: &Record<Response>, status: Option<&str>, request_id: Option<&str>) -> String {
    let mut out = String::new();
    field(&mut out, "response", response.id().and_then(Json::as_str));
    field(&mut out, "request", request_id);
    field(&mut out, "model", response.model().and_then(Json::as_str));
    field(&mut out, "status", status);
    let usage = response.usage();
    for (name, path) in [
        ("input_tokens", &["input_tokens"][..]),
        ("cached_tokens", &["input_tokens_details", "cached_tokens"]),
        ("output_tokens", &["output_tokens"]),
        (
            "reasoning_tokens",
            &["output_tokens_details", "reasoning_tokens"],
        ),
        ("total_tokens", &["total_tokens"]),
    ] {
        let count = path
            .iter()
            .try_fold(usage, |value, key| Some(value?.get(key)));
        if let Some(Some(Json::Number(count))) = count {
            field(&mut out, name, Some(count.as_str()));
        }
    }
    out
}

/// Escape delimiters reversibly to keep one line without losing identifier bytes.
fn field(out: &mut String, name: &str, value: Option<&str>) {
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        let _ = write!(out, " {name}=");
        responses_sdk::rt::percent_encode(value, "-_.:/+", false, out);
    }
}

/// A transport's own message can name the URL or hold text from the peer, so
/// only its kind is reported.
fn transport(config: &Config, kind: TransportErrorKind) -> String {
    match kind {
        TransportErrorKind::Timeout => format!("no reply within {} s", config.timeout.as_secs()),
        TransportErrorKind::TooLarge => format!("the reply is over {} bytes", config.reply_bytes),
        TransportErrorKind::Connect => "could not connect".to_owned(),
        TransportErrorKind::Io => "the connection failed".to_owned(),
        TransportErrorKind::Other => "the transport failed".to_owned(),
    }
}

/// An error body can repeat part of the key, so only its type and code are read.
fn stopped(config: &Config, error: Error) -> Stop {
    match error {
        Error::Schema(violation) => refuse(format!(
            "the request is not valid at {} ({})",
            violation.pointer, violation.rule
        )),
        Error::Invalid(what) | Error::Missing(what) => {
            refuse(format!("the request is not valid: {what}"))
        }
        Error::Transport(error) => fail(transport(config, error.kind)),
        // The headers arrived before the body failed, so the request is known.
        Error::Read { meta, error } => {
            let mut why = transport(config, error.kind);
            field(&mut why, "request", meta.request_id());
            fail(why)
        }
        Error::Http { meta, body } => {
            let mut why = format!("HTTP {}", meta.status);
            let json = Json::parse(&body).ok();
            let detail = |key: &str| json.as_ref()?.get("error")?.get(key)?.as_str();
            field(&mut why, "type", detail("type"));
            field(&mut why, "code", detail("code"));
            field(&mut why, "request", meta.request_id());
            fail(why)
        }
        Error::InvalidBody { meta, .. } => {
            let mut why = format!("HTTP {} body is not a JSON object", meta.status);
            field(&mut why, "request", meta.request_id());
            fail(why)
        }
        Error::Sse(_) | Error::BadEvent(_) | Error::Interrupted => {
            fail("the reply was a stream, which was not requested")
        }
    }
}

/// The assignment is the only argument. Selected rows arrive on standard
/// input, which is read up to one byte past the budget so that an excess is
/// seen without holding it.
fn inputs(config: &Config) -> Result<(String, String), Stop> {
    let mut args = env::args_os().skip(1);
    let (Some(prompt), None) = (args.next(), args.next()) else {
        return Err(refuse(
            "expected the assignment as the only argument; see TOUCHSTONE.md",
        ));
    };
    let prompt = prompt
        .into_string()
        .map_err(|_| refuse("the assignment is not UTF-8"))?;
    let mut rows = Vec::new();
    let stdin = io::stdin();
    if !stdin.is_terminal() {
        let most = config.input_bytes as u64 + 1;
        stdin
            .lock()
            .take(most)
            .read_to_end(&mut rows)
            .map_err(|_| refuse("the selected rows could not be read"))?;
    }
    if rows.len() > config.input_bytes {
        return Err(refuse(format!(
            "selected rows exceed the input limit of {} bytes",
            config.input_bytes
        )));
    }
    let rows = String::from_utf8(rows).map_err(|_| refuse("the selected rows are not UTF-8"))?;
    Ok((prompt, rows))
}

fn run() -> Result<Answer, Stop> {
    // A malformed destination must never fall back to the public endpoint.
    let config =
        Config::read(&|name| env::var_os(name).map(|v| v.into_string().unwrap_or_default()))?;
    let (prompt, rows) = inputs(&config)?;
    let transport = Foundation {
        timeout: config.timeout,
        max_message_bytes: config.reply_bytes,
    };
    ask(&config, &prompt, &rows, transport)
}

fn main() -> ExitCode {
    let stop = match run() {
        Ok(answer) => {
            let mut out = io::stdout().lock();
            if out
                .write_all(answer.text.as_bytes())
                .and_then(|()| out.flush())
                .is_ok()
            {
                eprintln!("{NAME}: receipt{}", answer.receipt);
                return ExitCode::SUCCESS;
            }
            fail(format!(
                "the answer could not be written;{}",
                answer.receipt
            ))
        }
        Err(stop) => stop,
    };
    eprintln!("{NAME}: {}", stop.why);
    ExitCode::from(stop.code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use responses_sdk::{
        Request,
        rt::{Response, TransportError, bytes_body},
    };

    const KEY: &str = "sk-dummy-0123456789";
    const SYSTEM: &str = "Read history at $TOUCHSTONE_HISTORY.\nQuote \"exactly\".";

    fn settings(extra: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let mut all = vec![
            ("OPENAI_API_KEY", KEY),
            ("TOUCHSTONE_MODEL", "model-x"),
            ("TOUCHSTONE_SYSTEM_PROMPT", SYSTEM),
        ];
        all.extend_from_slice(extra);
        let all: Vec<(String, String)> = all
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect();
        // A later entry replaces an earlier one of the same name.
        move |name| {
            all.iter()
                .rev()
                .find(|(candidate, _)| candidate == name)
                .map(|(_, value)| value.clone())
        }
    }

    fn config(extra: &[(&str, &str)]) -> Config {
        Config::read(&settings(extra)).expect("settings")
    }

    /// Records each request and gives the same reply to all of them.
    struct Peer {
        reply: Result<(u16, String), TransportErrorKind>,
        seen: Vec<Request>,
    }

    impl Peer {
        fn new(status: u16, body: impl Into<String>) -> Self {
            Self {
                reply: Ok((status, body.into())),
                seen: Vec::new(),
            }
        }
    }

    impl Transport for &mut Peer {
        fn send(&mut self, request: Request) -> Result<Response, TransportError> {
            self.seen.push(request);
            let (status, body) = self.reply.as_ref().map_err(|kind| TransportError {
                kind: *kind,
                message: format!("peer said {KEY}"),
            })?;
            Ok(Response {
                status: *status,
                headers: vec![
                    ("Content-Type".to_owned(), "application/json".to_owned()),
                    ("X-Request-Id".to_owned(), "req_7".to_owned()),
                ],
                body: bytes_body(body.as_bytes().to_vec()),
            })
        }
    }

    const COMPLETED: &str = r##"{"id":"resp_1","model":"model-x-2026","status":"completed","output":[
        {"type":"reasoning","summary":[]},
        {"type":"message","content":[{"type":"output_text","text":"# Title\n\n- one\n"},{"type":"output_text","text":"- two"}]}],
        "usage":{"input_tokens":40,"input_tokens_details":{"cached_tokens":32},"output_tokens":9,"output_tokens_details":{"reasoning_tokens":3},"total_tokens":49}}"##;

    #[test]
    fn sends_rows_assignment_and_instructions_once_each_as_received() {
        let mut peer = Peer::new(200, COMPLETED);
        let rows = "{\"ref\":\"a1\",\"text\":\"caf\u{e9} \\\"x\\\"\"}\n{\"ref\":\"b2\"}\n";
        let prompt = "Profile body\n\n---\n\nSummarise \"these\".\t";
        let answer = ask(&config(&[]), prompt, rows, &mut peer).expect("answer");
        assert_eq!(answer.text, "# Title\n\n- one\n- two");
        assert_eq!(
            answer.receipt,
            " response=resp_1 request=req_7 model=model-x-2026 status=completed input_tokens=40 cached_tokens=32 output_tokens=9 reasoning_tokens=3 total_tokens=49"
        );

        let [request] = &peer.seen[..] else {
            panic!("one request, not {}", peer.seen.len())
        };
        assert_eq!(request.method, "POST");
        assert_eq!(request.url, "https://api.openai.com/v1/responses");
        assert_eq!(
            request.headers,
            [
                ("Authorization", "Bearer sk-dummy-0123456789"),
                ("Accept", "application/json"),
                ("Content-Type", "application/json"),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
        );
        let body = Json::parse(request.body.as_deref().expect("body")).expect("JSON body");
        let expected = Json::Object(vec![
            ("model".to_owned(), Json::String("model-x".to_owned())),
            ("instructions".to_owned(), Json::String(SYSTEM.to_owned())),
            (
                "input".to_owned(),
                Json::Array(vec![Json::Object(vec![
                    ("role".to_owned(), Json::String("user".to_owned())),
                    (
                        "content".to_owned(),
                        Json::Array(
                            [rows, prompt]
                                .map(|part| {
                                    Json::Object(vec![
                                        ("type".to_owned(), Json::String("input_text".to_owned())),
                                        ("text".to_owned(), Json::String(part.to_owned())),
                                    ])
                                })
                                .to_vec(),
                        ),
                    ),
                ])]),
            ),
            ("store".to_owned(), Json::Bool(false)),
        ]);
        assert_eq!(body, expected);
    }

    #[test]
    fn an_assignment_without_rows_is_a_single_part() {
        let mut peer = Peer::new(200, COMPLETED);
        ask(&config(&[]), "Only this", "", &mut peer).expect("answer");
        let body = Json::parse(peer.seen[0].body.as_deref().expect("body")).expect("JSON body");
        let content = body.get("input").and_then(Json::as_array).expect("input")[0]
            .get("content")
            .and_then(Json::as_array)
            .expect("content");
        assert_eq!(content.len(), 1);
        assert_eq!(
            content[0].get("text").and_then(Json::as_str),
            Some("Only this")
        );
        assert!(body.get("tools").is_none() && body.get("stream").is_none());
    }

    #[test]
    fn a_receipt_reports_only_the_usage_present() {
        let mut peer = Peer::new(
            200,
            r#"{"id":"resp 2\n","status":"completed","usage":{"input_tokens":5},
                "output":[{"type":"message","content":[{"type":"output_text","text":"ok"}]}]}"#,
        );
        let answer = ask(&config(&[]), "p", "", &mut peer).expect("answer");
        assert_eq!(
            answer.receipt,
            " response=resp%202%0A request=req_7 status=completed input_tokens=5"
        );
    }

    #[test]
    fn an_unfinished_or_empty_response_is_a_failure_with_its_receipt() {
        for (body, why) in [
            (
                r#"{"id":"resp_3","status":"incomplete","incomplete_details":{"reason":"max_output_tokens"},
                    "output":[{"type":"message","content":[{"type":"output_text","text":"partial"}]}],
                    "usage":{"input_tokens":5,"output_tokens":2,"total_tokens":7}}"#,
                "the response did not complete reason=max_output_tokens; response=resp_3 request=req_7 status=incomplete input_tokens=5 output_tokens=2 total_tokens=7",
            ),
            (
                r#"{"id":"resp_4","status":"failed","error":{"code":"server_error","message":"secret words"}}"#,
                "the response did not complete error=server_error; response=resp_4 request=req_7 status=failed",
            ),
            (
                r#"{"id":"resp_5","status":"completed","output":[{"type":"message","content":[{"type":"refusal","refusal":"no"}]}]}"#,
                "the answer holds a refusal; response=resp_5 request=req_7 status=completed",
            ),
            (
                r#"{"id":"resp_6"}"#,
                "the response did not complete; response=resp_6 request=req_7",
            ),
        ] {
            let mut peer = Peer::new(200, body);
            assert_eq!(
                ask(&config(&[]), "p", "", &mut peer),
                Err(fail(why)),
                "{body}"
            );
            assert_eq!(peer.seen.len(), 1);
        }
    }

    fn completed(output: &str) -> String {
        format!(r#"{{"id":"r","status":"completed","output":{output}}}"#)
    }

    #[test]
    fn commentary_is_left_out_and_unphased_text_is_the_fallback() {
        let said = |phase: &str, text: &str| {
            format!(
                r#"{{"type":"message"{phase},"content":[{{"type":"output_text","text":"{text}"}}]}}"#
            )
        };
        let commentary = said(r#","phase":"commentary""#, "Looking. ");
        let answer = said(r#","phase":"final_answer""#, "Final.");
        let later = said(r#","phase":"afterword""#, "Later.");
        let plain = said("", "Plain.");
        let null = said(r#","phase":null"#, " Null.");
        for (items, text) in [
            (vec![&commentary, &answer], Some("Final.")),
            (
                vec![&commentary, &answer, &later, &answer],
                Some("Final.Final."),
            ),
            // A marked answer is the answer even beside unphased text.
            (vec![&plain, &answer], Some("Final.")),
            (vec![&commentary, &plain, &null], Some("Plain. Null.")),
            (vec![&commentary], None),
            (vec![&later], None),
        ] {
            let items = items.into_iter().map(String::as_str).collect::<Vec<_>>();
            let mut peer = Peer::new(200, completed(&format!("[{}]", items.join(","))));
            let got = ask(&config(&[]), "p", "", &mut peer);
            match text {
                Some(text) => assert_eq!(got.expect("answer").text, text),
                None => assert_eq!(
                    got,
                    Err(fail(
                        "the completed response holds no final text; response=r request=req_7 status=completed"
                    ))
                ),
            }
        }
    }

    #[test]
    fn an_ambiguous_partial_or_malformed_response_is_not_an_answer() {
        let text = r#"{"type":"output_text","text":"Half"}"#;
        for (body, why) in [
            (
                r#"{"id":"r","status":"completed","status":"failed","output":[]}"#.to_owned(),
                "the response states its status twice; response=r request=req_7",
            ),
            (
                format!(
                    r#"{{"id":"r","status":"completed","output":[],"output":[{{"type":"message","content":[{text}]}}]}}"#
                ),
                "the response gives its output twice; response=r request=req_7 status=completed",
            ),
            (
                completed(&format!(
                    r#"[{{"type":"message","content":[{text},{{"type":"refusal","refusal":"no"}}]}}]"#
                ))
                .to_owned(),
                "the answer holds a refusal; response=r request=req_7 status=completed",
            ),
            (
                completed(&format!(
                    r#"[{{"type":"message","content":[{text},{{"type":"output_audio"}}]}}]"#
                ))
                .to_owned(),
                "an answer part is not text; response=r request=req_7 status=completed",
            ),
            (
                completed(r#"[{"type":"message","content":[{"type":"output_text","text":7}]}]"#)
                    .to_owned(),
                "an output text part has no text; response=r request=req_7 status=completed",
            ),
            (
                completed(r#"[{"type":"message","content":"Half"}]"#).to_owned(),
                "a message has no content list; response=r request=req_7 status=completed",
            ),
            (
                completed(r#"[{"type":"message","phase":1,"content":[]}]"#).to_owned(),
                "a message phase is not text; response=r request=req_7 status=completed",
            ),
            (
                completed(r#"[{"type":"message","phase":"final_answer","phase":"commentary","content":[{"type":"output_text","text":"private"}]}]"#).to_owned(),
                "ambiguous message field; response=r request=req_7 status=completed",
            ),
            (
                completed(r#"[{"type":"message","status":"incomplete","content":[{"type":"output_text","text":"partial"}]}]"#).to_owned(),
                "an answer message did not complete; response=r request=req_7 status=completed",
            ),
            (
                completed(r#"[{"content":[]}]"#).to_owned(),
                "an output item has no type; response=r request=req_7 status=completed",
            ),
            (
                completed(r#"{"type":"message"}"#).to_owned(),
                "the response has no output list; response=r request=req_7 status=completed",
            ),
            (
                r#"{"id":"r","status":"completed"}"#.to_owned(),
                "the response has no output list; response=r request=req_7 status=completed",
            ),
        ] {
            let mut peer = Peer::new(200, body);
            assert_eq!(ask(&config(&[]), "p", "", &mut peer), Err(fail(why)));
        }
    }

    #[test]
    fn a_long_identifier_is_reported_whole() {
        let id = "resp_".to_owned() + &"a1".repeat(400);
        let body = format!(
            r#"{{"id":"{id}","status":"completed","output":[{{"type":"message","content":[{{"type":"output_text","text":"ok"}}]}}]}}"#
        );
        let mut peer = Peer::new(200, body);
        let answer = ask(&config(&[]), "p", "", &mut peer).expect("answer");
        assert_eq!(
            answer.receipt,
            format!(" response={id} request=req_7 status=completed")
        );
    }

    #[test]
    fn an_error_reply_is_reported_once_without_its_text() {
        for (status, body, why) in [
            (
                401,
                r#"{"error":{"message":"Incorrect API key provided: sk-dummy-0123456789","type":"invalid_request_error","code":"invalid_api_key"}}"#,
                "HTTP 401 type=invalid_request_error code=invalid_api_key request=req_7",
            ),
            (
                429,
                r#"{"error":{"message":"slow down","type":"rate_limit_exceeded","code":null}}"#,
                "HTTP 429 type=rate_limit_exceeded request=req_7",
            ),
            (
                500,
                "sk-dummy-0123456789 upstream",
                "HTTP 500 request=req_7",
            ),
            (
                200,
                "[\"sk-dummy-0123456789\"]",
                "HTTP 200 body is not a JSON object request=req_7",
            ),
        ] {
            let mut peer = Peer::new(status, body);
            let stop = ask(&config(&[]), "p", "", &mut peer).expect_err("failure");
            assert_eq!(stop, fail(why));
            assert_eq!(peer.seen.len(), 1, "no second attempt after {status}");
        }
    }

    #[test]
    fn a_transport_failure_names_its_kind_and_nothing_else() {
        let limits = [
            ("TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS", "7"),
            ("TOUCHSTONE_RESPONSES_REPLY_BYTES", "64"),
        ];
        for (kind, why) in [
            (TransportErrorKind::Timeout, "no reply within 7 s"),
            (TransportErrorKind::TooLarge, "the reply is over 64 bytes"),
            (TransportErrorKind::Connect, "could not connect"),
            (TransportErrorKind::Io, "the connection failed"),
            (TransportErrorKind::Other, "the transport failed"),
        ] {
            let mut peer = Peer {
                reply: Err(kind),
                seen: Vec::new(),
            };
            assert_eq!(ask(&config(&limits), "p", "", &mut peer), Err(fail(why)));
            assert_eq!(peer.seen.len(), 1);
        }
    }

    #[test]
    fn a_reply_over_the_budget_is_refused_by_the_reader() {
        let mut peer = Peer::new(200, COMPLETED);
        let small = [("TOUCHSTONE_RESPONSES_REPLY_BYTES", "100")];
        assert_eq!(
            ask(&config(&small), "p", "", &mut peer),
            Err(fail("the reply is over 100 bytes request=req_7"))
        );
        assert_eq!(peer.seen.len(), 1);
    }

    #[test]
    fn input_over_the_budget_or_empty_is_refused_before_sending() {
        // Room for the instructions and eight more bytes.
        let most = (SYSTEM.len() + 8).to_string();
        let limit = [("TOUCHSTONE_RESPONSES_INPUT_BYTES", most.as_str())];
        let mut peer = Peer::new(200, COMPLETED);
        assert_eq!(
            ask(&config(&limit), "12345", "6789", &mut peer),
            Err(refuse(format!(
                "the assignment, selected rows and instructions hold {} bytes, over the limit of {most}",
                SYSTEM.len() + 9
            )))
        );
        assert!(peer.seen.is_empty());
        assert!(ask(&config(&limit), "12345", "678", &mut peer).is_ok());
        assert_eq!(peer.seen.len(), 1);
        assert_eq!(
            ask(&config(&[]), "", "rows", &mut peer),
            Err(refuse("the assignment is empty"))
        );
        assert_eq!(peer.seen.len(), 1);
    }

    #[test]
    fn settings_are_checked_and_a_refusal_never_repeats_a_value() {
        let unset = |missing: &'static str| {
            let all = settings(&[]);
            move |name: &str| if name == missing { None } else { all(name) }
        };
        for name in [
            "OPENAI_API_KEY",
            "TOUCHSTONE_MODEL",
            "TOUCHSTONE_SYSTEM_PROMPT",
        ] {
            let stop = Config::read(&unset(name)).err().expect("refusal");
            assert_eq!(stop, refuse(format!("{name} is not set or not UTF-8")));
        }
        for (name, value) in [
            ("OPENAI_API_KEY", ""),
            ("OPENAI_API_KEY", "sk-secret value"),
            ("OPENAI_API_KEY", "sk-secret\r\nX-Extra: 1"),
            ("TOUCHSTONE_MODEL", ""),
            ("TOUCHSTONE_MODEL", "model\nsecret"),
            ("TOUCHSTONE_RESPONSES_URL", "http://example.test/v1"),
            (
                "TOUCHSTONE_RESPONSES_URL",
                "http://127.0.0.1.example.test/v1",
            ),
            ("TOUCHSTONE_RESPONSES_URL", "https://"),
            ("TOUCHSTONE_RESPONSES_URL", "https:///v1"),
            (
                "TOUCHSTONE_RESPONSES_URL",
                "https://user:secret@example.test/v1",
            ),
            (
                "TOUCHSTONE_RESPONSES_URL",
                "https://example.test/v1?key=secret",
            ),
            ("TOUCHSTONE_RESPONSES_URL", "ftp://example.test"),
            ("TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS", "0"),
            ("TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS", "3601"),
            ("TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS", "soon"),
            ("TOUCHSTONE_RESPONSES_INPUT_BYTES", "0"),
            ("TOUCHSTONE_RESPONSES_INPUT_BYTES", "67108865"),
            ("TOUCHSTONE_RESPONSES_REPLY_BYTES", "-1"),
            (
                "TOUCHSTONE_RESPONSES_REPLY_BYTES",
                "99999999999999999999999",
            ),
        ] {
            let stop = Config::read(&settings(&[(name, value)]))
                .err()
                .unwrap_or_else(|| panic!("{name}={value:?} was accepted"));
            assert_eq!(stop.code, REFUSED);
            assert!(stop.why.starts_with(name), "{}", stop.why);
            assert!(!stop.why.contains("secret"), "{}", stop.why);
        }
        let config = config(&[
            ("TOUCHSTONE_RESPONSES_URL", "http://127.0.0.1:8080/v1"),
            ("TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS", "3600"),
            ("TOUCHSTONE_RESPONSES_INPUT_BYTES", "67108864"),
        ]);
        assert_eq!(config.base, "http://127.0.0.1:8080/v1");
        assert_eq!(config.timeout, Duration::from_secs(3600));
        assert_eq!(config.input_bytes, MAX_BYTES);
        assert_eq!(config.reply_bytes, DEFAULT_REPLY_BYTES);
    }
}
