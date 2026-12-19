//! A JSON document as a JavaScript program sees it after `JSON.parse`.
//!
//! Members are in object order (see [`crate::js::object_order`]), numbers are
//! doubles, and RFC 6901 pointers address positions.

use std::collections::HashMap;

use ferry_rt::{Json, Number};

use crate::js;

/// Objects with more members than this are looked up through an index.
const INDEXED_FROM: usize = 12;

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Node>),
    Object(Object),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Object {
    members: Vec<(String, Node)>,
    index: Option<HashMap<String, usize>>,
}

impl Object {
    fn new(members: Vec<(String, Node)>) -> Self {
        let members = js::object_order(members);
        let index = (members.len() > INDEXED_FROM).then(|| {
            members
                .iter()
                .enumerate()
                .map(|(at, (key, _))| (key.clone(), at))
                .collect()
        });
        Self { members, index }
    }

    pub fn get(&self, key: &str) -> Option<&Node> {
        match &self.index {
            Some(index) => index.get(key).map(|&at| &self.members[at].1),
            None => self
                .members
                .iter()
                .find(|member| member.0 == key)
                .map(|member| &member.1),
        }
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn members(&self) -> &[(String, Node)] {
        &self.members
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.members.iter().map(|member| member.0.as_str())
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Node::as_str)
    }

    pub fn object(&self, key: &str) -> Option<&Object> {
        self.get(key).and_then(Node::as_object)
    }

    pub fn array(&self, key: &str) -> Option<&[Node]> {
        self.get(key).and_then(Node::as_array)
    }

    /// Whether the member is present and exactly `true`.
    pub fn is_true(&self, key: &str) -> bool {
        matches!(self.get(key), Some(Node::Bool(true)))
    }
}

impl Node {
    pub fn from_json(value: &Json) -> Node {
        match value {
            Json::Null => Node::Null,
            Json::Bool(flag) => Node::Bool(*flag),
            Json::Number(number) => Node::Number(number.as_f64()),
            Json::String(text) => Node::String(text.clone()),
            Json::Array(items) => Node::Array(items.iter().map(Node::from_json).collect()),
            Json::Object(members) => Node::Object(Object::new(
                members
                    .iter()
                    .map(|(key, value)| (key.clone(), Node::from_json(value)))
                    .collect(),
            )),
        }
    }

    /// The value as JSON again. A number with no JSON form becomes null, as
    /// `JSON.stringify` writes it.
    pub fn to_json(&self) -> Json {
        match self {
            Node::Null => Json::Null,
            Node::Bool(flag) => Json::Bool(*flag),
            Node::Number(value) => Number::from_f64(*value).map_or(Json::Null, Json::Number),
            Node::String(text) => Json::String(text.clone()),
            Node::Array(items) => Json::Array(items.iter().map(Node::to_json).collect()),
            Node::Object(object) => Json::Object(
                object
                    .members
                    .iter()
                    .map(|(key, value)| (key.clone(), value.to_json()))
                    .collect(),
            ),
        }
    }

    /// `JSON.stringify(value)`.
    pub fn stringify(&self) -> String {
        self.to_json().to_text()
    }

    /// `typeof value`.
    pub fn type_of(&self) -> &'static str {
        match self {
            Node::String(_) => "string",
            Node::Number(_) => "number",
            Node::Bool(_) => "boolean",
            Node::Null | Node::Array(_) | Node::Object(_) => "object",
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Node::String(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&Object> {
        match self {
            Node::Object(object) => Some(object),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Node]> {
        match self {
            Node::Array(items) => Some(items),
            _ => None,
        }
    }
}

/// `String(value)`, where `None` stands for `undefined`.
pub fn string_of(value: Option<&Node>) -> String {
    match value {
        None => "undefined".to_owned(),
        Some(Node::Null) => "null".to_owned(),
        Some(Node::Bool(flag)) => flag.to_string(),
        Some(Node::Number(value)) => js::number_text(*value).unwrap_or_else(|| {
            if value.is_nan() {
                "NaN".to_owned()
            } else if *value > 0.0 {
                "Infinity".to_owned()
            } else {
                "-Infinity".to_owned()
            }
        }),
        Some(Node::String(text)) => text.clone(),
        Some(Node::Array(items)) => items
            .iter()
            .map(|item| match item {
                Node::Null => String::new(),
                other => string_of(Some(other)),
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Node::Object(_)) => "[object Object]".to_owned(),
    }
}

pub fn escape_segment(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

pub fn unescape_segment(segment: &str) -> String {
    segment.replace("~1", "/").replace("~0", "~")
}

/// The pointer one member below another.
pub fn child(pointer: &str, segment: &str) -> String {
    format!("{pointer}/{}", escape_segment(segment))
}

/// The pointer one element below another.
pub fn element(pointer: &str, index: usize) -> String {
    format!("{pointer}/{index}")
}

/// The value at a pointer. The text before the first `/` is not read, as in
/// the reference.
pub fn get<'a>(root: &'a Node, pointer: &str) -> Option<&'a Node> {
    if pointer.is_empty() {
        return Some(root);
    }
    let mut current = root;
    for raw in pointer.split('/').skip(1) {
        let segment = unescape_segment(raw);
        current = match current {
            Node::Array(items) => items.get(js::array_index(&segment, items.len())?)?,
            Node::Object(object) => object.get(&segment)?,
            _ => return None,
        };
    }
    Some(current)
}
