//! A typed caller of the generated Anthropic crate. Expected requests are the
//! bytes the TypeScript SDK sent for the fixtures named in each test.

use ferry_anthropic::client::{Client, Config};
use ferry_anthropic::ops::messages;
use ferry_anthropic::rt::{
    Error, Nullable, Request, Response, Transport, TransportError, bytes_body,
};
use ferry_anthropic::types::resources::messages::messages as m;

/// Answers one request, after checking it is the one the SDK sent.
struct Replay {
    expect: Request,
    status: u16,
    content_type: &'static str,
    body: String,
}

impl Transport for Replay {
    fn send(&mut self, request: Request) -> Result<Response, TransportError> {
        assert_eq!(request, self.expect);
        Ok(Response {
            status: self.status,
            headers: vec![
                ("content-type".to_owned(), self.content_type.to_owned()),
                ("request-id".to_owned(), "req_fixture".to_owned()),
            ],
            body: bytes_body(self.body.clone().into_bytes()),
        })
    }
}

/// The request for a body, with the headers the SDK sends less those the
/// generated crate lists in `meta::EXCLUDED_HEADERS`.
fn post_messages(body: &str) -> Request {
    let headers = [
        ("accept", "application/json"),
        ("anthropic-version", "2026-10-21"),
        ("authorization", "Bearer ferry-api-key"),
        ("content-type", "application/json"),
    ];
    Request {
        method: "POST".to_owned(),
        url: "https://api.anthropic.com/v1/messages".to_owned(),
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: Some(body.as_bytes().to_vec()),
    }
}

fn client(expect: Request, status: u16, content_type: &'static str, body: &str) -> Client<Replay> {
    Client {
        config: Config::new("ferry-api-key".to_owned()),
        transport: Replay {
            expect,
            status,
            content_type,
            body: body.to_owned(),
        },
    }
}

fn user(text: &str) -> m::MessageParam {
    m::MessageParam::User(m::UserMessageParam::new(m::MessageContentParam::Text(
        text.to_owned(),
    )))
}

const MESSAGE: &str = r#"{"content":[{"citations":null,"text":"Hi! My name is Claude.","type":"text"}],"diagnostics":null,"id":"msg_013Zva2CMHLNnXjNJJKqJ2EF","model":"claude-opus-5-5","role":"assistant","stop_details":null,"stop_reason":"end_turn","stop_sequence":null,"type":"message","usage":{"cache_creation":null,"cache_creation_input_tokens":null,"cache_read_input_tokens":null,"inference_geo":null,"input_tokens":2095,"output_tokens":503,"output_tokens_details":null,"server_tool_use":null,"service_tier":"standard","speed":"standard"},"container":null}"#;

/// Fixture "typed caller, members in declaration order".
#[test]
fn create_message_sends_the_sdk_bytes_and_reads_the_reply() {
    let mut params = m::MessageCreateParamsNonStreaming::new(
        1024,
        vec![user("Hello, Claude")],
        m::Model::ClaudeOpus55,
    );
    let mut metadata = m::Metadata::new();
    metadata.user_id = Some(Nullable::Value("user-123".to_owned()));
    params.metadata = Some(metadata);
    params.stop_sequences = Some(vec!["END".to_owned()]);
    params.system = Some(m::MessageCreateParamsNonStreamingSystem::Text(
        "Be brief.".to_owned(),
    ));
    let expect = post_messages(
        r#"{"max_tokens":1024,"messages":[{"content":"Hello, Claude","role":"user"}],"model":"claude-opus-5-5","metadata":{"user_id":"user-123"},"stop_sequences":["END"],"system":"Be brief."}"#,
    );
    let mut client = client(expect, 200, "application/json", MESSAGE);
    let args = messages::create_0::Args {
        params,
        options: None,
    };
    let reply = messages::create_0::call(&mut client, &args).expect("a message comes back");
    assert!(reply.notes.is_empty(), "{:?}", reply.notes);
    let message = reply.value;
    assert_eq!(message.stop_reason, Nullable::Value(m::StopReason::EndTurn));
    assert_eq!(message.stop_sequence, Nullable::Null);
    assert_eq!(message.usage.input_tokens, 2095);
    match message.content.as_slice() {
        [m::ContentBlock::Text(block)] => {
            assert_eq!(block.text, "Hi! My name is Claude.");
            assert_eq!(block.citations, Nullable::Null);
        }
        other => panic!("expected one text block, got {other:?}"),
    }
    // The SDK exposes the request id as a property; here it is a response header.
    let request_id = reply
        .headers
        .iter()
        .find(|(name, _)| name == "request-id")
        .map(|(_, value)| value.as_str());
    assert_eq!(request_id, Some("req_fixture"));
}

