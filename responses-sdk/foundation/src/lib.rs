#![doc = include_str!("../README.md")]
//! macOS transport for the Ferry traits. See session.m for the native owner.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Ferry transfers owned header lists, byte buffers, and response handles"
)]
use ferry_rt::{
    Body, Connect, Duplex, Frame, Json, Request, Response, Transport, TransportError as Error,
    TransportErrorKind as Kind,
};
use responses_sdk::ConnectShared;
use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{Arc, Mutex},
    time::Duration,
};
type Result<T> = std::result::Result<T, Error>;

pub struct Foundation {
    /// Per-task timeout including streaming, also bounds each blocking wait.
    pub timeout: Duration,
    /// Limit enforced by URLSession before receiving a WebSocket message.
    pub max_message_bytes: usize,
}
#[repr(C)]
struct Part {
    bytes: *const u8,
    len: usize,
    code: i32,
}
unsafe extern "C" {
    fn responses_open(
        idle: *mut c_void,
        head: *const u8,
        n: usize,
        body: *const u8,
        len: usize,
        ws: bool,
        seconds: f64,
        limit: usize,
    ) -> *mut c_void;
    fn responses_next(handle: *mut c_void, receive: bool) -> Part;
    fn responses_send(handle: *mut c_void, binary: bool, bytes: *const u8, n: usize) -> i32;
    fn responses_cancel(handle: *mut c_void);
    fn responses_peer_close(handle: *mut c_void) -> Part;
    fn responses_release_body(handle: *mut c_void);
    fn responses_drop(handle: *mut c_void);
}
struct Session(NonNull<c_void>);
// SAFETY: the retained native session has no thread affinity. Native callbacks
// synchronize all shared state. Only the exclusive Rust owner can read or reset.
unsafe impl Send for Session {}

/// A single idle session per client. Overlapping bodies have independent
/// delegate queues so a paused stream cannot stall another request.
pub struct Pooled {
    config: Foundation,
    idle: Pool,
}
type Pool = Arc<Mutex<Option<Session>>>;

fn error(kind: Kind) -> Error {
    Error {
        kind,
        message: "Foundation transport".to_owned(),
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: the non-cloneable handle transfers its single retained reference back exactly once.
        unsafe { responses_drop(self.0.as_ptr()) }
    }
}
fn token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}
impl Foundation {
    /// Retain one idle URLSession for repeated HTTP calls in this client.
    pub fn pooled(self) -> Pooled {
        Pooled {
            config: self,
            idle: Arc::default(),
        }
    }
    fn open(&self, r: Request, ws: bool, idle: Option<Session>) -> Result<Session> {
        if !token(&r.method)
            || r.url.chars().any(char::is_control)
            || self.timeout.is_zero()
            || self.max_message_bytes == 0
            || self.max_message_bytes > isize::MAX as usize
            || r.headers
                .iter()
                .any(|(k, v)| !token(k) || v.bytes().any(|v| v.is_ascii_control() && v != b'\t'))
        {
            return Err(error(Kind::Other));
        }
        let headers = r
            .headers
            .into_iter()
            .map(|(k, v)| Json::Array(vec![Json::String(k), Json::String(v)]))
            .collect();
        let head = Json::Array(vec![
            Json::String(r.url),
            Json::String(r.method),
            Json::Array(headers),
        ])
        .to_bytes();
        let body = r.body.unwrap_or_default();
        // SAFETY: the slices are copied. An exclusively owned idle session
        // remains ours. Only a fresh session transfers a retained reference.
        let raw = unsafe {
            responses_open(
                idle.as_ref().map_or(std::ptr::null_mut(), |s| s.0.as_ptr()),
                head.as_ptr(),
                head.len(),
                body.as_ptr(),
                body.len(),
                ws,
                self.timeout.as_secs_f64(),
                self.max_message_bytes,
            )
        };
        let raw = NonNull::new(raw).ok_or_else(|| error(Kind::Connect))?;
        Ok(idle.unwrap_or_else(|| Session(raw)))
    }
}
fn failure(code: i32) -> Error {
    error(match code {
        -2 => Kind::Timeout,
        -3 => Kind::TooLarge,
        _ => Kind::Io,
    })
}
impl Part {
    // SAFETY: caller must keep the owning NSData alive and immutable during the copy.
    unsafe fn copy(&self) -> Vec<u8> {
        if self.len == 0 {
            return Vec::new();
        }
        // SAFETY: the caller guarantees the native storage is live and contiguous.
        unsafe { std::slice::from_raw_parts(self.bytes, self.len) }.to_vec()
    }
}
impl Session {
    fn next(&mut self, receive: bool) -> Result<(i32, Vec<u8>)> {
        // SAFETY: the reader has exclusive access through the copy. Writers
        // and cancellation never modify the returned NSData.
        let part = unsafe { responses_next(self.0.as_ptr(), receive) };
        if part.code < 0 {
            return Err(failure(part.code));
        }
        // SAFETY: retained by the session until the next exclusive read.
        Ok((part.code, unsafe { part.copy() }))
    }
}
struct Stream {
    session: Option<Session>,
    pool: Option<Pool>,
    pending: std::io::Cursor<Vec<u8>>,
}
impl Drop for Stream {
    fn drop(&mut self) {
        if let (Some(pool), Some(session)) = (&self.pool, self.session.take()) {
            // SAFETY: no read or other checkout of this session can overlap drop.
            unsafe { responses_release_body(session.0.as_ptr()) };
            *pool.lock().unwrap() = Some(session);
        }
    }
}
impl Body for Stream {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.pending.position() as usize == self.pending.get_ref().len() {
            match self.session.as_mut().unwrap().next(false)? {
                (0, _) => return Ok(0),
                (2, d) => self.pending = std::io::Cursor::new(d),
                _ => return Err(error(Kind::Io)),
            }
        }
        self.pending.read(buf)
    }
}
impl Transport for Foundation {
    fn send(&mut self, r: Request) -> Result<Response> {
        self.http(r, None)
    }
}
impl Transport for Pooled {
    fn send(&mut self, r: Request) -> Result<Response> {
        self.config.http(r, Some(self.idle.clone()))
    }
}
impl Foundation {
    fn http(&self, r: Request, pool: Option<Pool>) -> Result<Response> {
        let idle = pool.as_ref().and_then(|p| p.lock().unwrap().take());
        let mut session = self.open(r, false, idle)?;
        let (1, bytes) = session.next(false)? else {
            return Err(error(Kind::Connect));
        };
        let meta = Json::parse(&bytes).map_err(|_| error(Kind::Io))?;
        let Some([Json::Number(n), Json::Object(values)]) = meta.as_array() else {
            return Err(error(Kind::Io));
        };
        let status = n.as_str().parse().map_err(|_| error(Kind::Io))?;
        let headers = values
            .iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_text()),
                )
            })
            .collect();
        Ok(Response {
            status,
            headers,
            body: Box::new(Stream {
                session: Some(session),
                pool,
                pending: std::io::Cursor::default(),
            }),
        })
    }
}
impl ConnectShared for Foundation {
    type Connection = WebSocket;
    fn connect_shared(&mut self, r: Request) -> Result<WebSocket> {
        let mut session = self.open(r, true, None)?;
        if session.next(false)?.0 != 3 {
            return Err(error(Kind::Connect));
        }
        Ok(WebSocket(Arc::new(SocketState {
            handle: session.0,
            reader: Mutex::new(session),
            writer: Mutex::new(()),
        })))
    }
}
impl ConnectShared for Pooled {
    type Connection = WebSocket;
    fn connect_shared(&mut self, r: Request) -> Result<WebSocket> {
        self.config.connect_shared(r)
    }
}
impl Connect for Foundation {
    fn connect(&mut self, r: Request) -> Result<Box<dyn Duplex>> {
        Ok(Box::new(self.connect_shared(r)?))
    }
}
impl Connect for Pooled {
    fn connect(&mut self, r: Request) -> Result<Box<dyn Duplex>> {
        self.config.connect(r)
    }
}
struct SocketState {
    handle: NonNull<c_void>,
    reader: Mutex<Session>,
    writer: Mutex<()>,
}
// SAFETY: handle borrows the native object owned by reader for the entire
// Arc lifetime. The object may be released from any thread.
unsafe impl Send for SocketState {}
// SAFETY: each direction is serialized separately. The native condition
// protects completion, cancellation and peer close information across both.
unsafe impl Sync for SocketState {}

