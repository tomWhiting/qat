//! Same scenarios through two real clients, substituting only the wire.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Hold both SDK transcripts and compare each serialized operation"
)]
use responses_sdk::{
    types::{
        BetaCompactResponseMethodPublicBody, BetaCreateResponse, BetaEasyInputMessage,
        BetaResponseInjectEvent, BetaTokenCountsBody, CompactResponseMethodPublicBody,
        CreateResponse, ResponsesClientEventResponseCreate, TokenCountsBody,
    },
    *,
};
use std::{collections::VecDeque, process::Command};
fn field<'a>(o: &'a Json, k: &str) -> &'a str {
    o.get(k).unwrap().as_str().unwrap()
}
struct Oracle {
    requests: VecDeque<Json>,
    sockets: VecDeque<Json>,
}
impl Transport for Oracle {
    fn send(&mut self, r: Request) -> Result<rt::Response, rt::TransportError> {
        let expected = self.requests.pop_front().expect("unexpected retry");
        assert_eq!(r.method, field(&expected, "method"));
        assert_eq!(r.url, field(&expected, "url"));
        assert_eq!(
            r.body.as_deref(),
            expected.get("body").unwrap().as_str().map(str::as_bytes),
            "body for {}",
            r.url
        );
        for (k, v) in expected.get("headers").unwrap().as_object().unwrap() {
            assert_eq!(rt::header(&r.headers, k), v.as_str(), "{k} for {}", r.url);
        }
        let reply = expected.get("reply").unwrap();
        let status = reply.get("status").unwrap().to_text().parse().unwrap();
        let ct = field(reply, "type");
        let bytes = reply.get("body").and_then(Json::as_str).unwrap_or_default();
        Ok(rt::Response {
            status,
            headers: vec![
                ("Content-Type".into(), ct.into()),
                ("X-Request-ID".into(), "req_1".into()),
            ],
            body: rt::bytes_body(bytes.as_bytes().to_vec()),
        })
    }
}
struct SocketOracle {
    binary: Option<Frame>,
    sent: VecDeque<Json>,
    received: VecDeque<Json>,
}
impl Connect for Oracle {
    fn connect(&mut self, r: Request) -> Result<Box<dyn Duplex>, rt::TransportError> {
        let ws = self.sockets.pop_front().unwrap();
        assert_eq!(r.url, field(&ws, "url"));
        assert_eq!(
            rt::header(&r.headers, "authorization"),
            Some(field(&ws, "authorization"))
        );
        let raw = list(&ws, "raw");
        assert_eq!(raw.len(), 1);
        let bytes = raw[0]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.to_text().parse::<u8>().unwrap())
            .collect();
        Ok(Box::new(SocketOracle {
            binary: Some(Frame::Binary(bytes)),
            sent: list(&ws, "sent"),
            received: list(&ws, "received"),
        }))
    }
}
impl Duplex for SocketOracle {
    fn send(&mut self, frame: Frame) -> Result<(), rt::TransportError> {
        assert_eq!(
            frame,
            Frame::Text(self.sent.pop_front().unwrap().as_str().unwrap().into())
        );
        Ok(())
    }
    fn receive(&mut self) -> Result<Option<Frame>, rt::TransportError> {
        if let Some(binary) = self.binary.take() {
            return Ok(Some(binary));
        }
        Ok(self.received.pop_front().map(|v| Frame::Text(v.to_text())))
    }
    fn close(&mut self) -> Result<(), rt::TransportError> {
        assert!(self.sent.is_empty() && self.received.is_empty());
        Ok(())
    }
}
fn list(o: &Json, k: &str) -> VecDeque<Json> {
    o.get(k).unwrap().as_array().unwrap().to_vec().into()
}
#[test]
#[ignore = "sh reference.sh first, requires Node and the two pinned archives"]
fn compare_pinned_clients() {
    assert!(
        Command::new("sh")
            .args(["reference.sh", "--offline"])
            .status()
            .unwrap()
            .success()
    );
    let output = Command::new("node")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .args([
            "--permission",
            "--allow-fs-read=./.inputs",
            "--allow-fs-read=./tests",
            "tests/reference.cjs",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reference = Json::parse(&output.stdout).unwrap();
    let oracle = Oracle {
        requests: list(&reference, "requests"),
        sockets: list(&reference, "sockets"),
    };
    let mut client = Client::new(
        oracle,
        "https://example.test/v1",
        vec![("Authorization".into(), "Bearer fixture".into())],
        65536,
    );
    let id = "a/b?#@:+!$&'()*;,=ä";
    let include = Some(vec![
        "file_search_call.results".into(),
        "reasoning.encrypted_content".into(),
    ]);
    let betas = &["responses_multi_agent=v1"];
    let mut outputs = list(&reference, "results");
    macro_rules! check {
        ($call:expr) => {{
            let Payload::Json(obj) = $call.body else {
                panic!()
            };
            let expected = outputs.pop_front().unwrap();
            for (k, v) in expected.as_object().unwrap() {
                assert_eq!(obj.as_json().get(k), Some(v), "response field {k}");
            }
            obj
        }};
    }
    let got = check!(
        client
            .create(
                CreateResponse::builder()
                    .with_model("m")
                    .with_input("hello")
                    .with_store(false),
            )
            .unwrap()
    );
    assert_eq!(got.collect_output_text(), field(&reference, "text"));
    assert_eq!(got.usage(), reference.get("usage"));
    check!(
        client
            .retrieve(
                id,
                RetrieveQuery {
                    include: include.clone(),
                    stream: Some(false),
                    starting_after: Some(3),
                    include_obfuscation: Some(false),
                },
            )
            .unwrap()
    );
    check!(client.delete("r").unwrap());
    check!(client.cancel("r").unwrap());
    check!(
        client
            .list_input_items(
                "r",
                ListInputItemsQuery {
                    include: include.clone(),
                    limit: Some(2),
                    order: Some("asc".into()),
                    after: Some("x+y &".into()),
                },
            )
            .unwrap()
    );
    check!(
        client
            .input_tokens(TokenCountsBody::builder().with_input("hi"))
            .unwrap()
    );
    check!(
        client
            .compact(CompactResponseMethodPublicBody::builder().with_model("m"))
            .unwrap()
    );
    check!(
        client
            .beta_create(
                betas,
                BetaCreateResponse::builder()
                    .with_model("m")
                    .with_input("hello")
                    .with_store(false),
            )
            .unwrap()
    );
    check!(
        client
            .beta_retrieve(
                id,
                betas,
                BetaRetrieveQuery {
                    include: include.clone(),
                    stream: Some(false),
                    starting_after: Some(3),
                    include_obfuscation: Some(false),
                },
            )
            .unwrap()
    );
    check!(client.beta_delete("r", betas).unwrap());
    check!(client.beta_cancel("r", betas).unwrap());
    check!(
        client
            .beta_list_input_items(
                "r",
                betas,
                BetaListInputItemsQuery {
                    include,
                    limit: Some(2),
                    order: Some("asc".into()),
                    after: Some("x+y &".into()),
                },
            )
            .unwrap()
    );
    check!(
        client
            .beta_input_tokens(betas, BetaTokenCountsBody::builder().with_input("hi"))
            .unwrap()
    );
    check!(
        client
            .beta_compact(
                betas,
                BetaCompactResponseMethodPublicBody::builder().with_model("m"),
            )
            .unwrap()
    );
    assert!(outputs.is_empty());
    let Payload::Stream(events) = client
        .create(
            CreateResponse::builder()
                .with_model("m")
                .with_input("stream")
                .with_stream(true),
        )
        .unwrap()
        .body
    else {
        panic!()
    };
    assert_eq!(
        events
            .map(|item| item.unwrap().raw)
            .collect::<VecDeque<_>>(),
        list(&reference, "events")
    );
    let Error::Http { meta, body } = client.cancel("failed").unwrap_err() else {
        panic!()
    };
    let err = reference.get("error").unwrap();
    assert_eq!(
        meta.status.to_string(),
        err.get("status").unwrap().to_text()
    );
    assert_eq!(meta.request_id(), Some(field(err, "requestID")));
    assert_eq!(Json::parse(&body).unwrap().get("error"), err.get("body"));
    for case in list(&reference, "statuses") {
        let result = client.delete("r").unwrap();
        assert_eq!(
            result.meta.status.to_string(),
            case.get("status").unwrap().to_text()
        );
        assert_eq!(
            matches!(result.body, Payload::Empty),
            case.get("empty").unwrap().as_bool().unwrap()
        );
    }
    for beta in [false, true] {
        let mut socket = client.connect().unwrap();
        let body = ResponsesClientEventResponseCreate::builder()
            .with_model("m")
            .with_input("hello")
            .with_stream_id("a");
        if beta {
            socket
                .send_beta(BetaClientKind::ResponseCreate, body)
                .unwrap();
            socket
                .send_beta(
                    BetaClientKind::ResponseInject,
                    BetaResponseInjectEvent::builder()
                        .with_response_id("r")
                        .with_input(vec![
                            BetaEasyInputMessage::builder()
                                .with_role("user")
                                .with_content("hi"),
                        ]),
                )
                .unwrap();
        } else {
            socket.send(ClientKind::ResponseCreate, body).unwrap();
        }
        for (tag, payload) in [
            (
                "response.steer",
                r#"{"previous_response_id":"r","input":"more"}"#,
            ),
            (
                "content_part_buffer.create",
                r#"{"buffer_id":"b","content":{"type":"input_audio","format":{"type":"audio/wav"}}}"#,
            ),
            (
                "content_part_buffer.append",
                r#"{"buffer_id":"b","data":"AA=="}"#,
            ),
            ("content_part_buffer.delete", r#"{"buffer_id":"b"}"#),
        ] {
            let data = Json::parse(payload.as_bytes()).unwrap();
            if beta {
                socket.send_beta(BetaClientKind::parse(tag), data).unwrap();
            } else {
                socket.send(ClientKind::parse(tag), data).unwrap();
            }
        }
        assert!(
            matches!(socket.receive_frame().unwrap(),Some(Frame::Binary(bytes)) if Json::parse(&bytes).unwrap()==list(&reference,"events")[1])
        );
        for event in list(&reference, "events") {
            assert_eq!(socket.receive().unwrap().unwrap().raw, event);
        }
        socket.close().unwrap();
    }
    assert!(client.transport.requests.is_empty() && client.transport.sockets.is_empty());
}
