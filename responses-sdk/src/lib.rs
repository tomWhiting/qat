#![doc = include_str!("../README.md")]
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "Generated bindings own variable-length request and response values"
)]
//! Generated Responses bindings with caller-owned HTTP and WebSocket transports.
#![forbid(unsafe_code)]
pub use ferry_rt::{self as rt, Connect, Duplex, Frame, Headers, Json, Number, Request, Transport};
use ferry_rt::{TransportError, header, percent_encode};
/// Explicit null for a nullable field. Omit its setter to omit the field.
#[derive(Debug, Clone, Copy)]
pub struct Null;
impl IntoJson for Null {
    fn into_json(self) -> Json {
        Json::Null
    }
}
/// An inline JSON object, retaining the supplied key order.
pub struct Object(pub Vec<(String, Json)>);
impl IntoJson for Object {
    fn into_json(self) -> Json {
        Json::Object(self.0)
    }
}
/// Implemented for the Rust values admitted by a generated field.
pub trait Fits<Field>: IntoJson {}
impl<Field, S> Fits<Field> for Builder<S> where Record<S>: Fits<Field> {}
macro_rules! integers {
    ($($ty:ty),*)=>{$(impl IntoJson for $ty{
        fn into_json(self)->Json{Json::Number(Number::parse(&self.to_string()).unwrap())}
    })*}
}
integers!(i32, u32, i64, u64, i128);

pub trait IntoJson {
    fn into_json(self) -> Json;
}
impl IntoJson for Json {
    fn into_json(self) -> Json {
        self
    }
}
impl IntoJson for &str {
    fn into_json(self) -> Json {
        Json::String(self.into())
    }
}
impl IntoJson for String {
    fn into_json(self) -> Json {
        Json::String(self)
    }
}
impl IntoJson for bool {
    fn into_json(self) -> Json {
        Json::Bool(self)
    }
}
impl IntoJson for Number {
    fn into_json(self) -> Json {
        Json::Number(self)
    }
}
impl<T: IntoJson> IntoJson for Vec<T> {
    fn into_json(self) -> Json {
        Json::Array(self.into_iter().map(IntoJson::into_json).collect())
    }
}
fn wire(v: impl IntoJson) -> Json {
    v.into_json()
}
fn set(json: &mut Json, key: &str, value: Json) {
    let Json::Object(fields) = json else {
        unreachable!("only builders create mutable objects")
    };
    if let Some((_, v)) = fields.iter_mut().find(|(k, _)| k == key) {
        *v = value;
    } else {
        fields.push((key.into(), value));
    }
}

