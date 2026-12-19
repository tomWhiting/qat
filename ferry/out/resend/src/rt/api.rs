//! What every generated client shares: replies, errors, request-building
//! helpers and typed streams over a response body.
//!
//! Nothing here performs I/O. A generated operation is a pair of functions:
//! one builds a [`Request`], the other interprets a status, headers and body.
//! A [`Transport`](super::transport::Transport) supplied by the caller sits
//! between them.

use std::collections::VecDeque;
use std::fmt;

use super::codec::{Cx, Decode, DecodeError, Encode, Map, Note, NoteKind};
use super::json::{Json, JsonError};
use super::sse::{SseDecoder, SseError, SseEvent};
use super::transport::{Body, Headers, TransportError};
use super::url::percent_encode;

/// A decoded success. `notes` lists members and variants the generated types
/// did not declare; their values are kept in the decoded value.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply<T> {
    pub value: T,
    pub status: u16,
    pub headers: Headers,
    pub notes: Vec<Note>,
}

/// A response the API marked as a failure. The body is kept byte for byte.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    pub status: u16,
    pub headers: Headers,
    pub body: Vec<u8>,
    /// The body as JSON, when it parses.
    pub json: Option<Json>,
    /// The error class the TypeScript SDK raises for this status, where observed.
    pub class: Option<&'static str>,
}

/// An input the generated request builder cannot honour. Building stops
/// rather than send a request that silently ignores the input.
#[derive(Debug, Clone, PartialEq)]
pub enum BuildError {
    /// The input is set but its effect on the request is not generated.
    Unsupported {
        input: &'static str,
        reason: &'static str,
    },
    /// No alternative for a required part of the request was supplied.
    Missing { input: &'static str },
    /// The TypeScript SDK refuses this character in this position.
    Rejected {
        input: &'static str,
        character: char,
    },
}

#[derive(Debug)]
pub enum Error {
    Build(BuildError),
    Transport(TransportError),
    Api(ApiError),
    /// A success body that is not JSON.
    Json(JsonError),
    /// A success body whose shape contradicts the generated type.
    Decode(DecodeError),
    Sse(SseError),
    /// The stream delivered an event the SDK treats as a failure.
    StreamEvent {
        event: Option<String>,
        data: String,
    },
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::Unsupported { input, reason } => {
                write!(f, "input {input} is not supported: {reason}")
            }
            BuildError::Missing { input } => write!(f, "input {input} is required"),
            BuildError::Rejected { input, character } => {
                write!(f, "input {input} may not contain {character:?}")
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Build(error) => error.fmt(f),
            Error::Transport(error) => error.fmt(f),
            Error::Api(error) => write!(f, "API error with status {}", error.status),
            Error::Json(error) => error.fmt(f),
            Error::Decode(error) => error.fmt(f),
            Error::Sse(error) => error.fmt(f),
            Error::StreamEvent { event, .. } => {
                write!(f, "stream failed with event {event:?}")
            }
        }
    }
}

impl std::error::Error for BuildError {}
impl std::error::Error for Error {}

impl From<BuildError> for Error {
    fn from(error: BuildError) -> Error {
        Error::Build(error)
    }
}

impl From<TransportError> for Error {
    fn from(error: TransportError) -> Error {
        Error::Transport(error)
    }
}

impl ApiError {
    pub fn new(
        status: u16,
        headers: &[(String, String)],
        body: &[u8],
        class: Option<&'static str>,
    ) -> ApiError {
        ApiError {
            status,
            headers: headers.to_vec(),
            body: body.to_vec(),
            json: Json::parse(body).ok(),
            class,
        }
    }
}

