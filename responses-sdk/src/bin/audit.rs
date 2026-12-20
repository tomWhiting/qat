//! Independent accounting of the pinned source sets. No network or generation.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Compare exact sets of pinned declaration names and source locations"
)]
use responses_sdk::{ClientKind, Json, ServerKind, StreamKind, types};
use std::{
    collections::BTreeSet,
    fs,
    process::{Command, ExitCode},
};

#[path = "audit/contract.rs"]
mod contract;
type Names<'a> = BTreeSet<&'a str>;
fn interface<'a>(ts: &'a str, name: &str) -> (&'a str, &'a str) {
    let (prefix, local, end) = if let Some((scope, local)) = name.split_once('.') {
        (
            ts.split_once(&format!("export namespace {scope} {{"))
                .unwrap()
                .1,
            local,
            "\n  }",
        )
    } else {
        (ts, name, "\n}")
    };
    let declaration = format!(
        "\n{}export interface {local} ",
        if name.contains('.') { "  " } else { "" }
    );
    prefix
        .split_once(&declaration)
        .unwrap_or_else(|| panic!("cannot locate {name}"))
        .1
        .split_once(end)
        .unwrap()
        .0
        .split_once('{')
        .unwrap()
}
fn fields<'a>(ts: &'a str, name: &str) -> Names<'a> {
    let (base, body) = interface(ts, name);
    let mut set = if let Some(parent) = base.trim().strip_prefix("extends ") {
        fields(ts, parent)
    } else {
        Names::new()
    };
    for line in body.lines() {
        if let Some((key, _)) = line
            .strip_prefix(if name.contains('.') { "    " } else { "  " })
            .and_then(|s| s.split_once(':'))
        {
            let key = key.trim_end_matches('?');
            if !key.is_empty() && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                set.insert(key);
            }
        }
    }
    set
}
fn tag<'a>(ts: &'a str, name: &str) -> &'a str {
    let (base, body) = interface(ts, name);
    if let Some(parent) = base.trim().strip_prefix("extends ") {
        return tag(ts, parent);
    }
    body.lines()
        .find_map(|line| line.trim().strip_prefix("type: '")?.strip_suffix("';"))
        .unwrap_or_else(|| panic!("no tag for {name}"))
}
fn events(ts: &str, name: &str, expected: &[&str], all: &Json) {
    let decl = ts
        .split_once(&format!("export type {name} ="))
        .unwrap()
        .1
        .split_once(';')
        .unwrap()
        .0;
    let mut seen = Names::new();
    let mut aliases = Names::new();
    for member in decl.split('|').map(str::trim).filter(|m| !m.is_empty()) {
        let t = tag(ts, member);
        if !seen.insert(t) {
            aliases.insert(member);
        }
    }
    assert_eq!(
        seen,
        expected.iter().copied().collect(),
        "{name} tag mismatch"
    );
    // The server union also includes flat streaming errors in the SDK.
    // Check each declaration, including both shapes for that tag.
    let mut alternatives = std::collections::BTreeMap::new();
    for branch in all
        .get(name)
        .unwrap()
        .get("anyOf")
        .unwrap()
        .as_array()
        .unwrap()
    {
        let mut keys = Names::new();
        collect(branch, all, &mut keys, &mut Names::new());
        let tag = contract::lookup(branch, all, "type")
            .unwrap()
            .get("const")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(alternatives.insert(tag, keys).is_none());
    }
    for member in decl.split('|').map(str::trim).filter(|m| !m.is_empty()) {
        let wanted = if member == "ResponsesServerEvent.ResponseWsStreamingError" {
            let mut keys: Names = types::ResponseErrorEvent::FIELDS.iter().copied().collect();
            keys.insert("stream_id");
            keys
        } else {
            alternatives.remove(tag(ts, member)).unwrap()
        };
        assert_eq!(fields(ts, member), wanted, "payload {member}");
    }
    assert!(alternatives.is_empty());
    println!(
        "{name}: {} tags, {} additional shapes",
        seen.len(),
        aliases.len()
    );
}

