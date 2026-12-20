#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Wire fixtures capture owned messages to compare them after calls"
)]
use responses_sdk::Error;
use responses_sdk::{types::*, *};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Http {
    sent: Vec<Request>,
    reply: Option<rt::Response>,
}
impl Transport for Http {
    fn send(&mut self, r: Request) -> Result<rt::Response, rt::TransportError> {
        self.sent.push(r);
        Ok(self
            .reply
            .take()
            .unwrap_or_else(|| response(200, "application/json", "{}")))
    }
}
fn response(status: u16, ct: &str, data: &str) -> rt::Response {
    rt::Response {
        status,
        headers: vec![
            ("X-Request-ID".into(), "req_1".into()),
            ("Content-Type".into(), ct.into()),
        ],
        body: rt::bytes_body(data.as_bytes().to_owned()),
    }
}
fn client() -> Client<Http> {
    Client::new(Http::default(), "https://example.test/v1/", vec![], 4096)
}
#[test]
fn create_order_null_unknown_usage_and_output() {
    let mut c = client();
    c.transport.reply = Some(response(
        201,
        "application/json",
        r#"{"id":"r","usage":{"input_tokens_details":{"cached_tokens":18}},"output":[{"type":"message","content":[{"type":"output_text","text":"hello"},{"type":"refusal","text":"skip"},{"type":"output_text","text":" 世界"}]}],"next":12345678901234567890123}"#,
    ));
    let reply = c
        .create(
            CreateResponse::builder()
                .with_model("model")
                .with_input(vec![
                    EasyInputMessage::builder()
                        .with_role("developer")
                        .with_content("one"),
                    EasyInputMessage::builder()
                        .with_role("user")
                        .with_content("two"),
                ])
                .with_previous_response_id(Null)
                .with_stream(false)
                .with_max_output_tokens(30),
        )
        .unwrap();
    let req = &c.transport.sent[0];
    assert_eq!(req.method, "POST");
    assert_eq!(req.url, "https://example.test/v1/responses");
    assert_eq!(req.body.as_deref().unwrap(),br#"{"model":"model","input":[{"role":"developer","content":"one"},{"role":"user","content":"two"}],"previous_response_id":null,"stream":false,"max_output_tokens":30}"#);
    assert_eq!(reply.meta.request_id(), Some("req_1"));
    let Payload::Json(value) = reply.body else {
        panic!()
    };
    assert_eq!(value.id().unwrap().as_str(), Some("r"));
    assert_eq!(value.collect_output_text(), "hello 世界");
    assert_eq!(
        value.as_json().get("next").unwrap().to_text(),
        "12345678901234567890123"
    );
    assert_eq!(
        value
            .usage()
            .unwrap()
            .get("input_tokens_details")
            .unwrap()
            .get("cached_tokens")
            .unwrap()
            .to_text(),
        "18"
    );
}
#[test]
fn all_other_operations_path_and_query() {
    let mut c = client();
    c.retrieve(
        "a/b?#",
        RetrieveQuery {
            include: Some(vec![
                "file_search_call.results".into(),
                "reasoning.encrypted_content".into(),
            ]),
            stream: Some(false),
            starting_after: Some(3),
            ..Default::default()
        },
    )
    .unwrap();
    c.delete("r").unwrap();
    c.cancel("r").unwrap();
    c.list_input_items(
        "r",
        ListInputItemsQuery {
            after: Some("x+y &".into()),
            ..Default::default()
        },
    )
    .unwrap();
    c.compact(CompactResponseMethodPublicBody::builder().with_model("m"))
        .unwrap();
    c.input_tokens(TokenCountsBody::builder().with_input("hello"))
        .unwrap();
    let betas = &["responses_multi_agent=v1"];
    c.beta_create(betas, BetaCreateResponse::builder().with_model("m"))
        .unwrap();
    c.beta_delete("r", betas).unwrap();
    c.beta_retrieve(
        "r",
        betas,
        BetaRetrieveQuery {
            stream: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    c.beta_list_input_items("r", betas, Default::default())
        .unwrap();
    c.beta_cancel("r", betas).unwrap();
    c.beta_compact(
        betas,
        BetaCompactResponseMethodPublicBody::builder().with_model("m"),
    )
    .unwrap();
    c.beta_input_tokens(betas, BetaTokenCountsBody::builder())
        .unwrap();
    let reqs = &c.transport.sent;
    let paths: Vec<_> = reqs
        .iter()
        .map(|r| {
            format!(
                "{} {}",
                r.method,
                r.url
                    .strip_prefix("https://example.test/v1/responses")
                    .unwrap()
            )
        })
        .collect();
    assert_eq!(
        paths,
        [
            "GET /a%2Fb%3F%23?include%5B%5D=file_search_call.results&include%5B%5D=reasoning.encrypted_content&stream=false&starting_after=3",
            "DELETE /r",
            "POST /r/cancel",
            "GET /r/input_items?after=x%2By%20%26",
            "POST /compact",
            "POST /input_tokens",
            "POST ?beta=true",
            "DELETE /r?beta=true",
            "GET /r?beta=true&stream=true",
            "GET /r/input_items?beta=true",
            "POST /r/cancel?beta=true",
            "POST /compact?beta=true",
            "POST /input_tokens?beta=true"
        ]
    );
    for req in &reqs[6..] {
        assert_eq!(rt::header(&req.headers, "OpenAI-Beta"), Some(betas[0]));
    }
}
#[test]
fn failure_retains_bytes_and_never_retries() {
    let mut c = client();
    assert!(matches!(
        c.compact(CompactResponseMethodPublicBody::builder()),
        Err(Error::Missing("model"))
    ));
    assert!(c.delete("..").is_err());
    assert!(c.beta_cancel("r", &["bad\r\n"]).is_err());
    assert!(
        c.create(Json::parse(br#"{"stream":true,"stream":false}"#).unwrap())
            .is_err()
    );
    assert!(c.transport.sent.is_empty());
    c.transport.reply = Some(response(429, "text/plain", "back off"));
    let Err(Error::Http { meta, body }) = c.cancel("r") else {
        panic!()
    };
    assert_eq!(meta.status, 429);
    assert_eq!(meta.request_id(), Some("req_1"));
    assert_eq!(body, b"back off");
    assert_eq!(c.transport.sent.len(), 1);
    c.transport.reply = Some(response(200, "application/json", "invalid"));
    assert!(matches!(c.cancel("r"), Err(Error::InvalidBody { .. })));
    c.transport.reply = Some(response(200, "application/json", &"x".repeat(4097)));
    assert!(matches!(
        c.cancel("r"),
        Err(Error::Read { meta, error: rt::TransportError {
            kind: rt::TransportErrorKind::TooLarge,
            ..
        }}) if meta.status==200 && meta.request_id()==Some("req_1")
    ));
}
struct Bytewise(std::io::Cursor<Vec<u8>>);
impl rt::Body for Bytewise {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, rt::TransportError> {
        rt::Body::read(&mut self.0, &mut buf[..1])
    }
}
fn events(text: &str) -> Events {
    let mut c = client();
    let mut resp = response(200, "text/event-stream; charset=utf-8", "");
    resp.body = Box::new(Bytewise(std::io::Cursor::new(text.as_bytes().to_vec())));
    c.transport.reply = Some(resp);
    let Payload::Stream(stream) = c
        .create(CreateResponse::builder().with_stream(true))
        .unwrap()
        .body
    else {
        panic!()
    };
    stream
}
#[test]
fn byte_fragments_unknown_tags_and_terminals() {
    let mut stream = events(
        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"🫶\"}\r\n\r\ndata: {\"type\":\"future\"}\n\ndata: {\"type\":\"response.completed\"}\n\n",
    );
    let first = stream.next().unwrap().unwrap();
    assert_eq!(first.stream_kind(), StreamKind::ResponseOutputTextDelta);
    assert_eq!(first.raw.get("delta").unwrap().as_str(), Some("🫶"));
    let second = stream.next().unwrap().unwrap();
    assert_eq!(second.stream_kind(), StreamKind::Unknown);
    assert_eq!(second.tag(), "future");
    assert_eq!(
        stream.next().unwrap().unwrap().stream_kind(),
        StreamKind::ResponseCompleted
    );
    assert!(stream.next().is_none());
    for tag in ["response.failed", "response.incomplete", "error"] {
        let mut e = events(&format!("data: {{\"type\":\"{tag}\"}}\n\n"));
        assert_eq!(e.next().unwrap().unwrap().tag(), tag);
        assert!(e.next().is_none());
    }
}
#[test]
fn interrupted_or_malformed_stream_is_never_completed() {
    for data in [
        "",
        "data: [DONE]\n\n",
        "data: {\"type\":\"response.completed\"}\n",
    ] {
        let mut e = events(data);
        assert!(matches!(e.next(), Some(Err(Error::Interrupted))));
        assert!(e.next().is_none());
    }
    assert!(matches!(
        events("data: !\n\n").next(),
        Some(Err(Error::BadEvent(_)))
    ));
    assert!(matches!(
        events(&"x".repeat(5000)).next(),
        Some(Err(Error::Sse(rt::SseError::TooLarge)))
    ));
}
#[derive(Default, Clone)]
struct Ws {
    sent: Rc<RefCell<Vec<Frame>>>,
    incoming: Option<Frame>,
}
impl Connect for Ws {
    fn connect(&mut self, r: Request) -> Result<Box<dyn Duplex>, rt::TransportError> {
        assert_eq!(r.url, "wss://example.test/v1/responses");
        Ok(Box::new(self.clone()))
    }
}
impl Duplex for Ws {
    fn send(&mut self, f: Frame) -> Result<(), rt::TransportError> {
        self.sent.borrow_mut().push(f);
        Ok(())
    }
    fn receive(&mut self) -> Result<Option<Frame>, rt::TransportError> {
        Ok(self.incoming.take())
    }
    fn close(&mut self) -> Result<(), rt::TransportError> {
        Ok(())
    }
}
#[test]
fn socket_omits_http_fields_and_does_not_replay_after_close() {
    let peer = Ws {
        incoming: Some(Frame::Text(
            r#"{"type":"response.created","stream_id":"lane"}"#.into(),
        )),
        ..Default::default()
    };
    let mut c = Client::new(peer, "https://example.test/v1", vec![], 4096);
    let mut socket = c.connect().unwrap();
    for forbidden in ["stream", "background"] {
        assert!(
            socket
                .send(
                    ClientKind::ResponseCreate,
                    CreateResponse::builder().with_raw(forbidden, Json::Bool(false))
                )
                .is_err()
        );
    }
    socket
        .send(
            ClientKind::ResponseCreate,
            ResponsesClientEventResponseCreate::builder()
                .with_stream_id("lane")
                .with_input("hi"),
        )
        .unwrap();
    let event = socket.receive().unwrap().unwrap();
    assert_eq!(event.stream_id(), Some("lane"));
    assert_eq!(event.server_kind(), ServerKind::ResponseCreated);
    assert!(socket.receive().unwrap().is_none());
    socket.close().unwrap();
    assert_eq!(
        c.transport.sent.borrow().as_slice(),
        [Frame::Text(
            r#"{"stream_id":"lane","input":"hi","type":"response.create"}"#.into()
        )]
    );
}

#[test]
fn socket_error_envelopes_share_a_tag_but_keep_their_shape() {
    for (index,payload) in [
    r#"{"type":"error","error":{"message":"bad lane"},"stream_id":"lane"}"#,
    r#"{"type":"error","code":null,"param":null,"sequence_number":2,"message":"stopped","stream_id":"lane"}"#,
    r#"{"type":"error","future":"data","stream_id":"lane"}"#,
 ].into_iter().enumerate(){
    let peer=Ws{incoming:Some(Frame::Text(payload.into())),..Default::default()};
    let mut c=Client::new(peer,"https://example.test/v1",vec![],4096);
    let event=c.connect().unwrap().receive().unwrap().unwrap();
    assert_eq!(event.raw.to_text(),payload);
    assert_eq!(event.stream_id(),Some("lane"));
    assert!(matches!((index,event.socket_error().unwrap()),(0,SocketError::Protocol(_))|(1,SocketError::Streaming(_))|(2,SocketError::Unrecognized(_))));
 }
}
#[test]
fn ambiguous_terminal_is_rejected() {
    let mut e = events("data: {\"type\":\"response.completed\",\"type\":\"response.failed\"}\n\n");
    assert!(matches!(e.next(), Some(Err(Error::BadEvent(_)))));
}

#[test]
fn malformed_inputs_never_reach_transport() {
    let mut c = client();
    for raw in [
        r#"{"input":[{"role":"user"}]}"#,
        r#"{"input":true}"#,
        r#"{"max_output_tokens":15}"#,
        r#"{"input":{"role":"user","content":"oops"}}"#,
        r#"{"temperature":2.00000000000000000000001}"#,
    ] {
        assert!(
            c.create(Json::parse(raw.as_bytes()).unwrap()).is_err(),
            "accepted {raw}"
        );
    }
    assert!(c.transport.sent.is_empty());
}

// Both EasyInputMessage and InputMessage match this real content form.
// A caller mirroring the SDK must be able to send it despite OpenAPI oneOf.
#[test]
fn structured_text_is_not_silently_narrowed_by_an_overlapping_union() {
    let mut c = client();
    let value = CreateResponse::builder()
        .with_input(vec![
            EasyInputMessage::builder()
                .with_role("user")
                .with_content(vec![
                    InputTextContent::builder()
                        .with_type("input_text")
                        .with_text("hello"),
                ]),
        ])
        .build();
    let item = value.input().unwrap().as_array().unwrap()[0].clone();
    assert_eq!(InputItem::view(item).validate().unwrap_err().rule, "oneOf");
    value.validate().unwrap();
    c.create(value).unwrap();
    assert_eq!(c.transport.sent.len(), 1);
}

#[test]
fn query_header_and_socket_rules_apply_before_sending() {
    let mut c = client();
    assert!(matches!(
        c.list_input_items(
            "r",
            ListInputItemsQuery {
                order: Some("wrong".into()),
                ..Default::default()
            }
        ),
        Err(Error::Schema(_))
    ));
    assert!(matches!(
        c.retrieve(
            "r",
            RetrieveQuery {
                include: Some(vec!["wrong".into()]),
                ..Default::default()
            }
        ),
        Err(Error::Schema(_))
    ));
    assert!(matches!(
        c.beta_cancel("r", &["made_up"]),
        Err(Error::Schema(_))
    ));
    assert!(c.transport.sent.is_empty());

    let mut c = Client::new(Ws::default(), "https://example.test/v1", vec![], 4096);
    let mut socket = c.connect().unwrap();
    assert!(matches!(
        socket.send(
            ClientKind::ResponseCreate,
            ResponsesClientEventResponseCreate::builder().with_stream_id("bad lane")
        ),
        Err(Error::Schema(_))
    ));
    assert!(matches!(
        socket.send(ClientKind::ResponseSteer, ResponseSteerEvent::builder()),
        Err(Error::Schema(_))
    ));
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
    assert_eq!(c.transport.sent.borrow().as_slice(),[Frame::Text(r#"{"response_id":"r","input":[{"role":"user","content":"hi"}],"type":"response.inject"}"#.into())]);
}

#[test]
fn conditional_constraints_and_decimal_boundaries() {
    let video = VideoReadCallItemParam::builder()
        .with_id("r")
        .with_call_id("call")
        .with_type("video_read_call")
        .with_execution("server")
        .with_status("completed")
        .with_start_seconds(0)
        .with_end_seconds(1)
        .with_modalities(vec!["frames"]);
    assert_eq!(
        video.clone().build().validate().unwrap_err().pointer,
        "/file_id"
    );
    let video = video.with_file_id("file_1");
    assert_eq!(
        video.clone().build().validate().unwrap_err().pointer,
        "/frames"
    );
    let video = video.with_frames(VideoFrameOptionsParam::builder().with_fps(1));
    video.clone().build().validate().unwrap();
    for (bad, path) in [
        (video.clone().with_execution("client"), "/video_id"),
        (
            video.clone().with_modalities(vec!["frames", "frames"]),
            "/modalities",
        ),
        (video.with_end_seconds(0), "/end_seconds"),
    ] {
        assert_eq!(bad.build().validate().unwrap_err().pointer, path);
    }
    for (num, ok) in [
        ("2", true),
        ("20e-1", true),
        ("2.000000000000001", false),
        ("-1e-300", false),
        ("-0", true),
        ("1e9999", false),
    ] {
        let r = CreateResponse::builder()
            .with_temperature(Number::parse(num).unwrap())
            .build();
        assert_eq!(r.validate().is_ok(), ok, "{num}");
    }
}

#[test]
fn binary_frame_cannot_complete_a_response() {
    let binary = br#"{"type":"response.completed"}"#;
    let peer = Ws {
        incoming: Some(Frame::Binary(binary.to_vec())),
        ..Default::default()
    };
    let mut c = Client::new(peer, "https://example.test/v1", vec![], 4096);
    assert!(matches!(c.connect().unwrap().receive(),Err(Error::BadEvent(bytes)) if bytes==binary));
}

#[test]
fn ambiguous_socket_routing_never_selects_a_lane() {
    for raw in [
        r#"{"type":"response.completed","stream_id":"a","stream_id":"b"}"#,
        r#"{"type":"response.completed","stream_id":false}"#,
        r#"{"type":"response.completed","stream_id":null}"#,
    ] {
        let peer = Ws {
            incoming: Some(Frame::Text(raw.to_owned())),
            ..Default::default()
        };
        let mut c = Client::new(peer, "https://example.test/v1", vec![], 4096);
        assert!(
            matches!(c.connect().unwrap().receive(), Err(Error::BadEvent(bytes)) if bytes == raw.as_bytes())
        );
    }
}

#[test]
fn one_handshake_allows_a_blocked_reader_and_reversed_completions() {
    use std::sync::{
        Arc, Mutex,
        mpsc::{Receiver, SyncSender, sync_channel},
    };
    use std::time::Duration;
    #[derive(Clone)]
    struct LanePeer {
        frames: SyncSender<Frame>,
        incoming: Arc<Mutex<Receiver<Frame>>>,
        ready: SyncSender<()>,
    }
    impl ConnectShared for LanePeer {
        type Connection = Self;
        fn connect_shared(&mut self, request: Request) -> Result<Self, rt::TransportError> {
            assert_eq!(request.method, "GET");
            assert_eq!(request.url, "wss://example.test/v1/responses");
            assert_eq!(rt::header(&request.headers, "Authorization"), Some("dummy"));
            Ok(self.clone())
        }
    }
    impl Duplex for LanePeer {
        fn send(&mut self, frame: Frame) -> Result<(), rt::TransportError> {
            let Frame::Text(message) = frame else {
                panic!()
            };
            let body = Json::parse(message.as_bytes()).unwrap();
            assert_eq!(body.get("type").unwrap().as_str(), Some("response.create"));
            match body.get("stream_id").unwrap().as_str().unwrap() {
                "a" => self
                    .frames
                    .try_send(Frame::Text(
                        r#"{"type":"response.created","stream_id":"a"}"#.into(),
                    ))
                    .unwrap(),
                "b" => {
                    for id in ["b", "a"] {
                        self.frames
                            .try_send(Frame::Text(format!(
                                r#"{{"type":"response.completed","stream_id":"{id}"}}"#
                            )))
                            .unwrap();
                    }
                }
                _ => panic!(),
            }
            Ok(())
        }
        fn receive(&mut self) -> Result<Option<Frame>, rt::TransportError> {
            self.ready.try_send(()).unwrap();
            Ok(Some(
                self.incoming
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(2))
                    .unwrap(),
            ))
        }
        fn close(&mut self) -> Result<(), rt::TransportError> {
            Ok(())
        }
    }
    let (frames, incoming) = sync_channel(2);
    let (ready, waiting) = sync_channel(3);
    let peer = LanePeer {
        frames,
        incoming: Arc::new(Mutex::new(incoming)),
        ready,
    };
    let mut client = Client::new(
        peer,
        "https://example.test/v1",
        vec![("Authorization".into(), "dummy".into())],
        4096,
    );
    let mut writer = client.connect_shared().unwrap();
    let mut reader = writer.clone();
    let read = std::thread::spawn(move || {
        for (lane, tag) in [
            ("a", "response.created"),
            ("b", "response.completed"),
            ("a", "response.completed"),
        ] {
            let e = reader.receive().unwrap().unwrap();
            assert_eq!((e.stream_id(), e.tag()), (Some(lane), tag));
        }
    });
    for id in ["a", "b"] {
        waiting.recv_timeout(Duration::from_secs(2)).unwrap();
        writer
            .send(
                ClientKind::ResponseCreate,
                ResponsesClientEventResponseCreate::builder()
                    .with_stream_id(id)
                    .with_input("hello"),
            )
            .unwrap();
    }
    read.join().unwrap();
}
