#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "Fixture subprocess returns a port and captures only fake request data"
)]
use responses_foundation::Foundation;
use responses_sdk::{
    Client, ClientKind, Error, Payload, StreamKind,
    types::{CreateResponse, ResponsesClientEventResponseCreate},
};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    time::Duration,
};
struct Peer(Child);
impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
#[ignore = "opens an ephemeral loopback HTTP and WebSocket fixture"]
fn network() {
    let mut peer = Peer(
        Command::new("python3")
            .args(["-IB", "tests/loopback.py"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    BufReader::new(peer.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let port = line.trim().parse::<u16>().expect("fixture did not bind");
    let adapter = Foundation {
        timeout: Duration::from_secs(8),
        max_message_bytes: 8192,
    };
    let mut c = Client::new(
        adapter.pooled(),
        &format!("http://127.0.0.1:{port}/v1"),
        vec![("Authorization".into(), "Bearer local-only".into())],
        8192,
    );
    let reply = c
        .create(CreateResponse::builder().with_input("hello"))
        .unwrap();
    assert_eq!(reply.meta.request_id(), Some("req_local"));
    let Payload::Json(value) = reply.body else {
        panic!()
    };
    assert_eq!(value.id().unwrap().as_str(), Some("r"));
    let port = responses_sdk::rt::header(&reply.meta.headers, "x-client-port").unwrap();
    let Err(Error::Http { meta, .. }) = c.cancel("retry") else {
        panic!()
    };
    assert_eq!(meta.status, 429);
    assert_eq!(
        responses_sdk::rt::header(&meta.headers, "x-client-port"),
        Some(port)
    );
    assert!(matches!(c.cancel("redirect"),Err(Error::Http{meta,..}) if meta.status==307));
    let Payload::Stream(mut events) = c
        .create(
            CreateResponse::builder()
                .with_input("hello")
                .with_stream(true),
        )
        .unwrap()
        .body
    else {
        panic!()
    };
    assert_eq!(
        events.next().unwrap().unwrap().stream_kind(),
        StreamKind::ResponseOutputTextDelta
    );
    c.cancel("release").unwrap();
    assert_eq!(
        events.next().unwrap().unwrap().stream_kind(),
        StreamKind::ResponseCompleted
    );
    assert!(events.next().is_none());
    let mut writer = c.connect_shared().unwrap();
    let mut reader = writer.clone();
    let send = |writer: &mut responses_sdk::Socket<responses_foundation::WebSocket>, lane: &str| {
        writer
            .send(
                ClientKind::ResponseCreate,
                ResponsesClientEventResponseCreate::builder()
                    .with_input("hello")
                    .with_stream_id(lane),
            )
            .unwrap();
    };
    send(&mut writer, "a");
    let created = reader.receive().unwrap().unwrap();
    assert_eq!(
        (created.tag(), created.stream_id()),
        ("response.created", Some("a"))
    );
    let (tx, rx) = std::sync::mpsc::sync_channel(0);
    let read = std::thread::spawn(move || {
        tx.send(()).unwrap();
        for id in ["b", "a"] {
            let event = reader.receive().unwrap().unwrap();
            assert_eq!(
                (event.tag(), event.stream_id()),
                ("response.completed", Some(id))
            );
        }
    });
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    send(&mut writer, "b");
    read.join().unwrap();
    send(&mut writer, "done");
    assert!(writer.receive().unwrap().is_none());
    assert_eq!(
        writer.connection().peer_close(),
        Some((1000, Vec::from(*b"bye")))
    );
    writer.close().unwrap();
    assert!(peer.0.wait().unwrap().success());
}