fn reach<'a>(value: &'a Json, doc: &'a Json, seen: &mut Names<'a>) {
    match value {
        Json::Object(fields) => {
            for (key, v) in fields {
                if key == "$ref" {
                    let r = v.as_str().unwrap();
                    if seen.insert(r) {
                        let target = r
                            .strip_prefix("#/")
                            .unwrap()
                            .split('/')
                            .fold(doc, |obj, k| obj.get(k).unwrap());
                        reach(target, doc, seen);
                    }
                } else {
                    reach(v, doc, seen);
                }
            }
        }
        Json::Array(items) => {
            for v in items {
                reach(v, doc, seen);
            }
        }
        _ => {}
    }
}
fn collect<'a>(schema: &'a Json, all: &'a Json, names: &mut Names<'a>, required: &mut Names<'a>) {
    if let Some(r) = schema.get("$ref") {
        collect(
            all.get(r.as_str().unwrap().rsplit('/').next().unwrap())
                .unwrap(),
            all,
            names,
            required,
        );
    }
    for parent in schema
        .get("allOf")
        .and_then(Json::as_array)
        .unwrap_or_default()
    {
        collect(parent, all, names, required);
    }
    if let Some(props) = schema.get("properties") {
        names.extend(props.as_object().unwrap().iter().map(|(k, _)| k.as_str()));
    }
    for k in schema
        .get("required")
        .and_then(Json::as_array)
        .unwrap_or_default()
    {
        required.insert(k.as_str().unwrap());
    }
}
fn inventory(doc: &Json, source: &str, details: bool) -> usize {
    let schemas = doc.get("components").unwrap().get("schemas").unwrap();
    let mut seen = Names::new();
    let mut operations = 0;
    for (path, row) in doc.get("paths").unwrap().as_object().unwrap() {
        if path.starts_with("/responses") {
            reach(row, doc, &mut seen);
            for (verb, op) in row.as_object().unwrap() {
                let id = op.get("operationId").unwrap().as_str().unwrap();
                assert!(
                    source.contains(&format!("OpenAPI `{id}`"))
                        && source.contains(&format!(
                            "self.send({:?},{path:?},",
                            verb.to_ascii_uppercase()
                        )),
                    "operation {id}"
                );
                operations += 1;
            }
        }
    }
    for root in [
        "ResponsesClientEvent",
        "ResponsesServerEvent",
        "BetaResponsesClientEvent",
        "BetaResponsesServerEvent",
        "ResponsesWebSocketStreamEvent",
        "BetaResponsesWebSocketStreamEvent",
    ] {
        reach(schemas.get(root).unwrap(), doc, &mut seen);
    }
    let mut remaining: Names = seen
        .iter()
        .filter_map(|r| r.strip_prefix("#/components/schemas/"))
        .collect();
    remaining.extend([
        "ResponsesClientEvent",
        "ResponsesServerEvent",
        "BetaResponsesClientEvent",
        "BetaResponsesServerEvent",
        "ResponsesWebSocketStreamEvent",
        "BetaResponsesWebSocketStreamEvent",
    ]);
    let total = remaining.len();
    let mut count = 0;
    let mut dynamic = 0;
    let mut empty = 0;
    for line in source.lines().filter(|s| s.starts_with("record!(")) {
        let id = line.split('"').nth(1).unwrap();
        if matches!(id, "DeleteResult" | "BetaDeleteResult") {
            continue;
        }
        assert!(remaining.remove(id), "duplicate or unexpected record {id}");
        let mut names = Names::new();
        let mut required = Names::new();
        collect(schemas.get(id).unwrap(), schemas, &mut names, &mut required);
        let (head, tail) = line.split_once(']').unwrap();
        let declared: Names = head
            .split_once('[')
            .unwrap()
            .1
            .split('"')
            .skip(1)
            .step_by(2)
            .collect();
        assert_eq!(required, declared, "required {id}");
        let generated: Names = tail.split('"').skip(1).step_by(2).collect();
        assert_eq!(names, generated, "properties {id}");
        count += names.len();
        if names.is_empty() {
            empty += 1;
        }
        for field in tail.split(", ").filter(|s| s.contains("(impl IntoJson)")) {
            dynamic += 1;
            if details {
                println!(
                    "dynamic setter\t#/components/schemas/{id}\t{}",
                    field.split('"').nth(1).unwrap()
                );
            }
        }
    }
    assert!(remaining.is_empty(), "missing {remaining:?}");
    println!(
        "{operations} operations, {total} named schemas, {count} flattened properties, {empty} with no object fields, {dynamic} dynamic setters"
    );
    dynamic
}
fn main() -> ExitCode {
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap();
    assert!(
        Command::new("shasum")
            .args(["-a", "256", "-c", "inputs.sha256"])
            .status()
            .unwrap()
            .success()
    );
    let doc = Json::parse(&fs::read(".inputs/openapi.json").unwrap()).unwrap();
    let src = include_str!("../generated.rs");
    let dynamic = inventory(&doc, src, std::env::args().any(|v| v == "--details"));
    contract::verify(&doc, src, std::env::args().any(|v| v == "--details"));
    let ts = fs::read_to_string(".inputs/responses.ts").unwrap();
    let items = fs::read_to_string(".inputs/input-items.ts").unwrap();
    let tokens = fs::read_to_string(".inputs/input-tokens.ts").unwrap();
    for (source, name, generated) in [
        (
            &ts,
            "ResponseCreateParamsBase",
            types::CreateResponse::FIELDS,
        ),
        (&ts, "Response", types::Response::FIELDS),
        (&ts, "ResponseUsage", types::ResponseUsage::FIELDS),
        (
            &ts,
            "ResponseCompactParams",
            types::CompactResponseMethodPublicBody::FIELDS,
        ),
        (&ts, "CompactedResponse", types::CompactResource::FIELDS),
        (&items, "ResponseItemList", types::ResponseItemList::FIELDS),
        (
            &tokens,
            "InputTokenCountResponse",
            types::TokenCountsResource::FIELDS,
        ),
        (
            &tokens,
            "InputTokenCountParams",
            types::TokenCountsBody::FIELDS,
        ),
    ] {
        let observed = fields(source, name);
        let mut expected: Names = generated.iter().copied().collect();
        if name == "InputTokenCountParams" {
            assert!(expected.remove("access_programs"));
            println!("{name}: access_programs present only in OpenAPI, preserved");
        }
        assert_eq!(observed, expected, "{name} fields");
        println!("{name}: {} shared fields", observed.len());
    }
    let all = doc.get("components").unwrap().get("schemas").unwrap();
    events(&ts, "ResponseStreamEvent", StreamKind::TAGS, all);
    events(&ts, "ResponsesClientEvent", ClientKind::TAGS, all);
    events(&ts, "ResponsesServerEvent", ServerKind::TAGS, all);
    if dynamic > 0 && !std::env::args().any(|v| v == "--inventory") {
        eprintln!(
            "INCOMPLETE: {dynamic} dynamic setters. Use --details to locate them. The audit checks the pinned schema and selected TypeScript declarations."
        );
        return ExitCode::FAILURE;
    }
    println!(
        "Pinned schema checks passed. TypeScript execution and live transport are outside this audit."
    );
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[should_panic(expected = "properties Test")]
    fn missing_field_disproves_coverage() {
        let input=Json::parse(br##"{"paths":{"/responses":{"get":{"operationId":"test","$ref":"#/components/schemas/Test"}}},"components":{"schemas":{"Test":{"properties":{"missing":{"type":"string"}}},"ResponsesClientEvent":{},"ResponsesServerEvent":{},"BetaResponsesClientEvent":{},"BetaResponsesServerEvent":{},"ResponsesWebSocketStreamEvent":{},"BetaResponsesWebSocketStreamEvent":{}}}}"##).unwrap();
        inventory(
            &input,
            "OpenAPI `test` self.send(\"GET\",\"/responses\",\nrecord!(Test, \"Test\", []);",
            false,
        );
    }
    #[test]
    #[should_panic(expected = "tag mismatch")]
    fn missing_tag_disproves_coverage() {
        events(
            "export type Events = One;\nexport interface One {\n  type: 'gone';\n}",
            "Events",
            &[],
            &Json::Null,
        );
    }
}
