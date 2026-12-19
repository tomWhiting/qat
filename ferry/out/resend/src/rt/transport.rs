//! The seam between generated code and whatever moves bytes.
//!
//! Generated methods build a [`Request`] and interpret a [`Response`]. They
//! never open a connection: HTTP, TLS, proxies, timeouts and retries belong to
//! the [`Transport`] the caller supplies, and duplex protocols such as
//! WebSocket to a [`Connect`] implementation.

use std::fmt;

/// Header fields in order. Names repeat when a field has several values.
pub type Headers = Vec<(String, String)>;

/// A request ready to send. Header order is the order of generation.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

/// A response body read in pieces, so a stream need not be held whole.
pub trait Body {
    /// Fills `buf` from the body. `Ok(0)` means the body has ended.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, TransportError>;
}

impl Body for std::io::Cursor<Vec<u8>> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, TransportError> {
        std::io::Read::read(self, buf).map_err(|error| TransportError {
            kind: TransportErrorKind::Io,
            message: error.to_string(),
        })
    }
}

/// A body already held in memory.
pub fn bytes_body(bytes: Vec<u8>) -> Box<dyn Body> {
    Box::new(std::io::Cursor::new(bytes))
}

pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Box<dyn Body>,
}

impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .finish_non_exhaustive()
    }
}

impl Response {
    /// The first header with this name, compared without regard to ASCII case.
    pub fn header(&self, name: &str) -> Option<&str> {
        header(&self.headers, name)
    }

    /// Reads the whole body. More than `limit` bytes is an error of kind
    /// [`TransportErrorKind::TooLarge`]; at most one read past the limit is held.
    pub fn read_all(mut self, limit: usize) -> Result<(u16, Headers, Vec<u8>), TransportError> {
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let read = self.body.read(&mut chunk)?;
            if read == 0 {
                return Ok((self.status, self.headers, bytes));
            }
            if read > chunk.len() {
                return Err(TransportError {
                    kind: TransportErrorKind::Other,
                    message: "body reported more bytes than the buffer holds".to_owned(),
                });
            }
            if bytes.len() + read > limit {
                return Err(TransportError {
                    kind: TransportErrorKind::TooLarge,
                    message: format!("response body exceeds {limit} bytes"),
                });
            }
            bytes.extend_from_slice(&chunk[..read]);
        }
    }
}

/// The first header with this name, compared without regard to ASCII case.
pub fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(candidate, _)| candidate.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Sends one request and returns its response. Supplied by the caller.
pub trait Transport {
    fn send(&mut self, request: Request) -> Result<Response, TransportError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportError {
    pub kind: TransportErrorKind,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportErrorKind {
    Connect,
    Timeout,
    Io,
    TooLarge,
    Other,
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind {
            TransportErrorKind::Connect => "connect",
            TransportErrorKind::Timeout => "timeout",
            TransportErrorKind::Io => "io",
            TransportErrorKind::TooLarge => "too large",
            TransportErrorKind::Other => "other",
        };
        write!(f, "transport error ({kind}): {}", self.message)
    }
}

impl std::error::Error for TransportError {}

/// One message on a duplex connection.
#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    Text(String),
    Binary(Vec<u8>),
}

/// An open duplex connection, shaped like a WebSocket.
pub trait Duplex {
    fn send(&mut self, frame: Frame) -> Result<(), TransportError>;
    /// The next frame, or `None` once the peer has closed.
    fn receive(&mut self) -> Result<Option<Frame>, TransportError>;
    fn close(&mut self) -> Result<(), TransportError>;
}

/// Opens a duplex connection from a handshake request. Supplied by the caller.
pub trait Connect {
    fn connect(&mut self, request: Request) -> Result<Box<dyn Duplex>, TransportError>;
}