/// Decodes a success body as `T`.
pub fn decode_reply<T: Decode>(
    status: u16,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<Reply<T>, Error> {
    let json = Json::parse(body).map_err(Error::Json)?;
    let mut cx = Cx::new();
    let value = T::decode(&json, &mut cx).map_err(Error::Decode)?;
    Ok(Reply {
        value,
        status,
        headers: headers.to_vec(),
        notes: cx.notes().to_vec(),
    })
}

// ---- object codecs ---------------------------------------------------------

/// The members of an object, or a mismatch at the current location.
pub fn object<'a>(value: &'a Json, cx: &Cx) -> Result<&'a [(String, Json)], DecodeError> {
    match value {
        Json::Object(members) => Ok(members),
        other => Err(cx.error("object", other)),
    }
}

/// Decodes one member, recording its key in the location.
pub fn member<T: Decode>(cx: &mut Cx, key: &str, value: &Json) -> Result<T, DecodeError> {
    cx.push_key(key);
    let decoded = T::decode(value, cx);
    cx.pop();
    decoded
}

pub fn require<T>(cx: &Cx, key: &'static str, value: Option<T>) -> Result<T, DecodeError> {
    value.ok_or_else(|| cx.missing(key))
}

/// Keeps a member no generated type declares, and notes it.
pub fn unknown(cx: &mut Cx, key: &str, value: &Json, extra: &mut Map<Json>) {
    cx.push_key(key);
    cx.note(NoteKind::UnknownMember, key);
    cx.pop();
    extra.push((key.to_owned(), value.clone()));
}

/// Checks a member whose declared type is a single literal.
pub fn literal(cx: &mut Cx, key: &str, value: &Json, expected: &Json) -> Result<(), DecodeError> {
    if value == expected {
        return Ok(());
    }
    cx.push_key(key);
    let error = cx.error("the declared literal", value);
    cx.pop();
    Err(error)
}

pub fn put<T: Encode>(members: &mut Map<Json>, key: &str, value: &T) {
    members.push((key.to_owned(), value.encode()));
}

pub fn put_opt<T: Encode>(members: &mut Map<Json>, key: &str, value: &Option<T>) {
    if let Some(value) = value {
        members.push((key.to_owned(), value.encode()));
    }
}

pub fn text(value: &str) -> Json {
    Json::String(value.to_owned())
}

/// A numeric literal from a declaration. Text that is not a JSON number gives null.
pub fn number(text: &str) -> Json {
    super::json::Number::parse(text).map_or(Json::Null, Json::Number)
}

/// A JSON value the SDK always sends, held as text. Text that does not parse gives null.
pub fn constant(text: &str) -> Json {
    Json::parse(text.as_bytes()).unwrap_or(Json::Null)
}

/// A required positional argument given as JSON.
pub fn arg<T: Decode>(cx: &mut Cx, args: &[Json], index: usize) -> Result<T, DecodeError> {
    cx.push_index(index);
    let decoded = match args.get(index) {
        Some(value) => T::decode(value, cx),
        None => Err(cx.error("an argument", &Json::Null)),
    };
    cx.pop();
    decoded
}

/// An optional positional argument given as JSON. Null stands for absent.
pub fn opt_arg<T: Decode>(
    cx: &mut Cx,
    args: &[Json],
    index: usize,
) -> Result<Option<T>, DecodeError> {
    match args.get(index) {
        None | Some(Json::Null) => Ok(None),
        Some(value) => {
            cx.push_index(index);
            let decoded = T::decode(value, cx);
            cx.pop();
            decoded.map(Some)
        }
    }
}

/// The discriminating string of an object, when present.
pub fn tag<'a>(value: &'a Json, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Json::as_str)
}

// ---- request building ------------------------------------------------------

/// Sets a header, replacing any with the same name regardless of ASCII case.
pub fn set_header(headers: &mut Headers, name: &str, value: String) {
    headers.retain(|(existing, _)| !existing.eq_ignore_ascii_case(name));
    headers.push((name.to_owned(), value));
}

/// A scalar as JavaScript converts it to a string. Other values have no
/// single textual form and yield `None`.
pub fn scalar_text(value: &Json) -> Option<String> {
    match value {
        Json::String(text) => Some(text.clone()),
        Json::Number(number) => Some(number.as_str().to_owned()),
        Json::Bool(true) => Some("true".to_owned()),
        Json::Bool(false) => Some("false".to_owned()),
        _ => None,
    }
}