/// Named views keep the original JSON, including fields introduced after generation.
#[derive(Clone, Debug, PartialEq)]
pub struct Record<S> {
    json: Json,
    marker: std::marker::PhantomData<S>,
}
impl<S> From<Json> for Record<S> {
    fn from(json: Json) -> Self {
        Self {
            json,
            marker: std::marker::PhantomData,
        }
    }
}
impl<S> IntoJson for Record<S> {
    fn into_json(self) -> Json {
        self.json
    }
}
impl<S> Record<S> {
    pub fn as_json(&self) -> &Json {
        &self.json
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Builder<S>(Record<S>);
impl<S> Default for Builder<S> {
    fn default() -> Self {
        Self(Json::Object(Vec::new()).into())
    }
}
impl<S> Builder<S> {
    pub fn with_raw(mut self, key: &str, value: Json) -> Self {
        set(&mut self.0.json, key, value);
        self
    }
    pub fn build(self) -> Record<S> {
        self.0
    }
}
impl<S> IntoJson for Builder<S> {
    fn into_json(self) -> Json {
        self.0.json
    }
}
impl<S> From<Builder<S>> for Record<S> {
    fn from(value: Builder<S>) -> Self {
        value.0
    }
}

fn request_body(json: Json, required: &[&'static str]) -> Result<Json, Error> {
    let fields = json.as_object().ok_or(Error::Invalid("expected object"))?;
    for k in required {
        if json.get(k).is_none() {
            return Err(Error::Missing(k));
        }
    }
    let mut names = std::collections::BTreeSet::new();
    if !fields.iter().all(|(k, _)| names.insert(k)) {
        return Err(Error::Invalid("duplicate top-level field"));
    }
    Ok(json)
}
macro_rules! record {
 ($name:ident, $origin:literal, [$($required:literal,)*] $(, $get:ident $with:ident $key:literal ($arg:ty) $convert:ident)*)=>{
    #[derive(Debug,Clone,PartialEq)]
    pub enum $name {}
    impl $name{
        pub const SCHEMA:&'static str=$origin;
        pub const REQUIRED:&'static [&'static str]=&[$($required,)*];
        pub const FIELDS:&'static [&'static str]=&[$($key,)*];
        pub fn builder()->crate::Builder<Self>{crate::Builder::default()}
        pub fn view(json:Json)->crate::Record<Self>{json.into()}
    }
    impl crate::Record<$name>{
        pub fn validate(&self)->Result<(),crate::Violation>{crate::validate::validate($name::SCHEMA,&self.json)}
        pub fn request_body(self)->Result<Json,SdkError>{
            let body=crate::request_body(self.json,$name::REQUIRED)?;
            crate::validate::validate($name::SCHEMA,&body).map_err(SdkError::Schema)?;
            Ok(body)
        }
        $(pub fn $get(&self)->Option<&Json>{self.json.get($key)})*
    }
    impl crate::Builder<$name>{
        $(pub fn $with(self,value:$arg)->Self{self.with_raw($key,crate::$convert(value))})*
    }
 };
}
macro_rules! kinds {
 ($name:ident,$origin:literal,$($variant:ident=>$tag:literal,)+)=>{
    #[derive(Debug,Copy,Clone,Eq,PartialEq)]
    pub enum $name{$($variant,)+Unknown}
    impl $name{
      pub const SCHEMA:&'static str=$origin;
      pub const TAGS:&'static [&'static str]=&[$($tag,)+];
      pub fn parse(tag:&str)->Self{match tag{$($tag=>Self::$variant,)+_=>Self::Unknown}}
      pub fn tag(self)->Option<&'static str>{match self{$(Self::$variant=>Some($tag),)+Self::Unknown=>None}}
    }
 };
}
#[rustfmt::skip]
mod generated;
pub use generated::*;
mod stream;
mod validate;
pub use stream::*;
pub use validate::Violation;

