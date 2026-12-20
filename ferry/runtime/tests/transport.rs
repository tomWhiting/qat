//! The transport seam through the public API, with stand-in implementations.

use ferry_rt::{
    Body, Connect, Duplex, Frame, Headers, Request, Response, Transport, TransportError,
    TransportErrorKind, bytes_body, header,
};

fn response(body: Box<dyn Body>) -> Response {
    Response {
        status: 201,
        headers: vec![
            ("Content-Type".to_owned(), "application/json".to_owned()),
            ("X-Dup".to_owned(), "first".to_owned()),
            ("x-dup".to_owned(), "second".to_owned()),
        ],
        body,
    }
}

/// Yields its bytes a few at a time, then fails if asked.
struct Trickle {
    bytes: Vec<u8>,
    at: usize,
    step: usize,
    fail_at_end: bool,
}

impl Body for Trickle {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, TransportError> {
        let n = self.step.min(buf.len()).min(self.bytes.len() - self.at);
        if n == 0 && self.fail_at_end {
            return Err(TransportError {
                kind: TransportErrorKind::Io,
                message: "reset".to_owned(),
            });
        }
        buf[..n].copy_from_slice(&self.bytes[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

#[test]
fn headers_match_without_regard_to_ascii_case_and_first_wins() {
    let response = response(bytes_body(Vec::new()));
    assert_eq!(response.header("content-type"), Some("application/json"));
    assert_eq!(response.header("X-DUP"), Some("first"));
    assert_eq!(response.header("missing"), None);
    assert_eq!(header(&response.headers, "x-dup"), Some("first"));
    assert_eq!(header(&[], "x-dup"), None);
    assert!(format!("{response:?}").contains("201"));
}

#[test]
fn read_all_collects_a_body_delivered_in_pieces() {
    let bytes: Vec<u8> = (0..20_000u32).map(|i| (i % 251) as u8).collect();
    let body = Trickle {
        bytes: bytes.clone(),
        at: 0,
        step: 7,
        fail_at_end: false,
    };
    let (status, headers, read) = response(Box::new(body))
        .read_all(bytes.len())
        .expect("fits");
    let headers: Headers = headers;
    assert_eq!((status, headers.len()), (201, 3));
    assert_eq!(read, bytes);
    let (_, _, read) = response(bytes_body(bytes.clone()))
        .read_all(usize::MAX)
        .expect("fits");
    assert_eq!(read, bytes);
}

#[test]
fn read_all_holds_the_limit_exactly() {
    let at = response(bytes_body(vec![1; 10_000])).read_all(10_000);
    assert_eq!(at.map(|(_, _, body)| body.len()), Ok(10_000));
    let past = response(bytes_body(vec![1; 10_001])).read_all(10_000);
    assert_eq!(
        past.map_err(|error| error.kind),
        Err(TransportErrorKind::TooLarge)
    );
    let empty = response(bytes_body(Vec::new())).read_all(0);
    assert_eq!(empty.map(|(_, _, body)| body), Ok(Vec::new()));
    let past = response(bytes_body(vec![1]))
        .read_all(0)
        .expect_err("one byte past zero");
    assert_eq!(
        past.to_string(),
        "transport error (too large): response body exceeds 0 bytes"
    );
}

#[test]
fn read_all_reports_a_body_failure() {
    let body = Trickle {
        bytes: vec![1, 2, 3],
        at: 0,
        step: 2,
        fail_at_end: true,
    };
    let error = response(Box::new(body))
        .read_all(100)
        .expect_err("body failed");
    assert_eq!(error.kind, TransportErrorKind::Io);
    assert_eq!(error.to_string(), "transport error (io): reset");
}

/// Echoes the request back as the response body.
struct Echo;

impl Transport for Echo {
    fn send(&mut self, request: Request) -> Result<Response, TransportError> {
        if request.url.is_empty() {
            return Err(TransportError {
                kind: TransportErrorKind::Connect,
                message: "no host".to_owned(),
            });
        }
        Ok(Response {
            status: 200,
            headers: request.headers,
            body: bytes_body(request.body.unwrap_or_default()),
        })
    }
}

#[test]
fn a_transport_is_usable_as_a_trait_object() {
    let mut transport: Box<dyn Transport> = Box::new(Echo);
    let request = Request {
        method: "POST".to_owned(),
        url: "https://example.invalid/v1".to_owned(),
        headers: vec![("a".to_owned(), "b".to_owned())],
        body: Some(b"{}".to_vec()),
    };
    let response = transport.send(request.clone()).expect("sent");
    assert_eq!(response.header("A"), Some("b"));
    assert_eq!(
        response.read_all(16).map(|(_, _, body)| body),
        Ok(b"{}".to_vec())
    );
    let refused = transport.send(Request {
        url: String::new(),
        ..request
    });
    assert_eq!(
        refused.map(|_| ()).map_err(|error| error.kind),
        Err(TransportErrorKind::Connect)
    );
}

/// Returns each sent frame once, then reports the peer closed.
#[derive(Default)]
struct Loop {
    frames: Vec<Frame>,
    closed: bool,
}

impl Duplex for Loop {
    fn send(&mut self, frame: Frame) -> Result<(), TransportError> {
        if self.closed {
            return Err(TransportError {
                kind: TransportErrorKind::Io,
                message: "closed".to_owned(),
            });
        }
        self.frames.push(frame);
        Ok(())
    }

    fn receive(&mut self) -> Result<Option<Frame>, TransportError> {
        Ok((!self.frames.is_empty()).then(|| self.frames.remove(0)))
    }

    fn close(&mut self) -> Result<(), TransportError> {
        self.closed = true;
        Ok(())
    }
}

struct Dial;

impl Connect for Dial {
    fn connect(&mut self, _request: Request) -> Result<Box<dyn Duplex>, TransportError> {
        Ok(Box::new(Loop::default()))
    }
}

#[test]
fn a_duplex_connection_carries_text_and_binary_frames() {
    let request = Request {
        method: "GET".to_owned(),
        url: "wss://example.invalid/stream".to_owned(),
        headers: Vec::new(),
        body: None,
    };
    let mut duplex = Dial.connect(request).expect("connected");
    duplex.send(Frame::Text("hello".to_owned())).expect("sent");
    duplex.send(Frame::Binary(vec![0, 255])).expect("sent");
    assert_eq!(duplex.receive(), Ok(Some(Frame::Text("hello".to_owned()))));
    assert_eq!(duplex.receive(), Ok(Some(Frame::Binary(vec![0, 255]))));
    assert_eq!(duplex.receive(), Ok(None));
    duplex.close().expect("closed");
    let error = duplex.send(Frame::Text(String::new())).expect_err("closed");
    assert_eq!(error.kind, TransportErrorKind::Io);
}

#[test]
fn every_error_kind_has_a_distinct_display() {
    let kinds = [
        (TransportErrorKind::Connect, "connect"),
        (TransportErrorKind::Timeout, "timeout"),
        (TransportErrorKind::Io, "io"),
        (TransportErrorKind::TooLarge, "too large"),
        (TransportErrorKind::Other, "other"),
    ];
    for (kind, name) in kinds {
        let error = TransportError {
            kind,
            message: "m".to_owned(),
        };
        assert_eq!(error.to_string(), format!("transport error ({name}): m"));
    }
}