/// Appends a query string to a URL that has none yet. Names are written as
/// given: the generated code holds them as the SDK sends them.
pub fn append_query(url: &mut String, pairs: &[(String, String)], safe: &str, space_as_plus: bool) {
    for (index, (name, value)) in pairs.iter().enumerate() {
        url.push(if index == 0 { '?' } else { '&' });
        url.push_str(name);
        url.push('=');
        percent_encode(value, safe, space_as_plus, url);
    }
}

/// How a list reaches the query string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListStyle {
    /// `name=a&name=b`
    Repeat,
    /// `name[]=a&name[]=b`
    Brackets,
    /// `name=a,b`
    Comma,
}

/// Adds one scalar query entry. A value with no textual form is refused.
pub fn query_scalar(
    pairs: &mut Vec<(String, String)>,
    name: &str,
    value: &Json,
    input: &'static str,
) -> Result<(), BuildError> {
    match scalar_text(value) {
        Some(text) => {
            pairs.push((name.to_owned(), text));
            Ok(())
        }
        None => Err(BuildError::Unsupported {
            input,
            reason: "the value has no textual form in a query string",
        }),
    }
}

/// Adds a list of scalars to the query in the observed style.
pub fn query_list(
    pairs: &mut Vec<(String, String)>,
    name: &str,
    value: &Json,
    style: ListStyle,
    input: &'static str,
) -> Result<(), BuildError> {
    let refused = BuildError::Unsupported {
        input,
        reason: "the value is not a list of scalars",
    };
    let Json::Array(items) = value else {
        return Err(refused);
    };
    let mut texts = Vec::with_capacity(items.len());
    for item in items {
        match scalar_text(item) {
            Some(text) => texts.push(text),
            None => return Err(refused),
        }
    }
    match style {
        ListStyle::Comma => pairs.push((name.to_owned(), texts.join(","))),
        ListStyle::Repeat | ListStyle::Brackets => {
            for text in texts {
                pairs.push((name.to_owned(), text));
            }
        }
    }
    Ok(())
}

/// A header value: one scalar, or scalars joined when a separator was observed.
pub fn header_text(
    value: &Json,
    join: Option<&str>,
    input: &'static str,
) -> Result<String, BuildError> {
    let refused = BuildError::Unsupported {
        input,
        reason: "the value has no textual form in a header",
    };
    if let Some(text) = scalar_text(value) {
        return Ok(text);
    }
    let (Json::Array(items), Some(separator)) = (value, join) else {
        return Err(refused);
    };
    let mut texts = Vec::with_capacity(items.len());
    for item in items {
        match scalar_text(item) {
            Some(text) => texts.push(text),
            None => return Err(refused),
        }
    }
    Ok(texts.join(separator))
}

/// How the SDK rewrites an input value on its way into the request body.
#[derive(Debug)]
pub enum Transfer {
    Same,
    Array(&'static Transfer),
    Object {
        /// Input member, wire member and the rewrite between them, in wire order.
        members: &'static [(&'static str, &'static str, &'static Transfer)],
        /// Input members the SDK does not send.
        dropped: &'static [&'static str],
        /// Whether members the SDK does not name are sent as given.
        rest: bool,
    },
}

/// Applies an observed rewrite. A member the SDK would drop is refused, so
/// nothing set by the caller is lost without notice.
pub fn transfer(value: &Json, via: &Transfer, input: &'static str) -> Result<Json, BuildError> {
    match (via, value) {
        (Transfer::Same, _) => Ok(value.clone()),
        (Transfer::Array(of), Json::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(transfer(item, of, input)?);
            }
            Ok(Json::Array(out))
        }
        (
            Transfer::Object {
                members,
                dropped,
                rest,
            },
            Json::Object(given),
        ) => {
            let mut out: Map<Json> = Vec::with_capacity(given.len());
            for (from, wire, of) in *members {
                if let Some((_, member)) = given.iter().find(|(key, _)| key == from) {
                    out.push(((*wire).to_owned(), transfer(member, of, input)?));
                }
            }
            for (key, member) in given {
                if members.iter().any(|(from, _, _)| from == key) {
                    continue;
                }
                if dropped.contains(&key.as_str()) || !*rest {
                    return Err(BuildError::Unsupported {
                        input,
                        reason: "a member of this value is not sent by the SDK",
                    });
                }
                out.push((key.clone(), member.clone()));
            }
            Ok(Json::Object(out))
        }
        (_, Json::Null) => Ok(Json::Null),
        _ => Err(BuildError::Unsupported {
            input,
            reason: "the value does not have the shape the SDK rewrites",
        }),
    }
}

