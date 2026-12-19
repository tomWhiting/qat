//! Facts for the report: everything the generator decided, with the evidence
//! for each decision, as one JSON document. The report tool reads this and
//! nothing else, so what it says can be checked against this file.

use std::collections::HashMap;

use ferry_rt::Json;

use crate::emit::Emitted;
use crate::facts::{DefBody, Facts, Operation};
use crate::lower::{Item, ItemBody, R};
use crate::text::cmp_utf16;
use crate::value::{Object, num, opt, or_null, strings, text};

fn refs(r: &R, out: &mut Vec<String>) {
    match r {
        R::Item(key) => {
            if !out.contains(key) {
                out.push(key.clone());
            }
        }
        R::Prim(_) => {}
        R::Vec(of) | R::Map(of) | R::Nullable(of) | R::Box(of) => refs(of, out),
    }
}

/// One value per line inside each top-level list, so a change shows as
/// changed lines.
pub fn ledger_text(ledger: &[(String, Json)]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (key, value) in ledger {
        let key = text(key).to_text();
        match value.as_array().filter(|items| !items.is_empty()) {
            Some(items) => {
                let lines: Vec<String> = items.iter().map(Json::to_text).collect();
                parts.push(format!("{key}:[\n{}\n]", lines.join(",\n")));
            }
            None => parts.push(format!("{key}:{}", value.to_text())),
        }
    }
    format!("{{\n{}\n}}\n", parts.join(",\n"))
}

/// A path as it is spelled in a method body or a specification, without what
/// fills its positions: placeholders become `{}`, quotes go, and a query
/// suffix on the last line goes.
fn path_shape(path: &str) -> String {
    let chars: Vec<char> = path.chars().collect();
    let mut shaped = String::with_capacity(path.len());
    let mut at = 0;
    while at < chars.len() {
        let open = match chars[at] {
            '$' if chars.get(at + 1) == Some(&'{') => Some(at + 2),
            '{' => Some(at + 1),
            _ => None,
        };
        let close = open.and_then(|from| chars[from..].iter().position(|ch| *ch == '}'));
        match (open, close) {
            (Some(from), Some(len)) => {
                shaped.push_str("{}");
                at = from + len + 1;
            }
            _ => {
                if !matches!(chars[at], '`' | '\'' | '"') {
                    shaped.push(chars[at]);
                }
                at += 1;
            }
        }
    }
    let line_end = |ch: char| matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    let last_line = shaped.rfind(line_end).map_or(0, |at| {
        at + shaped[at..].chars().next().map_or(1, char::len_utf8)
    });
    if let Some(query) = shaped[last_line..].find('?') {
        shaped.truncate(last_line + query);
    }
    shaped
}

/// The reconciled specification, as the ledger reads it.
struct Spec<'a> {
    ops: &'a [Json],
    /// Specification operations by id.
    by_id: HashMap<&'a str, &'a Json>,
    joins: Option<&'a Json>,
}

