//! What the reconciliation tests share: the fixture and ways to read a
//! reconciled value.

#![expect(dead_code, reason = "each test file uses its own part of these helpers")]

use std::path::PathBuf;

use ferry_rt::Json;

/// A facts directory under `tests/data`.
pub fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

pub fn read(name: &str, file: &str) -> Vec<u8> {
    let path = data(name).join(file);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

pub fn parse(bytes: &[u8]) -> Json {
    Json::parse(bytes).unwrap_or_else(|error| panic!("{} at byte {}", error.message, error.offset))
}

/// The fixture: a small specification and the facts of an SDK for it, as
/// the TypeScript tests build them.
pub struct Fixture {
    pub spec: Vec<u8>,
    pub facts: Json,
}

impl Fixture {
    pub fn load() -> Self {
        Self { spec: read("things", "spec.json"), facts: parse(&read("things", "facts.json")) }
    }

    pub fn reconcile_with(&self, spec: &[u8]) -> Result<Json, ferry_reconcile::Error> {
        ferry_reconcile::reconcile(spec, at(&self.facts, &["inventory"]), at(&self.facts, &["observations"]))
    }

    pub fn reconcile(&self) -> Json {
        self.reconcile_with(&self.spec).expect("the fixture reconciles")
    }
}

/// The fixture reconciled.
pub fn run() -> Json {
    Fixture::load().reconcile()
}

/// The id of a definition in the fixture.
pub fn id(name: &str) -> String {
    format!("src/things.ts#{name}")
}

/// A member of an object by name or an element of an array by number, when
/// there is one.
pub fn get<'a>(value: &'a Json, segment: &str) -> Option<&'a Json> {
    match value {
        Json::Array(items) => items.get(segment.parse::<usize>().ok()?),
        _ => value.get(segment),
    }
}

/// The value at a path of members, which must exist.
pub fn at<'a>(value: &'a Json, path: &[&str]) -> &'a Json {
    path.iter().fold(value, |current, segment| {
        get(current, segment).unwrap_or_else(|| panic!("no {segment} in {path:?}"))
    })
}

/// The value at a path of members, when every member exists.
pub fn maybe<'a>(value: &'a Json, path: &[&str]) -> Option<&'a Json> {
    path.iter().try_fold(value, |current, segment| get(current, segment))
}

pub fn text<'a>(value: &'a Json, path: &[&str]) -> &'a str {
    at(value, path).as_str().unwrap_or_else(|| panic!("{path:?} is not a string"))
}

pub fn flag(value: &Json, path: &[&str]) -> bool {
    at(value, path).as_bool().unwrap_or_else(|| panic!("{path:?} is not a boolean"))
}

pub fn list<'a>(value: &'a Json, path: &[&str]) -> &'a [Json] {
    at(value, path).as_array().unwrap_or_else(|| panic!("{path:?} is not an array"))
}

pub fn keys(value: &Json) -> Vec<&str> {
    value.as_object().expect("an object").iter().map(|(key, _)| key.as_str()).collect()
}

/// The strings of an array of strings.
pub fn texts<'a>(value: &'a Json, path: &[&str]) -> Vec<&'a str> {
    list(value, path).iter().map(|item| item.as_str().expect("a string")).collect()
}

/// A member as text, or nothing when it is absent.
pub fn member<'a>(value: &'a Json, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Json::as_str)
}

/// Disagreements of a kind at a specification pointer.
pub fn find<'a>(reconciled: &'a Json, kind: &str, spec: &str) -> Vec<&'a Json> {
    disagreements(reconciled, |d| member(d, "kind") == Some(kind) && member(d, "spec") == Some(spec))
}

pub fn disagreements<'a>(reconciled: &'a Json, keep: impl Fn(&Json) -> bool) -> Vec<&'a Json> {
    list(reconciled, &["disagreements"]).iter().filter(|d| keep(d)).collect()
}

/// The SDK side of a disagreement, by member.
pub fn sdk<'a>(disagreement: &'a Json, key: &str) -> Option<&'a str> {
    disagreement.get("sdk").and_then(|sdk| member(sdk, key))
}

pub fn detail(disagreement: &Json) -> &str {
    text(disagreement, &["detail"])
}

/// The specification item at a pointer.
pub fn item<'a>(reconciled: &'a Json, pointer: &str) -> &'a Json {
    list(reconciled, &["items"])
        .iter()
        .find(|item| member(item, "pointer") == Some(pointer))
        .unwrap_or_else(|| panic!("no item at {pointer}"))
}

pub fn matched(reconciled: &Json, pointer: &str) -> bool {
    item(reconciled, pointer).get("matched").is_some()
}

/// The specification operation with an id.
pub fn spec_op<'a>(reconciled: &'a Json, id: &str) -> &'a Json {
    list(reconciled, &["specOps"])
        .iter()
        .find(|op| member(op, "id") == Some(id))
        .unwrap_or_else(|| panic!("no operation {id}"))
}