/// Fails when `value` holds a character the SDK refuses in this position.
pub fn check_rejected(input: &'static str, value: &str, rejected: &str) -> Result<(), BuildError> {
    match value.chars().find(|c| rejected.contains(*c)) {
        Some(character) => Err(BuildError::Rejected { input, character }),
        None => Ok(()),
    }
}

// ---- streams ---------------------------------------------------------------

/// What the SDK does with one kind of event, as observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Decode the data as JSON and yield it.
    Yield,
    Skip,
    /// End the stream with an error carrying the event.
    Throw,
    /// End the stream without an error.
    End,
}

/// How events map to items. Every entry records one observed behaviour.
#[derive(Debug)]
pub struct StreamRules {
    /// Events by name.
    pub named: &'static [(&'static str, Action)],
    /// Named events not listed above.
    pub other_named: Action,
    /// Events with no name.
    pub unnamed: Action,
    /// Events that would be yielded but carry no data.
    pub empty_data: Action,
    /// Events whose data is the text `[DONE]`: unnamed, then named. `None`
    /// leaves them to the rules above.
    pub done_marker: (Option<Action>, Option<Action>),
}

type DecodeFn<T> = fn(&Json, &mut Cx) -> Result<T, DecodeError>;

/// Typed items from a `text/event-stream` body. Reads in fixed-size chunks
/// and holds at most the events of one chunk.
pub struct EventStream<T> {
    body: Box<dyn Body>,
    decoder: SseDecoder,
    pending: VecDeque<SseEvent>,
    rules: &'static StreamRules,
    decode: DecodeFn<T>,
    done: bool,
    /// Notes from the items decoded so far.
    pub notes: Vec<Note>,
    pub status: u16,
    pub headers: Headers,
}

impl<T> EventStream<T> {
    pub fn new(
        status: u16,
        headers: Headers,
        body: Box<dyn Body>,
        rules: &'static StreamRules,
        decode: DecodeFn<T>,
    ) -> EventStream<T> {
        EventStream {
            body,
            decoder: SseDecoder::new(),
            pending: VecDeque::new(),
            rules,
            decode,
            done: false,
            notes: Vec::new(),
            status,
            headers,
        }
    }

    fn fill(&mut self) -> Result<bool, Error> {
        let mut chunk = [0u8; 8192];
        let read = self.body.read(&mut chunk)?;
        let mut events = Vec::new();
        if read == 0 {
            self.decoder.finish(&mut events).map_err(Error::Sse)?;
            self.pending.extend(events);
            return Ok(false);
        }
        let read = read.min(chunk.len());
        self.decoder
            .feed(&chunk[..read], &mut events)
            .map_err(Error::Sse)?;
        self.pending.extend(events);
        Ok(true)
    }

    fn action(&self, event: &SseEvent) -> Action {
        let action = match &event.event {
            None => self.rules.unnamed,
            Some(name) => self
                .rules
                .named
                .iter()
                .find(|(known, _)| known == name)
                .map_or(self.rules.other_named, |(_, action)| *action),
        };
        if event.data == "[DONE]" {
            let marked = match event.event {
                None => self.rules.done_marker.0,
                Some(_) => self.rules.done_marker.1,
            };
            if let Some(marked) = marked {
                return marked;
            }
        }
        if action == Action::Yield && event.data.is_empty() {
            return self.rules.empty_data;
        }
        action
    }
}

