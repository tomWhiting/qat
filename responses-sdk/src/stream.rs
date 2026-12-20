use super::*;
use std::collections::VecDeque;

#[derive(Debug)]
pub struct Event {
    pub raw: Json,
}
#[derive(Debug, PartialEq)]
pub enum SocketError<'a> {
    Protocol(&'a Json),
    Streaming(&'a Json),
    Unrecognized(&'a Json),
}
impl Event {
    fn parse(data: Vec<u8>) -> Result<Self, Error> {
        match Json::parse(&data) {
            Ok(raw)
                if raw.get("type").and_then(Json::as_str).is_some()
                    && raw.as_object().is_some_and(|fields| {
                        fields.iter().filter(|(k, _)| k == "type").count() == 1
                            && fields.iter().filter(|(k, _)| k == "stream_id").count() <= 1
                            && raw.get("stream_id").is_none_or(|id| id.as_str().is_some())
                    }) =>
            {
                Ok(Self { raw })
            }
            _ => Err(Error::BadEvent(data)),
        }
    }
    pub fn tag(&self) -> &str {
        self.raw
            .get("type")
            .and_then(Json::as_str)
            .unwrap_or_default()
    }
    pub fn stream_kind(&self) -> StreamKind {
        StreamKind::parse(self.tag())
    }
    pub fn server_kind(&self) -> ServerKind {
        ServerKind::parse(self.tag())
    }
    pub fn stream_id(&self) -> Option<&str> {
        self.raw.get("stream_id")?.as_str()
    }
    /// Both protocol and response-stream errors use the same wire tag.
    pub fn socket_error(&self) -> Option<SocketError<'_>> {
        if self.tag() != "error" {
            return None;
        }
        let nested = self.raw.get("error");
        let flat = types::ResponseErrorEvent::REQUIRED
            .iter()
            .all(|k| self.raw.get(k).is_some());
        Some(match (nested, flat) {
            (Some(error @ Json::Object(_)), false) => SocketError::Protocol(error),
            (None, true) => SocketError::Streaming(&self.raw),
            _ => SocketError::Unrecognized(&self.raw),
        })
    }
}
/// Pull one event at a time. EOF without a dispatched terminal event is an interruption.
pub struct Events {
    body: Box<dyn rt::Body>,
    decoder: rt::SseDecoder,
    pending: VecDeque<Result<Event, Error>>,
    done: bool,
}
impl std::fmt::Debug for Events {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Events")
            .field("done", &self.done)
            .finish_non_exhaustive()
    }
}
impl Events {
    pub(crate) fn new(body: Box<dyn rt::Body>, limit: usize) -> Self {
        Self {
            body,
            decoder: rt::SseDecoder::with_limit(limit),
            pending: VecDeque::new(),
            done: false,
        }
    }
    fn read(&mut self) -> Result<(), Error> {
        let mut buf = [0; 8192];
        let n = self.body.read(&mut buf)?;
        if n == 0 {
            return Err(Error::Interrupted);
        }
        let mut events = Vec::new();
        let result = self.decoder.feed(
            buf.get(..n).ok_or(Error::Invalid("body read count"))?,
            &mut events,
        );
        for event in events {
            if event.data.is_empty() {
                continue;
            }
            if event.data == "[DONE]" {
                return Err(Error::Interrupted);
            }
            let event = Event::parse(event.data.into_bytes())?;
            self.done = matches!(
                event.stream_kind(),
                StreamKind::ResponseCompleted
                    | StreamKind::ResponseIncomplete
                    | StreamKind::ResponseFailed
                    | StreamKind::Error
            );
            self.pending.push_back(Ok(event));
            if self.done {
                return Ok(());
            }
        }
        result.map_err(Error::Sse)
    }
}
impl Iterator for Events {
    type Item = Result<Event, Error>;
    fn next(&mut self) -> Option<Self::Item> {
        while self.pending.is_empty() && !self.done {
            if let Err(error) = self.read() {
                self.done = true;
                self.pending.push_back(Err(error));
            }
        }
        self.pending.pop_front()
    }
}

