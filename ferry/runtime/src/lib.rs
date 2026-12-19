//! Runtime shared by every generated SDK crate.
//!
//! These files are copied verbatim into a generated crate as its `rt` module,
//! so they depend on the standard library only and refer to each other through
//! `super::` paths. Transport stays outside: callers supply an implementation
//! of [`Transport`] (or [`Connect`] for duplex connections) and the generated
//! code never opens a socket.

pub mod api;
pub mod codec;
pub mod json;
pub mod sse;
pub mod time;
pub mod transport;
pub mod url;

pub use self::api::*;
pub use self::codec::{
    CodecError, Cx, Decode, DecodeError, Encode, Map, Note, NoteKind, Nullable, decode_bytes,
};
pub use self::json::{Json, JsonError, MAX_DEPTH, Number};
pub use self::sse::{SseDecoder, SseError, SseEvent};
pub use self::time::{MAX_MILLIS, Timestamp};
pub use self::transport::{
    Body, Connect, Duplex, Frame, Headers, Request, Response, Transport, TransportError,
    TransportErrorKind, bytes_body, header,
};
pub use self::url::{URI_COMPONENT_SAFE, encode_uri_component, percent_encode};