#[derive(Debug)]
pub enum Error {
    Schema(Violation),
    Invalid(&'static str),
    Missing(&'static str),
    Transport(TransportError),
    /// The server sent headers before the body failed or exceeded its limit.
    Read {
        meta: Meta,
        error: TransportError,
    },
    Http {
        meta: Meta,
        body: Vec<u8>,
    },
    InvalidBody {
        meta: Meta,
        body: Vec<u8>,
    },
    Sse(rt::SseError),
    BadEvent(Vec<u8>),
    Interrupted,
}
impl From<TransportError> for Error {
    fn from(e: TransportError) -> Self {
        Self::Transport(e)
    }
}
#[derive(Debug)]
pub struct Meta {
    pub status: u16,
    pub headers: Headers,
}
impl Meta {
    pub fn request_id(&self) -> Option<&str> {
        header(&self.headers, "x-request-id")
    }
}
#[derive(Debug)]
pub struct Reply<S> {
    pub meta: Meta,
    pub body: Payload<S>,
}
#[derive(Debug)]
pub enum Payload<S> {
    /// A successful response without content, including HTTP 204.
    Empty,
    Json(Record<S>),
    Stream(Events),
}

pub struct Client<T> {
    pub transport: T,
    base: String,
    headers: Headers,
    limit: usize,
}
impl<T> Client<T> {
    /// Pass a versioned base URL, headers (including authorization), and byte budget.
    pub fn new(transport: T, base: &str, headers: Headers, limit: usize) -> Self {
        Self {
            transport,
            base: base.trim_end_matches('/').to_owned(),
            headers,
            limit,
        }
    }
}
fn encode(s: &str, safe: &str) -> String {
    let mut out = String::new();
    percent_encode(s, safe, false, &mut out);
    out
}
impl<T: Transport> Client<T> {
    #[expect(
        clippy::too_many_arguments,
        reason = "One generated argument per wire location"
    )]
    fn send<S>(
        &mut self,
        method: &str,
        path: &str,
        id: Option<&str>,
        query: Vec<(&str, String)>,
        betas: &[&str],
        body: Option<Json>,
        sse: bool,
    ) -> Result<Reply<S>, Error> {
        let mut url = self.base.clone();
        if let Some(id) = id {
            if matches!(id, "" | "." | "..") {
                return Err(Error::Invalid("response_id"));
            }
            url.push_str(&path.replace("{response_id}", &encode(id, "-._~!$&'()*+,;=:@")));
        } else {
            url.push_str(path);
        }
        let mut sep = if path.contains('?') { '&' } else { '?' };
        for (k, v) in query {
            url.push(sep);
            url.push_str(k);
            url.push('=');
            url.push_str(&encode(&v, "-._~"));
            sep = '&';
        }
        let mut headers = self.headers.clone();
        if header(&headers, "accept").is_none() {
            let accept = if method == "DELETE" {
                "*/*"
            } else {
                "application/json"
            };
            headers.push(("Accept".into(), accept.into()));
        }
        if !betas.is_empty() {
            if betas
                .iter()
                .any(|b| b.is_empty() || b.contains([',', '\r', '\n']))
            {
                return Err(Error::Invalid("beta header"));
            }
            headers.push(("OpenAI-Beta".into(), betas.join(",")));
        }
        if body.is_some() {
            headers.push(("Content-Type".into(), "application/json".into()));
        }
        let mut response = self.transport.send(Request {
            method: method.into(),
            url,
            headers,
            body: body.map(|v| v.to_bytes()),
        })?;
        let ok = (200..300).contains(&response.status);
        if ok
            && sse
            && response.header("content-type").is_some_and(|v| {
                v.split(';')
                    .next()
                    .unwrap()
                    .trim()
                    .eq_ignore_ascii_case("text/event-stream")
            })
        {
            return Ok(Reply {
                meta: Meta {
                    status: response.status,
                    headers: response.headers,
                },
                body: Payload::Stream(Events::new(response.body, self.limit)),
            });
        }
        let meta = Meta {
            status: response.status,
            headers: std::mem::take(&mut response.headers),
        };
        let (status, _, body) = match response.read_all(self.limit) {
            Ok(parts) => parts,
            Err(error) => return Err(Error::Read { meta, error }),
        };
        if !ok {
            return Err(Error::Http { meta, body });
        }
        if status == 204
            || (body.is_empty()
                && header(&meta.headers, "content-type").is_some_and(|ct| {
                    let mime = ct
                        .split(';')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_lowercase();
                    mime == "application/json" || mime.ends_with("+json")
                }))
        {
            return Ok(Reply {
                meta,
                body: Payload::Empty,
            });
        }
        match Json::parse(&body) {
            Ok(json @ Json::Object(_)) => Ok(Reply {
                meta,
                body: Payload::Json(json.into()),
            }),
            _ => Err(Error::InvalidBody { meta, body }),
        }
    }
}
impl Record<types::Response> {
    pub fn collect_output_text(&self) -> String {
        self.output()
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter(|item| item.get("type").and_then(Json::as_str) == Some("message"))
            .flat_map(|item| {
                item.get("content")
                    .and_then(Json::as_array)
                    .unwrap_or_default()
            })
            .filter(|part| part.get("type").and_then(Json::as_str) == Some("output_text"))
            .filter_map(|part| part.get("text").and_then(Json::as_str))
            .collect()
    }
}
