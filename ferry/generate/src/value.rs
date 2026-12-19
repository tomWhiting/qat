//! Building JSON values to write, and reading JSON as JavaScript would have
//! held it.

use ferry_rt::{Json, Number};

use crate::facts::Loc;

pub fn text(value: &str) -> Json {
    Json::String(value.to_owned())
}

pub fn num(value: u64) -> Json {
    Json::Number(Number::from_u64(value))
}

/// A text, or null when there is none.
pub fn opt(value: Option<&str>) -> Json {
    value.map_or(Json::Null, text)
}

/// A member of another document, or null when it has none.
pub fn or_null(value: Option<&Json>) -> Json {
    value.cloned().unwrap_or(Json::Null)
}

pub fn strings<S: AsRef<str>>(values: &[S]) -> Json {
    Json::Array(values.iter().map(|value| text(value.as_ref())).collect())
}

/// An object under construction, members in the order they are put.
#[derive(Default)]
pub struct Object(Vec<(String, Json)>);

impl Object {
    pub fn new() -> Object {
        Object(Vec::new())
    }

    pub fn put(mut self, key: &str, value: Json) -> Object {
        self.0.push((key.to_owned(), value));
        self
    }

    /// Puts a member only when there is a value for it.
    pub fn put_some(self, key: &str, value: Option<Json>) -> Object {
        match value {
            Some(value) => self.put(key, value),
            None => self,
        }
    }

    /// The position of a declaration, when it has one.
    pub fn place(self, loc: Option<&Loc>) -> Object {
        match loc {
            Some(loc) => self
                .put("file", text(&loc.file))
                .put("line", num(loc.line))
                .put("col", num(loc.col))
                .put("endLine", num(loc.end_line))
                .put("endCol", num(loc.end_col)),
            None => self,
        }
    }

    pub fn done(self) -> Json {
        Json::Object(self.0)
    }
}

/// Whether a key is one JavaScript treats as an array index: such keys come
/// first in an object, in ascending order.
fn index_key(key: &str) -> Option<u32> {
    let canonical = key == "0" || (!key.starts_with('0') && !key.is_empty());
    if !canonical || !key.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    key.parse::<u32>().ok().filter(|index| *index < u32::MAX)
}

/// A parsed document as JavaScript holds it after `JSON.parse`: a repeated
/// member keeps its first place and last value, index-like members come
/// first in ascending order, and numbers are doubles.
pub fn as_javascript(value: &Json) -> Json {
    match value {
        Json::Number(number) => {
            Number::from_f64(number.as_f64()).map_or(Json::Null, Json::Number)
        }
        Json::Array(items) => Json::Array(items.iter().map(as_javascript).collect()),
        Json::Object(members) => {
            let mut held: Vec<(String, Json)> = Vec::with_capacity(members.len());
            for (key, member) in members {
                let member = as_javascript(member);
                match held.iter_mut().find(|(name, _)| name == key) {
                    Some((_, slot)) => *slot = member,
                    None => held.push((key.clone(), member)),
                }
            }
            let mut indexed: Vec<(u32, (String, Json))> = Vec::new();
            let mut named: Vec<(String, Json)> = Vec::new();
            for (key, member) in held {
                match index_key(&key) {
                    Some(index) => indexed.push((index, (key, member))),
                    None => named.push((key, member)),
                }
            }
            indexed.sort_by_key(|(index, _)| *index);
            let mut out: Vec<(String, Json)> =
                indexed.into_iter().map(|(_, member)| member).collect();
            out.append(&mut named);
            Json::Object(out)
        }
        other => other.clone(),
    }
}

/// Whether two values hold the same data: members in any order, numbers by
/// value.
pub fn deep_equal(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Null, Json::Null) => true,
        (Json::Bool(a), Json::Bool(b)) => a == b,
        (Json::String(a), Json::String(b)) => a == b,
        (Json::Number(a), Json::Number(b)) => a.as_f64() == b.as_f64(),
        (Json::Array(a), Json::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| deep_equal(a, b))
        }
        (Json::Object(left), Json::Object(_)) => {
            left.len() == b.as_object().map_or(0, <[_]>::len)
                && left
                    .iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| deep_equal(value, other)))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Json {
        Json::parse(text.as_bytes()).unwrap_or(Json::Null)
    }

    #[test]
    fn javascript_orders_index_keys_first_and_keeps_the_last_duplicate() {
        let held = as_javascript(&parse(
            r#"{"b":1.0,"10":true,"a":1e3,"2":null,"01":0,"b":-0,"4294967295":1}"#,
        ));
        assert_eq!(
            held.to_text(),
            r#"{"2":null,"10":true,"b":0,"a":1000,"01":0,"4294967295":1}"#
        );
    }

    #[test]
    fn equality_ignores_member_order_and_number_spelling() {
        assert!(deep_equal(
            &parse(r#"{"a":[1,2.50],"b":null}"#),
            &parse(r#"{"b":null,"a":[1.0,2.5]}"#)
        ));
        assert!(!deep_equal(&parse(r#"{"a":1}"#), &parse(r#"{"a":1,"b":2}"#)));
        assert!(!deep_equal(&parse("[1]"), &parse(r#"{"0":1}"#)));
    }
}
