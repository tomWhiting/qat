//! The reconciled value as JSON, with members in the order the reference
//! writes them.

use std::rc::Rc;

use ferry_rt::Json;

use crate::js;
use crate::operations::OpJoin;
use crate::spec::{Constraint, SpecItem, SpecOp};
use crate::walk::{Disagreement, Reconciler, Where};

pub struct Document {
    pub title: String,
    pub version: String,
    pub openapi: String,
    pub servers: Vec<String>,
}

fn text(value: &str) -> Json {
    Json::String(value.to_owned())
}

fn texts<S: AsRef<str>>(values: &[S]) -> Json {
    Json::Array(values.iter().map(|value| text(value.as_ref())).collect())
}

/// An object with the given members, written in the order given.
struct Record(Vec<(String, Json)>);

impl Record {
    fn new() -> Self {
        Record(Vec::new())
    }

    fn with(mut self, key: &str, value: Json) -> Self {
        self.0.push((key.to_owned(), value));
        self
    }

    /// Adds a member only when there is a value for it.
    fn maybe(self, key: &str, value: Option<Json>) -> Self {
        match value {
            Some(value) => self.with(key, value),
            None => self,
        }
    }

    fn done(self) -> Json {
        Json::Object(self.0)
    }
}

/// An object keyed by arbitrary names, in the order an object lists them.
fn keyed(members: Vec<(String, Json)>) -> Json {
    Json::Object(js::object_order(members))
}

fn content(media: &[(String, String)]) -> Json {
    keyed(
        media
            .iter()
            .map(|(name, pointer)| (name.clone(), text(pointer)))
            .collect(),
    )
}

fn spec_op(op: &SpecOp) -> Json {
    let params = op
        .params
        .iter()
        .map(|param| {
            Record::new()
                .with("name", text(&param.name))
                .with("in", text(&param.location))
                .with("required", Json::Bool(param.required))
                .with("pointer", text(&param.pointer))
                .with("deprecated", Json::Bool(param.deprecated))
                .maybe("schema", param.schema.as_deref().map(text))
                .done()
        })
        .collect();
    let responses = op
        .responses
        .iter()
        .map(|response| {
            Record::new()
                .with("status", text(&response.status))
                .with("pointer", text(&response.pointer))
                .with("content", content(&response.content))
                .with("headers", texts(&response.headers))
                .done()
        })
        .collect();
    let body = op.body.as_ref().map(|body| {
        Record::new()
            .with("required", Json::Bool(body.required))
            .with("pointer", text(&body.pointer))
            .with("content", content(&body.content))
            .done()
    });
    Record::new()
        .with("id", text(&op.id))
        .with("method", text(&op.method))
        .with("path", text(&op.path))
        .with("pointer", text(&op.pointer))
        .with("deprecated", Json::Bool(op.deprecated))
        .with("params", Json::Array(params))
        .with("responses", Json::Array(responses))
        .maybe("operationId", op.operation_id.as_deref().map(text))
        .maybe("summary", op.summary.as_deref().map(text))
        .maybe("body", body)
        .done()
}

fn op_join(join: &OpJoin) -> Json {
    let params = join
        .params
        .iter()
        .map(|(source, pointer)| {
            Record::new()
                .with("source", texts(source))
                .with("pointer", text(pointer))
                .done()
        })
        .collect();
    Record::new()
        .with("candidates", texts(&join.candidates))
        .with("params", Json::Array(params))
        .maybe("why", join.why.as_deref().map(text))
        .maybe("spec", join.spec.as_deref().map(text))
        .done()
}

fn constraints(list: &[Rc<Constraint>]) -> Json {
    let entries = list.iter().map(|constraint| {
        Record::new()
            .with("keyword", text(constraint.keyword))
            .with("value", constraint.value.clone())
            .with("pointer", text(&constraint.pointer))
            .done()
    });
    Json::Array(entries.collect())
}

/// The SDK side of a finding, members in the order they were set.
fn place(place: &Where) -> Json {
    let field = place.field.as_deref().map(text);
    let mut record = Record::new();
    if place.field_first {
        record = record.maybe("field", field.clone());
    }
    record = record
        .maybe("def", place.def.as_deref().map(text))
        .maybe("op", place.op.as_deref().map(text));
    if !place.field_first {
        record = record.maybe("field", field);
    }
    record.done()
}

fn disagreement(entry: &Disagreement) -> Json {
    Record::new()
        .with("kind", text(entry.kind))
        .with("detail", text(&entry.detail))
        .maybe("sdk", entry.sdk.as_ref().map(place))
        .maybe("spec", entry.spec.as_deref().map(text))
        .done()
}

fn item(item: &SpecItem) -> Json {
    let matched = item.matched.as_ref().map(|matched| {
        Record::new()
            .maybe("def", matched.def.as_deref().map(text))
            .maybe("field", matched.field.as_deref().map(text))
            .maybe("op", matched.op.as_deref().map(text))
            .maybe("source", matched.source.as_deref().map(texts))
            .done()
    });
    Record::new()
        .with("kind", text(item.kind))
        .with("pointer", text(&item.pointer))
        .with("label", text(&item.label))
        .maybe("matched", matched)
        .done()
}

pub fn reconciled(
    document: &Document,
    spec_ops: &[SpecOp],
    ops: Vec<(String, OpJoin)>,
    unmatched: &[&str],
    rec: &Reconciler<'_>,
) -> Json {
    let mut ids: Vec<&String> = rec.joins.keys().collect();
    ids.sort_by(|a, b| js::compare(a, b));
    let joins = ids
        .into_iter()
        .map(|id| {
            let join = &rec.joins[id];
            let fields = join
                .fields
                .iter()
                .map(|(name, field)| {
                    let value = Record::new()
                        .with("spec", texts(&field.spec))
                        .with("integer", Json::Bool(field.integer))
                        .with("constraints", constraints(&field.constraints))
                        .done();
                    (name.to_owned(), value)
                })
                .collect();
            let value = Record::new()
                .with("schemas", texts(&join.schemas))
                .with("fields", keyed(fields))
                .with("constraints", constraints(&join.constraints))
                .done();
            (id.clone(), value)
        })
        .collect();
    let header = Record::new()
        .with("title", text(&document.title))
        .with("version", text(&document.version))
        .with("openapi", text(&document.openapi))
        .with("servers", texts(&document.servers))
        .done();
    Record::new()
        .with("document", header)
        .with(
            "specOps",
            Json::Array(spec_ops.iter().map(spec_op).collect()),
        )
        .with(
            "ops",
            keyed(
                ops.iter()
                    .map(|(id, join)| (id.clone(), op_join(join)))
                    .collect(),
            ),
        )
        .with("unmatchedSpecOps", texts(unmatched))
        .with("joins", keyed(joins))
        .with(
            "disagreements",
            Json::Array(rec.disagreements.iter().map(disagreement).collect()),
        )
        .with("items", Json::Array(rec.items.iter().map(item).collect()))
        .done()
}
