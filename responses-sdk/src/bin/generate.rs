#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Offline code generation indexes pinned schemas and builds deterministic source"
)]
//! Offline generator for the pinned Responses surface. Fail closed on source drift.
use ferry_rt::Json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    process::Command,
};

type Map<'a> = BTreeMap<&'a str, &'a Json>;
fn obj(j: &Json) -> &[(String, Json)] {
    j.as_object().unwrap()
}
fn array<'a>(j: &'a Json, key: &str) -> &'a [Json] {
    j.get(key)
        .map(|v| v.as_array().unwrap())
        .unwrap_or_default()
}
fn key<'a>(j: &'a Json, k: &str) -> &'a str {
    j.get(k)
        .and_then(Json::as_str)
        .unwrap_or_else(|| panic!("missing {k}"))
}
fn name(o: &Json) -> &str {
    key(o, "$ref")
        .strip_prefix("#/components/schemas/")
        .unwrap()
}
fn visit<'a>(o: &'a Json, refs: &Map<'a>, seen: &mut BTreeSet<&'a str>) {
    match o {
        Json::Array(a) => {
            for child in a {
                visit(child, refs, seen)
            }
        }
        Json::Object(fields) => {
            for (k, v) in fields {
                if k == "$ref" {
                    let r = v.as_str().unwrap();
                    if seen.insert(r) {
                        visit(refs[r], refs, seen);
                    }
                } else {
                    visit(v, refs, seen)
                }
            }
        }
        _ => {}
    }
}
#[derive(Default)]
struct Shape<'a> {
    fields: Map<'a>,
    required: BTreeSet<&'a str>,
}
fn shape<'a>(o: &'a Json, schemas: &Map<'a>) -> Shape<'a> {
    let mut result = Shape::default();
    if o.get("$ref").is_some() {
        result = shape(schemas[name(o)], schemas)
    }
    for base in array(o, "allOf") {
        let s = shape(base, schemas);
        result.fields.extend(s.fields);
        result.required.extend(s.required);
    }
    if let Some(p) = o.get("properties") {
        for (k, v) in obj(p) {
            result.fields.insert(k, v);
        }
    }
    for r in array(o, "required") {
        result.required.insert(r.as_str().unwrap());
    }
    result
}
fn rust(n: &str) -> String {
    let mut s = String::new();
    let mut upper = true;
    for c in n.chars() {
        if !c.is_ascii_alphanumeric() {
            upper = true;
            continue;
        }
        s.push(if upper { c.to_ascii_uppercase() } else { c });
        upper = false;
    }
    s
}
#[path = "generate/fields.rs"]
mod fields;
#[path = "generate/rules.rs"]
mod rules;
use fields::Fields;
fn record(out: &mut String, id: &str, s: &Shape<'_>, schemas: &Map<'_>, fields: &mut Fields) {
    let ty = rust(id);
    write!(out, "record!({ty}, {id:?}, [").unwrap();
    for r in &s.required {
        write!(out, "{r:?},").unwrap();
    }
    write!(out, "]").unwrap();
    for (n, v) in &s.fields {
        let stem = n.replace(['-', '/', '.'], "_");
        let getter = match stem.as_str() {
            "type" | "async" | "static" | "ref" | "move" | "match" => format!("r#{stem}"),
            _ => stem.clone(),
        };
        let arg = fields.parameter(v, schemas, format!("{ty}{}", rust(&stem)));
        let conversion = "wire";
        write!(out, ", {getter} with_{stem} {n:?} ({arg}) {conversion}").unwrap();
    }
    writeln!(out, ");").unwrap();
}
fn method(
    out: &mut String,
    path: &str,
    verb: &str,
    o: &Json,
    schemas: &Map<'_>,
    fields: &mut Fields,
) {
    let beta = path.ends_with("?beta=true");
    let prefix = if beta { "beta_" } else { "" };
    let id = key(o, "operationId");
    let method = match id.strip_prefix(prefix).unwrap() {
        "createResponse" => "create",
        "getResponse" => "retrieve",
        "deleteResponse" => "delete",
        "cancelResponse" => "cancel",
        "listInputItems" => "list_input_items",
        "Getinputtokencounts" => "input_tokens",
        "Compactconversation" => "compact",
        _ => panic!("unmapped operation {id}"),
    };
    let mut args = String::new();
    let mut target = "None";
    let mut query = "Vec::new()";
    let mut betas = "&[]";
    let mut body = "None";
    let mut q = Vec::new();
    let mut checks = String::new();
    for p in array(o, "parameters") {
        let n = key(p, "name");
        let t = key(p.get("schema").unwrap(), "type");
        let rule = format!("{id}/{n}");
        let expr = match key(p, "in") {
            // Rust already guarantees these primitive types.
            "path" | "query"
                if t != "array" && obj(&rules::project(p.get("schema").unwrap())).len() == 1 =>
            {
                String::new()
            }
            "query" => format!(
                "if let Some(value)=&query.{n}{{validate::validate({rule:?},&value.clone().into_json()).map_err(Error::Schema)?;}}"
            ),
            "header" => format!(
                "validate::validate({rule:?},&betas.to_vec().into_json()).map_err(Error::Schema)?;"
            ),
            "path" => format!(
                "validate::validate({rule:?},&response_id.into_json()).map_err(Error::Schema)?;"
            ),
            _ => panic!("unknown location"),
        };
        writeln!(checks, "{expr}").unwrap();
        match (key(p, "in"), n, t) {
            ("path", "response_id", "string") => {
                args.push_str(", response_id:&str");
                target = "Some(response_id)";
            }
            ("header", "openai-beta", "array") => {
                args.push_str(", betas:&[&str]");
                betas = "betas";
            }
            ("query", _, _) => {
                assert!(p.get("style").is_none() && p.get("explode").is_none());
                q.push((n, t))
            }
            _ => panic!("unmapped parameter {n}"),
        }
    }
    if !q.is_empty() {
        let qt = format!("{}Query", rust(&format!("{prefix}{method}")));
        write!(out, "#[derive(Default,Debug,Clone)] pub struct {qt} {{").unwrap();
        for (n, t) in &q {
            let ty = match *t {
                "integer" => "i64",
                "string" => "String",
                "boolean" => "bool",
                "array" => "Vec<String>",
                _ => panic!("query {t}"),
            };
            write!(out, "pub {n}:Option<{ty}>,").unwrap();
        }
        write!(
            out,
            "}} impl {qt} {{fn pairs(self)->Vec<(&'static str,String)>{{let mut pairs=Vec::new();"
        )
        .unwrap();
        for (n, t) in q {
            if t == "array" {
                // The pinned client's query serializer uses arrayFormat=brackets.
                let n_key = format!("{n}%5B%5D");
                write!(
                    out,
                    "for x in self.{n}.unwrap_or_default(){{pairs.push(({n_key:?},x));}}"
                )
                .unwrap();
            } else {
                write!(
                    out,
                    "\nif let Some(x)=self.{n}{{pairs.push(({n:?},x.to_string()));}}"
                )
                .unwrap();
            }
        }
        writeln!(out, "pairs}}}}").unwrap();
        write!(args, ", query:{qt}").unwrap();
        query = "query.pairs()";
    }
    let content = |o: &Json| o.get("content").unwrap().clone();
    if let Some(b) = o.get("requestBody") {
        let c = content(b);
        assert_eq!(obj(&c).len(), 1);
        let b = name(c.get("application/json").unwrap().get("schema").unwrap());
        write!(args, ", body:impl Into<Record<types::{}>>", rust(b)).unwrap();
        body = "Some(body.into().request_body()?)";
    }
    let c = content(o.get("responses").unwrap().get("200").unwrap());
    let result = c.get("application/json").unwrap().get("schema").unwrap();
    let result_ty = if result.get("$ref").is_some() {
        rust(name(result))
    } else {
        let alias = rust(&format!("{prefix}delete_result"));
        record(out, &alias, &shape(result, schemas), schemas, fields);
        alias
    };
    let sse = c.get("text/event-stream").is_some();
    assert_eq!(obj(&c).len(), 1 + usize::from(sse));
    writeln!(
        out,
        "impl<T:Transport> Client<T> {{ /// OpenAPI `{id}`
 pub fn {prefix}{method}(&mut self{args})->Result<Reply<types::{result_ty}>,Error>{{
{checks}self.send({:?},{path:?},{target},{query},{betas},{body},{sse})}} }}",
        verb.to_ascii_uppercase()
    )
    .unwrap();
}
/// Preserve every keyword, example and inline schema, even where the Rust
/// builder has to take JSON. This is a source slice, not a new OpenAPI root.
fn contract(doc: &Json, seen: &BTreeSet<&str>) -> Json {
    let paths = obj(doc.get("paths").unwrap())
        .iter()
        .filter(|(path, _)| path.starts_with("/responses"))
        .cloned()
        .collect();
    let components = ["schemas", "responses"]
        .into_iter()
        .map(|kind| {
            let group = doc.get("components").unwrap().get(kind).unwrap();
            let subset = obj(group)
                .iter()
                .filter(|(name, _)| seen.contains(format!("#/components/{kind}/{name}").as_str()))
                .cloned()
                .collect();
            (kind.into(), Json::Object(subset))
        })
        .collect();
    Json::Object(vec![
        ("paths".into(), Json::Object(paths)),
        ("components".into(), Json::Object(components)),
    ])
}
fn main() {
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap();
    assert!(
        Command::new("shasum")
            .args(["-a", "256", "-c", "inputs.sha256"])
            .status()
            .unwrap()
            .success()
    );
    let doc = Json::parse(&fs::read(".inputs/openapi.json").unwrap()).unwrap();
    let components = doc.get("components").unwrap();
    let schemas: Map = obj(components.get("schemas").unwrap())
        .iter()
        .map(|(k, v)| (k.as_str(), v))
        .collect();
    let mut index = BTreeMap::new();
    for kind in ["schemas", "responses"] {
        for (k, v) in obj(components.get(kind).unwrap()) {
            index.insert(format!("#/components/{kind}/{k}"), v);
        }
    }
    let refs: Map = index.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let mut seen = BTreeSet::new();
    let mut ops = String::new();
    let mut fields = Fields::default();
    let mut count = 0;
    let mut rules = BTreeMap::new();
    let mut routes = BTreeMap::new();
    for (path, row) in obj(doc.get("paths").unwrap()) {
        if path.starts_with("/responses") {
            for (verb, o) in obj(row) {
                routes.insert((path, verb), o);
            }
        }
    }
    for ((path, verb), o) in routes {
        visit(o, &refs, &mut seen);
        method(&mut ops, path, verb, o, &schemas, &mut fields);
        for p in array(o, "parameters") {
            let id = key(o, "operationId");
            let n = key(p, "name");
            assert!(
                rules
                    .insert(
                        format!("{id}/{n}"),
                        rules::project(p.get("schema").unwrap())
                    )
                    .is_none()
            );
        }
        let success = o
            .get("responses")
            .unwrap()
            .get("200")
            .unwrap()
            .get("content")
            .unwrap()
            .get("application/json")
            .unwrap()
            .get("schema")
            .unwrap();
        if success.get("$ref").is_none() {
            let name = if path.ends_with("?beta=true") {
                "BetaDeleteResult"
            } else {
                "DeleteResult"
            };
            assert_eq!(verb, "delete");
            rules.insert(String::from(name), rules::project(success));
        }
        count += 1;
    }
    let mut events = String::new();
    for prefix in ["", "Beta"] {
        let path = format!("#/components/schemas/{prefix}ResponsesWebSocketStreamEvent");
        let (reference, schema) = refs.get_key_value(path.as_str()).unwrap();
        seen.insert(*reference);
        visit(schema, &refs, &mut seen);
        for (root, kind) in [
            ("ResponseStreamEvent", "StreamKind"),
            ("ResponsesClientEvent", "ClientKind"),
            ("ResponsesServerEvent", "ServerKind"),
        ] {
            let root = format!("{prefix}{root}");
            let mut tags = BTreeMap::new();
            let path = format!("#/components/schemas/{root}");
            let (r, node) = refs.get_key_value(path.as_str()).unwrap();
            seen.insert(*r);
            visit(node, &refs, &mut seen);
            for branch in array(node, "anyOf") {
                let s = shape(branch, &schemas);
                let tag = key(s.fields["type"], "const");
                assert!(tags.insert(tag, rust(tag)).is_none());
            }
            writeln!(events, "kinds!({prefix}{kind}, {:?},", root).unwrap();
            for (tag, variant) in &tags {
                writeln!(events, "{variant} => {tag:?},").unwrap();
            }
            writeln!(events, ");").unwrap();
            println!("{root}: {} tags", tags.len());
        }
    }
    let mut out = String::from(
        "// Generated by src/bin/generate.rs. See LICENSE.spec.\nuse super::*;\npub mod types {\nuse super::super::{Json,Error as SdkError};\n",
    );
    let mut names = BTreeSet::new();
    for r in &seen {
        if let Some(id) = r.strip_prefix("#/components/schemas/") {
            assert!(
                rules
                    .insert(String::from(id), rules::project(schemas[id]))
                    .is_none()
            );
            assert!(names.insert(rust(id)), "duplicate Rust name for {id}");
            record(
                &mut out,
                id,
                &shape(schemas[id], &schemas),
                &schemas,
                &mut fields,
            );
        }
    }
    // Inline deletion responses have no component name.
    for line in ops.lines().filter(|l| l.starts_with("record!(")) {
        writeln!(out, "{line}").unwrap();
    }
    out.push_str("}\n");
    out.push_str("pub mod fields { use super::types;\n");
    out.push_str(&fields.code);
    out.push_str("}\n");
    out.push_str(&events);
    for line in ops.lines().filter(|l| !l.starts_with("record!(")) {
        writeln!(out, "{line}").unwrap();
    }
    println!(
        "{count} HTTP operations, {} named schemas, {} other references",
        names.len(),
        seen.len() - names.len()
    );
    let rules_file = "src/rules.json";
    let mut data = String::from("{");
    for (idx, (id, value)) in rules.into_iter().enumerate() {
        if idx != 0 {
            data.push(',');
        }
        write!(data, "\n{id:?}:{}", value.to_text()).unwrap();
    }
    data.push_str("\n}\n");
    let file = "src/generated.rs";
    match std::env::args().nth(1).as_deref() {
        Some("--check") => {
            assert!(
                fs::read_to_string(rules_file).unwrap() == data,
                "stale validation rules"
            );
            assert!(
                fs::read_to_string(file).unwrap() == out,
                "stale generated source"
            );
        }
        Some("--contract") => {
            fs::write(".inputs/contract.json", contract(&doc, &seen).to_bytes()).unwrap()
        }
        None => {
            fs::write(rules_file, data).unwrap();
            fs::write(file, out).unwrap();
        }
        _ => panic!("expected --check or --contract"),
    }
}