impl<'a> Spec<'a> {
    fn new(reconciled: Option<&'a Json>) -> Spec<'a> {
        let ops = reconciled
            .and_then(|r| r.get("specOps"))
            .and_then(Json::as_array)
            .unwrap_or(&[]);
        let mut by_id = HashMap::new();
        for op in ops {
            if let Some(id) = op.get("id").and_then(Json::as_str) {
                by_id.insert(id, op);
            }
        }
        Spec {
            ops,
            by_id,
            joins: reconciled.and_then(|r| r.get("ops")),
        }
    }
}

fn operation(facts: &Facts, emitted: &Emitted<'_>, spec: &Spec<'_>, op: &Operation) -> Json {
    let outcome = emitted.ops.iter().find(|outcome| outcome.id == op.id);
    let probe = facts.observations.ops.get(&op.id);
    let join = spec.joins.and_then(|joins| joins.get(&op.id));
    let matched = join
        .and_then(|join| join.get("spec"))
        .and_then(Json::as_str)
        .filter(|id| !id.is_empty())
        .and_then(|id| spec.by_id.get(id));
    let mut references: Vec<String> = Vec::new();
    let frames = probe.map_or(&[][..], |probe| &probe.stack);
    for frame in frames
        .iter()
        .filter(|frame| !frame.file.contains("node_modules"))
        .take(8)
    {
        references.push(if frame.function.is_empty() {
            format!("{}:{}", frame.file, frame.line)
        } else {
            format!("{}:{} {}", frame.file, frame.line, frame.function)
        });
    }
    for call in op.calls.iter().filter(|call| call.target.is_some()).take(8) {
        if let Some(target) = &call.target {
            references.push(format!(
                "{}:{} {}",
                target.file,
                target.line,
                call.target_name.as_deref().unwrap_or(&call.callee)
            ));
        }
    }
    let mut distinct: Vec<String> = Vec::new();
    for reference in references {
        if !distinct.contains(&reference) {
            distinct.push(reference);
        }
    }
    // With no observed request, the path text in the method body still points
    // at the specification.
    let mut guesses: Vec<Json> = Vec::new();
    if outcome.is_none_or(|outcome| outcome.endpoint.is_none()) {
        let shapes: Vec<String> = op.literals.iter().map(|text| path_shape(text)).collect();
        for candidate in spec.ops {
            let path = candidate.get("path").and_then(Json::as_str).unwrap_or("");
            if shapes.contains(&path_shape(path)) {
                guesses.push(
                    Object::new()
                        .put_some("id", candidate.get("id").cloned())
                        .put_some("pointer", candidate.get("pointer").cloned())
                        .done(),
                );
            }
        }
    }
    let mut roots: Vec<String> = Vec::new();
    if let Some(outcome) = outcome {
        for r in &outcome.arg_types {
            refs(r, &mut roots);
        }
        if let Some(output) = &outcome.output {
            refs(output, &mut roots);
        }
    }
    let inputs: Vec<Json> = outcome
        .map_or(&[][..], |outcome| &outcome.inputs)
        .iter()
        .map(|input| {
            Object::new()
                .put("name", text(&input.name))
                .put("disposition", text(input.disposition))
                .put("why", opt(input.why.as_deref()))
                .put("placements", strings(&input.placements))
                .done()
        })
        .collect();
    let params: Vec<Json> = op
        .params
        .iter()
        .map(|param| {
            Object::new()
                .put("name", text(&param.name))
                .place(Some(&param.loc))
                .done()
        })
        .collect();
    let aliases: Vec<String> = op.aliases.iter().map(|alias| alias.join(".")).collect();
    let literals: Vec<&String> = op.literals.iter().take(6).collect();
    Object::new()
        .put("id", text(&op.id))
        .put("symbol", text(&format!("{}.{}", op.owner, op.method)))
        .place(Some(&op.loc))
        .put("overloads", num(op.overloads))
        .put_some("inherited", op.inherited.as_deref().map(text))
        .put_some("deprecated", op.deprecated.then_some(Json::Bool(true)))
        .put("aliases", strings(&aliases))
        .put(
            "endpoint",
            opt(outcome.and_then(|outcome| outcome.endpoint.as_deref())),
        )
        .put("literals", strings(&literals))
        .put(
            "rust",
            opt(outcome.and_then(|outcome| outcome.rust.as_deref())),
        )
        .put("request", text(outcome.map_or("gap", |o| o.request)))
        .put(
            "requestWhy",
            opt(outcome.and_then(|outcome| outcome.request_why.as_deref())),
        )
        .put("response", text(outcome.map_or("none", |o| o.response)))
        .put(
            "responseWhy",
            opt(outcome.and_then(|outcome| outcome.response_why.as_deref())),
        )
        .put("inputs", Json::Array(inputs))
        .put("params", Json::Array(params))
        .put(
            "notes",
            strings(outcome.map_or(&[][..], |outcome| &outcome.notes)),
        )
        .put(
            "spec",
            match matched {
                Some(matched) => Object::new()
                    .put_some("id", matched.get("id").cloned())
                    .put_some("pointer", matched.get("pointer").cloned())
                    .done(),
                None => Json::Null,
            },
        )
        .put("specWhy", or_null(join.and_then(|join| join.get("why"))))
        .put(
            "specCandidates",
            join.and_then(|join| join.get("candidates"))
                .cloned()
                .unwrap_or(Json::Array(Vec::new())),
        )
        .put("specByPathText", Json::Array(guesses))
        .put("references", strings(&distinct))
        .put("roots", strings(&roots))
        .done()
}

fn item(item: &Item) -> Json {
    let mut members: Vec<Json> = Vec::new();
    let mut reach: Vec<String> = Vec::new();
    let variant = |name: &str, rust: &str| {
        Object::new()
            .put("name", text(name))
            .put("kind", text("variant"))
            .put("rust", text(rust))
            .done()
    };
    match &item.body {
        ItemBody::Struct { fields } => {
            for f in fields {
                let kind = if f.literal.is_some() {
                    "literal"
                } else if f.flag.is_some() {
                    "flag"
                } else {
                    "field"
                };
                members.push(
                    Object::new()
                        .put("name", text(&f.wire))
                        .put("kind", text(kind))
                        .put("rust", text(&f.rust))
                        .put("optional", Json::Bool(f.optional))
                        .put("def", opt(f.def.as_deref()))
                        .put_some("line", f.loc.as_ref().map(|loc| num(loc.line)))
                        .done(),
                );
                refs(&f.ty, &mut reach);
            }
        }
        ItemBody::Strings { values, .. } => {
            for (value, rust) in values {
                members.push(
                    Object::new()
                        .put("name", text(value))
                        .put("kind", text("value"))
                        .put("rust", text(rust))
                        .done(),
                );
            }
        }
        ItemBody::Tagged { variants, .. } => {
            for v in variants {
                members.push(variant(&v.values.join("|"), &v.variant));
                refs(&v.ty, &mut reach);
            }
        }
        ItemBody::Kinds { variants } => {
            for v in variants {
                members.push(variant(v.kind, v.variant));
                refs(&v.ty, &mut reach);
            }
        }
    }
    let mut path = item.module.clone();
    path.push(item.name.clone());
    Object::new()
        .put("key", text(&item.key))
        .put("kind", text(item.body.k()))
        .put("rust", text(&format!("types::{}", path.join("::"))))
        .put("origin", text(&item.origin))
        .put("def", opt(item.def.as_deref()))
        .place(item.loc.as_ref())
        .put("members", Json::Array(members))
        .put("refs", strings(&reach))
        .done()
}

fn defs(facts: &Facts, emitted: &Emitted<'_>) -> Vec<Json> {
    let mut defs: Vec<_> = facts.inventory.defs.values().iter().collect();
    defs.sort_by(|a, b| cmp_utf16(&a.id, &b.id));
    defs.into_iter()
        .map(|def| {
            let class = matches!(def.body, DefBody::Class { .. });
            let state = if emitted.types.has(&def.id) {
                "item"
            } else if emitted.types.reached.contains(&def.id) {
                if class { "opaque" } else { "inlined" }
            } else if class {
                "class"
            } else {
                "unreached"
            };
            let members = match &def.body {
                DefBody::Object { fields, .. } | DefBody::Class { fields, .. } => fields.len(),
                DefBody::Enum { members } => members.len(),
                DefBody::Alias(_) => 0,
            };
            let mut out = Object::new()
                .put("id", text(&def.id))
                .put("name", text(&def.name))
                .put("kind", text(def.body.k()))
                .put("state", text(state))
                .put("members", num(members as u64));
            if let DefBody::Class {
                lineage, stream, ..
            } = &def.body
            {
                out = out
                    .put("lineage", strings(lineage))
                    .put("stream", Json::Bool(stream.is_some()));
            }
            out.place(Some(&def.loc)).done()
        })
        .collect()
}

/// The ledger, as its top-level members in order.
pub fn build(
    facts: &Facts,
    emitted: &Emitted<'_>,
    reconciled: Option<&Json>,
    provenance: &[String],
) -> Vec<(String, Json)> {
    let api = &facts.api;
    let flag = match facts.overlay.as_deref().filter(|name| !name.is_empty()) {
        Some(overlay) => format!(" --overlay {overlay}"),
        None => String::new(),
    };
    let inventory = &facts.inventory;
    let observed = facts.observations.api.as_ref();
    let spec = Spec::new(reconciled);
    let list = |key: &str| -> &[Json] {
        reconciled
            .and_then(|r| r.get(key))
            .and_then(Json::as_array)
            .unwrap_or(&[])
    };

    let mut items: Vec<&Item> = emitted.types.items().iter().collect();
    items.sort_by(|a, b| cmp_utf16(&a.key, &b.key));
    let type_notes = emitted.types.notes.iter().map(|note| {
        Object::new()
            .put("kind", text(note.kind))
            .put("owner", text(&note.owner))
            .put("def", opt(note.def.as_deref()))
            .put("field", opt(note.field.as_deref()))
            .put("op", opt(note.op.as_deref()))
            .put("why", text(&note.why))
            .place(note.loc.as_ref())
            .done()
    });
    let joined = spec.joins.and_then(Json::as_object).unwrap_or(&[]);
    let spec_operations = spec.ops.iter().map(|op| {
        let id = op.get("id");
        let sdk: Vec<&str> = joined
            .iter()
            .filter(|(_, join)| id.is_some() && join.get("spec") == id)
            .map(|(sdk, _)| sdk.as_str())
            .collect();
        Object::new()
            .put_some("id", id.cloned())
            .put_some("pointer", op.get("pointer").cloned())
            .put("operationId", or_null(op.get("operationId")))
            .put("sdk", strings(&sdk))
            .done()
    });
    let spec_items = list("items").iter().map(|item| {
        let matched = item.get("matched").is_some_and(|m| !m.is_null());
        Json::Array(vec![
            or_null(item.get("kind")),
            or_null(item.get("pointer")),
            num(u64::from(matched)),
        ])
    });
    let disagreements = list("disagreements").iter().map(|d| {
        let sdk = |key: &str| or_null(d.get("sdk").and_then(|sdk| sdk.get(key)));
        Object::new()
            .put_some("kind", d.get("kind").cloned())
            .put("def", sdk("def"))
            .put("field", sdk("field"))
            .put("op", sdk("op"))
            .put("spec", or_null(d.get("spec")))
            .put_some("detail", d.get("detail").cloned())
            .done()
    });

    let commands = Object::new()
        .put(
            "reproduce",
            text(&format!(
                "node gen/cli.ts explain {api} <operation id>{flag}"
            )),
        )
        .put(
            "regenerate",
            text(&format!("node gen/cli.ts check {api}{flag}")),
        )
        .put(
            "report",
            text(&format!(
                "cargo run --manifest-path report/Cargo.toml -- out/{api}"
            )),
        )
        .done();
    let client = Object::new()
        .put("name", text(&inventory.client.name))
        .place(Some(&inventory.client.loc))
        .put("origin", opt(observed.map(|api| api.origin.as_str())))
        .put("reference", opt(observed.map(|api| api.reference.as_str())))
        .put(
            "environment",
            strings(observed.map_or(&[][..], |api| &api.environment_variables)),
        )
        .done();
    let error_classes = emitted.error_classes.iter().map(|(status, class)| {
        Object::new()
            .put("status", num(*status))
            .put("class", text(class))
            .done()
    });
    let excluded = emitted.excluded_headers.iter().map(|(name, why)| {
        Object::new()
            .put("name", text(name))
            .put("why", text(why))
            .done()
    });
    let config = emitted.config.iter().map(|entry| {
        Object::new()
            .put("name", text(&entry.name))
            .put("disposition", text(entry.disposition))
            .put("why", opt(entry.why.as_deref()))
            .put("rust", opt(entry.rust.as_deref()))
            .done()
    });
    let exports = inventory.exports.iter().map(|export| {
        Object::new()
            .put("name", text(&export.name))
            .put("kind", text(&export.kind))
            .put("def", opt(export.def.as_deref()))
            .put("file", text(&export.loc.file))
            .put("line", num(export.loc.line))
            .done()
    });
    let properties = inventory.client.properties.iter().map(|property| {
        Object::new()
            .put("path", text(&property.path.join(".")))
            .put("note", opt(property.note.as_deref()))
            .put("file", text(&property.loc.file))
            .put("line", num(property.loc.line))
            .done()
    });
    let operations = inventory
        .operations
        .iter()
        .map(|op| operation(facts, emitted, &spec, op));

    let array = |values: &mut dyn Iterator<Item = Json>| Json::Array(values.collect());
    let members: Vec<(&str, Json)> = vec![
        ("api", text(api)),
        ("provenance", strings(provenance)),
        ("commands", commands),
        ("client", client),
        ("successRule", text(&emitted.success_rule)),
        ("errorClasses", Json::Array(error_classes.collect())),
        (
            "retried",
            Json::Array(emitted.retried.iter().map(|status| num(*status)).collect()),
        ),
        ("excludedHeaders", Json::Array(excluded.collect())),
        ("config", Json::Array(config.collect())),
        ("diagnostics", inventory.diagnostics.clone()),
        ("operations", Json::Array(operations.collect())),
        ("items", array(&mut items.into_iter().map(item))),
        ("typeNotes", Json::Array(type_notes.collect())),
        ("defs", Json::Array(defs(facts, emitted))),
        ("exports", Json::Array(exports.collect())),
        ("properties", Json::Array(properties.collect())),
        (
            "specDocument",
            or_null(reconciled.and_then(|r| r.get("document"))),
        ),
        ("specOperations", Json::Array(spec_operations.collect())),
        ("specItems", Json::Array(spec_items.collect())),
        ("disagreements", Json::Array(disagreements.collect())),
    ];
    members
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::path_shape;

    #[test]
    fn path_shapes_drop_placeholders_quotes_and_queries() {
        assert_eq!(path_shape("`/emails/${id}/cancel`"), "/emails/{}/cancel");
        assert_eq!(path_shape("/v1/messages/{message_id}?beta=true"), "/v1/messages/{}");
        assert_eq!(path_shape("'/a?b'\n/c"), "/a?b\n/c");
        assert_eq!(path_shape("/open/{never"), "/open/{never");
    }
}
