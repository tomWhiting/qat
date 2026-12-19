//! Typed encoding and decoding over [`Json`].
//!
//! Absence and null are different things on the wire. Generated structs use
//! `Option` for a member that may be absent and [`Nullable`] for a member that
//! may be `null`. Decoding never drops input silently: members and variants
//! the types do not declare are kept by the generated code and reported as
//! [`Note`]s with the JSON pointer where they were found.

use std::fmt;

use super::json::{Json, JsonError, Number};

/// A value that may be JSON `null`.
#[derive(Debug, Clone, PartialEq)]
pub enum Nullable<T> {
    Null,
    Value(T),
}

impl<T> Nullable<T> {
    pub fn as_ref(&self) -> Nullable<&T> {
        match self {
            Nullable::Null => Nullable::Null,
            Nullable::Value(value) => Nullable::Value(value),
        }
    }

    pub fn into_option(self) -> Option<T> {
        match self {
            Nullable::Null => None,
            Nullable::Value(value) => Some(value),
        }
    }
}

impl<T> From<Option<T>> for Nullable<T> {
    fn from(value: Option<T>) -> Self {
        match value {
            None => Nullable::Null,
            Some(value) => Nullable::Value(value),
        }
    }
}

/// An object with arbitrary keys, in wire order.
pub type Map<T> = Vec<(String, T)>;

pub trait Encode {
    fn encode(&self) -> Json;
}

pub trait Decode: Sized {
    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError>;
}

/// What a decoder met that the types do not declare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    UnknownMember,
    UnknownVariant,
}

/// One undeclared member or variant and where it was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub kind: NoteKind,
    /// RFC 6901 JSON pointer from the decoded root.
    pub pointer: String,
    pub detail: String,
}

/// Why a value did not decode. `found` is the JSON kind met, or `nothing` for
/// a required member that was absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    pub pointer: String,
    pub expected: &'static str,
    pub found: String,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let at = if self.pointer.is_empty() {
            "the root"
        } else {
            &self.pointer
        };
        write!(
            f,
            "expected {} at {at}, found {}",
            self.expected, self.found
        )
    }
}

impl std::error::Error for DecodeError {}

enum Segment {
    Key(String),
    Index(usize),
}

/// Decoding context: the current location and the notes collected so far.
///
/// The location is at most as deep as the value being decoded and the notes
/// number at most one per member or variant of that value.
#[derive(Default)]
pub struct Cx {
    path: Vec<Segment>,
    notes: Vec<Note>,
}

impl Cx {
    pub fn new() -> Cx {
        Cx::default()
    }

    pub fn push_key(&mut self, key: &str) {
        self.path.push(Segment::Key(key.to_owned()));
    }

    pub fn push_index(&mut self, index: usize) {
        self.path.push(Segment::Index(index));
    }

    pub fn pop(&mut self) {
        self.path.pop();
    }

    /// RFC 6901 pointer to the current location. The root is the empty string.
    pub fn pointer(&self) -> String {
        let mut out = String::new();
        for segment in &self.path {
            out.push('/');
            match segment {
                Segment::Key(key) => push_escaped(key, &mut out),
                Segment::Index(index) => out.push_str(&index.to_string()),
            }
        }
        out
    }

    pub fn note(&mut self, kind: NoteKind, detail: &str) {
        let pointer = self.pointer();
        self.notes.push(Note {
            kind,
            pointer,
            detail: detail.to_owned(),
        });
    }

    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// A mismatch at the current location.
    pub fn error(&self, expected: &'static str, found: &Json) -> DecodeError {
        DecodeError {
            pointer: self.pointer(),
            expected,
            found: found.kind().to_owned(),
        }
    }

    /// A required member absent from the object at the current location. The
    /// pointer names the missing member.
    pub fn missing(&self, key: &'static str) -> DecodeError {
        let mut pointer = self.pointer();
        pointer.push('/');
        push_escaped(key, &mut pointer);
        DecodeError {
            pointer,
            expected: key,
            found: "nothing".to_owned(),
        }
    }
}