#[derive(Clone)]
pub struct WebSocket(Arc<SocketState>);
impl WebSocket {
    /// The peer's close status and unmodified reason when a close frame arrived.
    pub fn peer_close(&self) -> Option<(i32, Vec<u8>)> {
        // SAFETY: the session owns the first close reason until the last Arc drops.
        let info = unsafe { responses_peer_close(self.0.handle.as_ptr()) };
        // SAFETY: the close reason never changes once published.
        (info.code != 0).then(|| (info.code, unsafe { info.copy() }))
    }
}
impl Duplex for WebSocket {
    fn send(&mut self, frame: Frame) -> Result<()> {
        let (binary, data) = match frame {
            Frame::Text(s) => (false, s.into_bytes()),
            Frame::Binary(v) => (true, v),
        };
        let _writer = self.0.writer.lock().unwrap();
        // SAFETY: the Arc pins the task. The native writer copies the data
        // before enqueueing and never accesses the reader's returned bytes.
        let code =
            unsafe { responses_send(self.0.handle.as_ptr(), binary, data.as_ptr(), data.len()) };
        if code != 6 {
            return Err(failure(code));
        }
        Ok(())
    }
    fn receive(&mut self) -> Result<Option<Frame>> {
        match self.0.reader.lock().unwrap().next(true)? {
            (0, _) => Ok(None),
            (4, d) => Ok(Some(Frame::Text(
                String::from_utf8(d).map_err(|_| error(Kind::Io))?,
            ))),
            (5, d) => Ok(Some(Frame::Binary(d))),
            _ => Err(error(Kind::Io)),
        }
    }
    fn close(&mut self) -> Result<()> {
        // SAFETY: close wakes both directions without disposing of their storage.
        unsafe { responses_cancel(self.0.handle.as_ptr()) };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_invalid_requests_before_starting_tasks() {
        let adapter = Foundation {
            timeout: Duration::from_secs(1),
            max_message_bytes: 4096,
        };
        for (url, ws) in [
            ("http://example.invalid", false),
            ("ws://example.invalid", true),
            ("file:///invalid", false),
            ("https://user:pass@example.invalid", false),
            ("https://example.invalid", true),
        ] {
            let req = Request {
                url: url.into(),
                method: "GET".into(),
                headers: vec![],
                body: None,
            };
            assert!(matches!(
                adapter.open(req, ws, None),
                Err(Error {
                    kind: Kind::Connect,
                    ..
                })
            ));
        }
        for (name, v) in [
            ("User Agent", "a"),
            ("Bad:Name", "x"),
            ("Authorization", "foo\r\nbad"),
        ] {
            let req = Request {
                url: "https://example.invalid".into(),
                method: "GET".into(),
                headers: vec![(name.into(), v.into())],
                body: None,
            };
            assert!(matches!(
                adapter.open(req, false, None),
                Err(Error {
                    kind: Kind::Other,
                    ..
                })
            ));
        }
    }
}
