//! Offline test builds replace the network entirely. Only the request body
//! crosses the fixture pipe, with the normal SDK checking both directions.
use responses_sdk::rt::{Body, Request, Response, Transport, TransportError, TransportErrorKind};
use std::{
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
};

pub struct Peer;
struct Stream(Child);

fn failure(error: &io::Error) -> TransportError {
    TransportError {
        kind: TransportErrorKind::Io,
        message: error.to_string(),
    }
}

fn check(request: &Request) {
    assert!(
        request
            .headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("authorization")
                && value == "Bearer fixture-access"),
        "missing fixture grant"
    );
}
impl Transport for Peer {
    fn send(&mut self, request: Request) -> Result<Response, TransportError> {
        check(&request);
        let stream = open(request.body.as_deref().expect("POST"))?;
        Ok(Response {
            status: 200,
            headers: vec![("x-request-id".into(), "req_fixture".into())],
            body: Box::new(stream),
        })
    }
}

impl Body for Stream {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, TransportError> {
        self.0
            .stdout
            .as_mut()
            .expect("piped")
            .read(buf)
            .map_err(|e| failure(&e))
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

use responses_sdk::{Connect, Duplex, Frame};
use std::io::{BufRead, BufReader};

struct Socket(
    Option<io::Lines<BufReader<std::process::ChildStdout>>>,
    Option<Stream>,
);

impl Connect for Peer {
    fn connect(&mut self, request: Request) -> Result<Box<dyn Duplex>, TransportError> {
        check(&request);
        Ok(Box::new(Socket(None, None)))
    }
}

impl Duplex for Socket {
    fn send(&mut self, frame: Frame) -> Result<(), TransportError> {
        let Frame::Text(text) = frame else {
            panic!("expected JSON")
        };
        let mut child = open(text.as_bytes())?;
        self.0 = Some(BufReader::new(child.0.stdout.take().expect("piped")).lines());
        self.1 = Some(child);
        Ok(())
    }

    fn receive(&mut self) -> Result<Option<Frame>, TransportError> {
        for line in self.0.as_mut().expect("sent") {
            if let Some(json) = line.map_err(|e| failure(&e))?.strip_prefix("data: ") {
                return Ok(Some(Frame::Text(json.into())));
            }
        }
        Ok(None)
    }

    fn close(&mut self) -> Result<(), TransportError> {
        self.1.take();
        Ok(())
    }
}

fn open(body: &[u8]) -> Result<Stream, TransportError> {
    let peer = std::env::var_os("TOUCHSTONE_RESPONSES_FIXTURE")
        .ok_or_else(|| failure(&io::Error::other("missing offline fixture")))?;
    let mut stream = Stream(
        Command::new(peer)
            .env_remove("OPENAI_API_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| failure(&e))?,
    );
    stream
        .0
        .stdin
        .take()
        .expect("piped")
        .write_all(body)
        .map_err(|e| failure(&e))?;
    Ok(stream)
}