fn push_escaped(key: &str, out: &mut String) {
    for c in key.chars() {
        match c {
            '~' => out.push_str("~0"),
            '/' => out.push_str("~1"),
            c => out.push(c),
        }
    }
}

impl Encode for String {
    fn encode(&self) -> Json {
        Json::String(self.clone())
    }
}

impl Decode for String {
    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {
        match value {
            Json::String(text) => Ok(text.clone()),
            other => Err(cx.error("string", other)),
        }
    }
}

impl Encode for bool {
    fn encode(&self) -> Json {
        Json::Bool(*self)
    }
}

impl Decode for bool {
    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {
        match value {
            Json::Bool(value) => Ok(*value),
            other => Err(cx.error("boolean", other)),
        }
    }
}

impl Encode for i64 {
    fn encode(&self) -> Json {
        Json::Number(Number::from_i64(*self))
    }
}

/// Accepts a number whose text denotes an integer within `i64`.
impl Decode for i64 {
    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {
        match value {
            Json::Number(number) => number.as_i64().ok_or_else(|| cx.error("integer", value)),
            other => Err(cx.error("integer", other)),
        }
    }
}

/// A non-finite value encodes as `null`, as `JSON.stringify` does.
impl Encode for f64 {
    fn encode(&self) -> Json {
        Number::from_f64(*self).map_or(Json::Null, Json::Number)
    }
}

/// Accepts any JSON number and takes the nearest double.
impl Decode for f64 {
    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {
        match value {
            Json::Number(number) => Ok(number.as_f64()),
            other => Err(cx.error("number", other)),
        }
    }
}

impl Encode for Json {
    fn encode(&self) -> Json {
        self.clone()
    }
}

impl Decode for Json {
    fn decode(value: &Json, _cx: &mut Cx) -> Result<Self, DecodeError> {
        Ok(value.clone())
    }
}

impl<T: Encode> Encode for Vec<T> {
    fn encode(&self) -> Json {
        Json::Array(self.iter().map(Encode::encode).collect())
    }
}

impl<T: Decode> Decode for Vec<T> {
    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {
        let Json::Array(items) = value else {
            return Err(cx.error("array", value));
        };
        let mut out = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            cx.push_index(index);
            let decoded = T::decode(item, cx);
            cx.pop();
            out.push(decoded?);
        }
        Ok(out)
    }
}

impl<T: Encode> Encode for Map<T> {
    fn encode(&self) -> Json {
        Json::Object(
            self.iter()
                .map(|(key, value)| (key.clone(), value.encode()))
                .collect(),
        )
    }
}

impl<T: Decode> Decode for Map<T> {
    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {
        let Json::Object(members) = value else {
            return Err(cx.error("object", value));
        };
        let mut out = Vec::with_capacity(members.len());
        for (key, member) in members {
            cx.push_key(key);
            let decoded = T::decode(member, cx);
            cx.pop();
            out.push((key.clone(), decoded?));
        }
        Ok(out)
    }
}

impl<T: Encode> Encode for Nullable<T> {
    fn encode(&self) -> Json {
        match self {
            Nullable::Null => Json::Null,
            Nullable::Value(value) => value.encode(),
        }
    }
}

impl<T: Decode> Decode for Nullable<T> {
    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {
        match value {
            Json::Null => Ok(Nullable::Null),
            other => T::decode(other, cx).map(Nullable::Value),
        }
    }
}

impl<T: Encode> Encode for Box<T> {
    fn encode(&self) -> Json {
        (**self).encode()
    }
}

impl<T: Decode> Decode for Box<T> {
    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {
        T::decode(value, cx).map(Box::new)
    }
}

/// Why bytes did not become a typed value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    Json(JsonError),
    Decode(DecodeError),
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CodecError::Json(error) => error.fmt(f),
            CodecError::Decode(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CodecError {}

/// Parses and decodes, returning the value with every note the decoders made.
pub fn decode_bytes<T: Decode>(bytes: &[u8]) -> Result<(T, Vec<Note>), CodecError> {
    let json = Json::parse(bytes).map_err(CodecError::Json)?;
    let mut cx = Cx::new();
    let value = T::decode(&json, &mut cx).map_err(CodecError::Decode)?;
    Ok((value, cx.notes))
}
