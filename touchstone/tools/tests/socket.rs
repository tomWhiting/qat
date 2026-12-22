//! Only the socket is scripted. The SDK builds, checks and parses each frame.
#![cfg(target_os = "macos")]
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "The scripted peer owns its short frame lists"
)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "The module keeps the visibility it has inside the provider"
)]
#[path = "../provider/responses/socket.rs"]
mod socket;

use responses_sdk::{
    Builder, Client, Connect, Duplex, Error, Frame, IntoJson, Json, Request, StreamKind,
    rt::{TransportError, TransportErrorKind},
    types::{CreateResponse, EasyInputMessage, InputTextContent},
};
use socket::Warm;
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

const CREATED: &str = r#"{"type":"response.created","response":{"id":"r"}}"#;
const DELTA: &str = r#"{"type":"response.output_text.delta","delta":"provisional"}"#;
const DONE: &str = r#"{"type":"response.completed","response":{"id":"r","status":"completed"}}"#;

#[derive(Default)]
struct Log {
    handshakes: Vec<Request>,
    sent: Vec<Frame>,
    reads: usize,
    closes: usize,
}

enum Step {
    Text(&'static str),
    Binary,
    Fail,
}

struct Peer(VecDeque<Step>, Rc<RefCell<Log>>);
struct Line(VecDeque<Step>, Rc<RefCell<Log>>);

impl Connect for Peer {
    fn connect(&mut self, request: Request) -> Result<Box<dyn Duplex>, TransportError> {
        self.1.borrow_mut().handshakes.push(request);
        Ok(Box::new(Line(std::mem::take(&mut self.0), self.1.clone())))
    }
}

impl Duplex for Line {
    fn send(&mut self, frame: Frame) -> Result<(), TransportError> {
        self.1.borrow_mut().sent.push(frame);
        Ok(())
    }
    fn receive(&mut self) -> Result<Option<Frame>, TransportError> {
        self.1.borrow_mut().reads += 1;
        match self.0.pop_front() {
            Some(Step::Text(text)) => Ok(Some(Frame::Text(text.into()))),
            Some(Step::Binary) => Ok(Some(Frame::Binary(DONE.into()))),
            Some(Step::Fail) => Err(TransportError {
                kind: TransportErrorKind::Timeout,
                message: "scripted".into(),
            }),
            None => Ok(None),
        }
    }
    fn close(&mut self) -> Result<(), TransportError> {
        self.1.borrow_mut().closes += 1;
        Ok(())
    }
}

fn open(script: impl IntoIterator<Item = Step>) -> (Warm, Rc<RefCell<Log>>) {
    let log = Rc::new(RefCell::new(Log::default()));
    let mut client = Client::new(
        Peer(script.into_iter().collect(), log.clone()),
        "https://test.invalid/v1",
        vec![("Authorization".into(), "Bearer dummy".into())],
        4096,
    );
    (Warm::open(&mut client).expect("scripted handshake"), log)
}

// The same shape as the HTTP session template.
fn body(prompt: &str) -> Builder<CreateResponse> {
    let part = InputTextContent::builder()
        .with_type("input_text")
        .with_text(prompt);
    let message = EasyInputMessage::builder()
        .with_type("message")
        .with_role("user")
        .with_content(vec![part]);
    CreateResponse::builder()
        .with_model("test")
        .with_instructions("Pinned prompt")
        .with_stream(true)
        .with_store(false)
        .with_include(vec!["reasoning.encrypted_content"])
        .with_raw("input", vec![message].into_json())
}

fn sent(log: &Rc<RefCell<Log>>, index: usize) -> Json {
    match &log.borrow().sent[index] {
        Frame::Text(text) => Json::parse(text.as_bytes()).expect("sent JSON"),
        Frame::Binary(_) => panic!("binary request"),
    }
}

#[test]
fn one_handshake_serves_each_turn_frame_by_frame() {
    let (mut warm, log) = open([CREATED, DELTA, DONE, CREATED, DONE].map(Step::Text));
    {
        let mut turn = warm.create(body("first")).expect("first send");
        let event = turn.next().expect("event").expect("created");
        assert_eq!(event.stream_kind(), StreamKind::ResponseCreated);
        // The delta is available before the peer has produced its terminal.
        assert_eq!(log.borrow().reads, 1);
        let event = turn.next().expect("event").expect("delta");
        assert_eq!(
            event.raw.get("delta").and_then(Json::as_str),
            Some("provisional")
        );
        assert_eq!(log.borrow().reads, 2);
        let event = turn.next().expect("event").expect("completed");
        assert_eq!(event.stream_kind(), StreamKind::ResponseCompleted);
        assert!(turn.next().is_none());
        assert_eq!(log.borrow().reads, 3);
    }
    let kinds = warm
        .create(body("second"))
        .expect("warm send")
        .map(|event| event.expect("event").stream_kind())
        .collect::<Vec<_>>();
    assert_eq!(
        kinds,
        [StreamKind::ResponseCreated, StreamKind::ResponseCompleted]
    );
    {
        let log = log.borrow();
        assert_eq!(log.handshakes.len(), 1);
        assert_eq!(log.handshakes[0].url, "wss://test.invalid/v1/responses");
        assert_eq!(log.sent.len(), 2);
        assert_eq!(log.closes, 0);
    }
    for (index, prompt) in ["first", "second"].into_iter().enumerate() {
        let request = sent(&log, index);
        assert_eq!(
            request.get("type").and_then(Json::as_str),
            Some("response.create")
        );
        assert!(request.get("stream").is_none());
        assert!(request.get("previous_response_id").is_none());
        assert_eq!(request.get("store"), Some(&Json::Bool(false)));
        assert!(request.to_text().contains(prompt));
    }
    drop(warm);
    assert_eq!(log.borrow().closes, 1);
}

#[test]
fn a_failed_turn_retires_the_socket_without_another_send() {
    let failed = r#"{"type":"response.failed","response":{"id":"r","status":"failed"}}"#;
    let incomplete =
        r#"{"type":"response.incomplete","response":{"id":"r","status":"incomplete"}}"#;
    let protocol = r#"{"type":"error","error":{"message":"scripted"}}"#;
    let lane = r#"{"type":"response.completed","stream_id":"other","response":{"id":"r","status":"completed"}}"#;
    let cases: [(&str, Vec<Step>); 9] = [
        ("peer close", vec![Step::Text(CREATED)]),
        (
            "read failure",
            vec![Step::Text(CREATED), Step::Fail, Step::Text(DONE)],
        ),
        ("failed", vec![Step::Text(failed), Step::Text(DONE)]),
        ("incomplete", vec![Step::Text(incomplete), Step::Text(DONE)]),
        ("error event", vec![Step::Text(protocol), Step::Text(DONE)]),
        ("binary", vec![Step::Binary, Step::Text(DONE)]),
        ("not an event", vec![Step::Text("[DONE]"), Step::Text(DONE)]),
        (
            "ambiguous",
            vec![Step::Text(
                r#"{"type":"response.completed","type":"response.failed"}"#,
            )],
        ),
        ("foreign lane", vec![Step::Text(lane), Step::Text(DONE)]),
    ];
    for (name, script) in cases {
        let (mut warm, log) = open(script);
        let events = warm.create(body("only")).expect("send").collect::<Vec<_>>();
        let last = events.last().expect(name);
        match name {
            "peer close" => assert!(matches!(last, Err(Error::Interrupted)), "{name}"),
            "read failure" => assert!(matches!(last, Err(Error::Transport(_))), "{name}"),
            "failed" | "incomplete" | "error event" => {
                assert!(last.is_ok(), "{name}");
                assert_eq!(events.len(), 1, "{name}");
            }
            _ => assert!(matches!(last, Err(Error::BadEvent(_))), "{name}"),
        }
        let reads = log.borrow().reads;
        assert!(
            matches!(warm.create(body("again")), Err(Error::Transport(_))),
            "{name}"
        );
        assert_eq!(log.borrow().handshakes.len(), 1, "{name}");
        assert_eq!(log.borrow().sent.len(), 1, "{name}");
        assert_eq!(log.borrow().reads, reads, "{name}");
    }
}

#[test]
fn an_abandoned_or_rejected_turn_cannot_lend_frames_to_the_next() {
    let (mut warm, log) = open([CREATED, DONE].map(Step::Text));
    assert!(warm.create(body("first")).expect("send").next().is_some());
    assert!(warm.create(body("second")).is_err());
    assert_eq!((log.borrow().sent.len(), log.borrow().reads), (1, 1));

    let background = body("first").with_raw("background", Json::Bool(true));
    let invalid = CreateResponse::builder().with_raw("input", Json::Bool(true));
    for rejected in [background, invalid] {
        let (mut warm, log) = open([CREATED, DONE].map(Step::Text));
        assert!(matches!(
            warm.create(rejected),
            Err(Error::Invalid(_) | Error::Schema(_))
        ));
        assert!(warm.create(body("second")).is_err());
        assert_eq!((log.borrow().sent.len(), log.borrow().reads), (0, 0));
    }
}