impl<T> Iterator for EventStream<T> {
    type Item = Result<T, Error>;

    fn next(&mut self) -> Option<Result<T, Error>> {
        loop {
            if self.done {
                return None;
            }
            let Some(event) = self.pending.pop_front() else {
                match self.fill() {
                    Ok(true) => continue,
                    Ok(false) if !self.pending.is_empty() => continue,
                    Ok(false) => {
                        self.done = true;
                        return None;
                    }
                    Err(error) => {
                        self.done = true;
                        return Some(Err(error));
                    }
                }
            };
            match self.action(&event) {
                Action::Skip => continue,
                Action::End => {
                    self.done = true;
                    return None;
                }
                Action::Throw => {
                    self.done = true;
                    return Some(Err(Error::StreamEvent {
                        event: event.event,
                        data: event.data,
                    }));
                }
                Action::Yield => {
                    let json = match Json::parse(event.data.as_bytes()) {
                        Ok(json) => json,
                        Err(error) => {
                            self.done = true;
                            return Some(Err(Error::Json(error)));
                        }
                    };
                    let mut cx = Cx::new();
                    let item = (self.decode)(&json, &mut cx);
                    self.notes.extend_from_slice(cx.notes());
                    return Some(item.map_err(|error| {
                        self.done = true;
                        Error::Decode(error)
                    }));
                }
            }
        }
    }
}

/// Typed items from a body of one JSON value per line. Holds one line.
pub struct LineStream<T> {
    body: Box<dyn Body>,
    line: Vec<u8>,
    ready: VecDeque<Vec<u8>>,
    decode: DecodeFn<T>,
    done: bool,
    limit: usize,
    pub notes: Vec<Note>,
    pub status: u16,
    pub headers: Headers,
}

impl<T> LineStream<T> {
    pub fn new(
        status: u16,
        headers: Headers,
        body: Box<dyn Body>,
        decode: DecodeFn<T>,
    ) -> LineStream<T> {
        LineStream {
            body,
            line: Vec::new(),
            ready: VecDeque::new(),
            decode,
            done: false,
            limit: 16 * 1024 * 1024,
            notes: Vec::new(),
            status,
            headers,
        }
    }

    fn fill(&mut self) -> Result<bool, Error> {
        let mut chunk = [0u8; 8192];
        let read = self.body.read(&mut chunk)?.min(chunk.len());
        if read == 0 {
            if !self.line.is_empty() {
                self.ready.push_back(std::mem::take(&mut self.line));
            }
            return Ok(false);
        }
        for byte in &chunk[..read] {
            if *byte == b'\n' {
                let mut line = std::mem::take(&mut self.line);
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                if !line.is_empty() {
                    self.ready.push_back(line);
                }
            } else {
                if self.line.len() >= self.limit {
                    return Err(Error::Sse(SseError::TooLarge));
                }
                self.line.push(*byte);
            }
        }
        Ok(true)
    }
}

impl<T> Iterator for LineStream<T> {
    type Item = Result<T, Error>;

    fn next(&mut self) -> Option<Result<T, Error>> {
        loop {
            if self.done {
                return None;
            }
            let Some(line) = self.ready.pop_front() else {
                match self.fill() {
                    Ok(true) => continue,
                    Ok(false) if !self.ready.is_empty() => continue,
                    Ok(false) => {
                        self.done = true;
                        return None;
                    }
                    Err(error) => {
                        self.done = true;
                        return Some(Err(error));
                    }
                }
            };
            let json = match Json::parse(&line) {
                Ok(json) => json,
                Err(error) => {
                    self.done = true;
                    return Some(Err(Error::Json(error)));
                }
            };
            let mut cx = Cx::new();
            let item = (self.decode)(&json, &mut cx);
            self.notes.extend_from_slice(cx.notes());
            return Some(item.map_err(|error| {
                self.done = true;
                Error::Decode(error)
            }));
        }
    }
}