/// Fixture "message, rate limited".
#[test]
fn a_rate_limit_is_the_sdk_error_class() {
    let params =
        m::MessageCreateParamsNonStreaming::new(64, vec![user("Hi")], m::Model::ClaudeOpus55);
    let expect = post_messages(
        r#"{"max_tokens":64,"messages":[{"content":"Hi","role":"user"}],"model":"claude-opus-5-5"}"#,
    );
    let body = r#"{"type":"error","error":{"type":"rate_limit_error","message":"This request would exceed your rate limit."},"request_id":"req_011CSHoEeqs5C35K2UUqR7Fy"}"#;
    let mut client = client(expect, 429, "application/json", body);
    let args = messages::create_0::Args {
        params,
        options: None,
    };
    match messages::create_0::call(&mut client, &args) {
        Err(Error::Api(error)) => {
            assert_eq!(error.status, 429);
            assert_eq!(error.class, Some("RateLimitError"));
            assert!(ferry_anthropic::meta::RETRIED_STATUSES.contains(&429));
        }
        other => panic!("expected an API error, got {other:?}"),
    }
}

fn sse(events: &[(&str, &str)]) -> String {
    events
        .iter()
        .map(|(event, data)| format!("event: {event}\ndata: {data}\n\n"))
        .collect()
}

/// Fixtures "message stream, text deltas with a ping" and "message stream,
/// error event ends the stream".
#[test]
fn a_stream_yields_typed_events_skips_pings_and_stops_on_error() {
    let start = format!(
        r#"{{"type":"message_start","message":{}}}"#,
        MESSAGE.replace(r#""stop_reason":"end_turn""#, r#""stop_reason":null"#)
    );
    let body = sse(&[
        ("message_start", &start),
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":"","citations":null}}"#,
        ),
        ("ping", r#"{"type":"ping"}"#),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello"}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"!"}}"#,
        ),
        (
            "content_block_stop",
            r#"{"type":"content_block_stop","index":0}"#,
        ),
        (
            "error",
            r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
        ),
        ("message_stop", r#"{"type":"message_stop"}"#),
    ]);
    let params =
        m::MessageCreateParamsStreaming::new(1024, vec![user("Hello")], m::Model::ClaudeOpus55);
    let expect = post_messages(
        r#"{"max_tokens":1024,"messages":[{"content":"Hello","role":"user"}],"model":"claude-opus-5-5","stream":true}"#,
    );
    let mut client = client(expect, 200, "text/event-stream", &body);
    let args = messages::create_1::Args {
        params,
        options: None,
    };
    let mut stream = messages::create_1::call(&mut client, &args).expect("the stream opens");
    let mut text = String::new();
    let mut events = 0;
    let mut failure = None;
    for item in stream.by_ref() {
        match item {
            Ok(m::RawMessageStreamEvent::ContentBlockDelta(event)) => {
                events += 1;
                if let m::RawContentBlockDelta::TextDelta(delta) = event.delta {
                    text.push_str(&delta.text);
                }
            }
            Ok(_) => events += 1,
            Err(error) => failure = Some(error),
        }
    }
    assert_eq!(text, "Hello!");
    // Five events before the error; the ping is not one of them and nothing follows the error.
    assert_eq!(events, 5);
    assert!(
        matches!(&failure, Some(Error::StreamEvent { event: Some(name), .. }) if name == "error"),
        "{failure:?}"
    );
    assert!(stream.notes.is_empty(), "{:?}", stream.notes);
}