/// Clones of the returned connection must share one handshake. A blocked
/// reader must permit a concurrent send and close must wake pending reads.
pub trait ConnectShared {
    type Connection: Duplex + Clone + Send;
    fn connect_shared(&mut self, request: Request) -> Result<Self::Connection, TransportError>;
}

#[derive(Clone)]
pub struct Socket<D: ?Sized = dyn Duplex> {
    inner: Box<D>,
    limit: usize,
}
#[expect(
    clippy::disallowed_macros,
    reason = "WebSocket handshake URLs belong to the transport"
)]
impl<T> Client<T> {
    fn handshake(&self) -> Result<Request, Error> {
        let base = if let Some(rest) = self.base.strip_prefix("https://") {
            format!("wss://{rest}")
        } else if let Some(rest) = self.base.strip_prefix("http://") {
            format!("ws://{rest}")
        } else {
            return Err(Error::Invalid("expected HTTP(S) base URL"));
        };
        Ok(Request {
            method: "GET".into(),
            url: format!("{base}/responses"),
            headers: self.headers.clone(),
            body: None,
        })
    }
}
impl<T: Connect> Client<T> {
    pub fn connect(&mut self) -> Result<Socket, Error> {
        Ok(Socket {
            inner: self.transport.connect(self.handshake()?)?,
            limit: self.limit,
        })
    }
}
impl<T: ConnectShared> Client<T> {
    /// Clone this socket for a writer or cancellation handle. Use one reader
    /// and route events by stream_id. Cloning never repeats the handshake.
    pub fn connect_shared(&mut self) -> Result<Socket<T::Connection>, Error> {
        Ok(Socket {
            inner: Box::new(self.transport.connect_shared(self.handshake()?)?),
            limit: self.limit,
        })
    }
}
impl<D: Duplex + ?Sized> Socket<D> {
    /// Inspect transport-specific details such as the peer's close reason.
    pub fn connection(&self) -> &D {
        &self.inner
    }
    pub fn send(&mut self, kind: ClientKind, payload: impl IntoJson) -> Result<(), Error> {
        self.send_event(kind.tag(), payload, ClientKind::SCHEMA)
    }
    /// The caller supplies any beta negotiation headers when creating the client.
    pub fn send_beta(&mut self, kind: BetaClientKind, payload: impl IntoJson) -> Result<(), Error> {
        self.send_event(kind.tag(), payload, BetaClientKind::SCHEMA)
    }
    fn send_event(
        &mut self,
        tag: Option<&str>,
        payload: impl IntoJson,
        schema: &str,
    ) -> Result<(), Error> {
        let tag = tag.ok_or(Error::Invalid("unknown client event"))?;

        let mut data = request_body(payload.into_json(), &[])?;
        if data.get("type").is_some_and(|v| v.as_str() != Some(tag)) {
            return Err(Error::Invalid("conflicting type"));
        }
        if tag == "response.create"
            && (data.get("stream").is_some() || data.get("background").is_some())
        {
            return Err(Error::Invalid("omit stream and background over WebSocket"));
        }
        set(&mut data, "type", tag.into_json());
        validate::validate(schema, &data).map_err(Error::Schema)?;
        self.inner.send(Frame::Text(data.to_text()))?;
        Ok(())
    }
    /// Read the next frame unchanged, including binary data and non-JSON text.
    pub fn receive_frame(&mut self) -> Result<Option<Frame>, Error> {
        let frame = self.inner.receive()?;
        let length = match &frame {
            Some(Frame::Text(s)) => s.len(),
            Some(Frame::Binary(v)) => v.len(),
            None => 0,
        };
        if length > self.limit {
            return Err(Error::Invalid("WebSocket message exceeds limit"));
        }
        Ok(frame)
    }
    pub fn receive(&mut self) -> Result<Option<Event>, Error> {
        match self.receive_frame()? {
            Some(Frame::Text(s)) => Event::parse(s.into_bytes()).map(Some),
            Some(Frame::Binary(bytes)) => Err(Error::BadEvent(bytes)),
            None => Ok(None),
        }
    }
    pub fn close(&mut self) -> Result<(), Error> {
        Ok(self.inner.close()?)
    }
}
