//! One warm WebSocket per inference session. Each turn sends one
//! `response.create` with the full pinned input and yields the same events
//! as the HTTP stream, one frame per pull. Any failure leaves the socket
//! closed for the rest of the session. Nothing reconnects or sends again.
use responses_sdk::{
    Builder, Client, ClientKind, Connect, Error, Event, IntoJson, Json, Socket, StreamKind,
    rt::{TransportError, TransportErrorKind},
    types::CreateResponse,
};

pub(super) struct Warm {
    socket: Socket,
    // False while a response is in flight and after any failure. Only a
    // completed response makes the socket usable again.
    ready: bool,
}

impl Warm {
    /// Performs the only handshake of the session.
    pub(super) fn open(client: &mut Client<impl Connect>) -> Result<Self, Error> {
        Ok(Self {
            socket: client.connect()?,
            ready: true,
        })
    }

    /// Sends one request. The SDK rejects an invalid body before any frame.
    pub(super) fn create(&mut self, body: Builder<CreateResponse>) -> Result<Turn<'_>, Error> {
        if !std::mem::take(&mut self.ready) {
            return Err(Error::Transport(TransportError {
                kind: TransportErrorKind::Connect,
                message: "Responses WebSocket is closed and never reconnects".into(),
            }));
        }
        let Json::Object(mut fields) = body.into_json() else {
            return Err(Error::Invalid("expected object"));
        };
        // The HTTP template asks for SSE. A socket always streams.
        fields.retain(|(key, _)| key != "stream");
        self.socket
            .send(ClientKind::ResponseCreate, Json::Object(fields))?;
        Ok(Turn {
            warm: self,
            done: false,
        })
    }
}

impl Drop for Warm {
    fn drop(&mut self) {
        // Closing also discards unread frames of an abandoned response.
        self.socket.close().ok();
    }
}

/// The events of one response. Dropping it early retires the socket, so a
/// later turn can never read this response's remaining frames.
pub(super) struct Turn<'a> {
    warm: &'a mut Warm,
    done: bool,
}

impl Iterator for Turn<'_> {
    type Item = Result<Event, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let event = match self.warm.socket.receive() {
            Ok(Some(event)) => event,
            Ok(None) => {
                self.done = true;
                return Some(Err(Error::Interrupted));
            }
            Err(error) => {
                self.done = true;
                return Some(Err(error));
            }
        };
        // No lane was requested, so a labelled event belongs to another one.
        if event.stream_id().is_some() {
            self.done = true;
            return Some(Err(Error::BadEvent(event.raw.to_bytes())));
        }
        match event.stream_kind() {
            StreamKind::ResponseCompleted => {
                self.done = true;
                self.warm.ready = true;
            }
            StreamKind::ResponseIncomplete | StreamKind::ResponseFailed | StreamKind::Error => {
                self.done = true;
            }
            _ => (),
        }
        Some(Ok(event))
    }
}
