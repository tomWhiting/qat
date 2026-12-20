//! Emit a Rust crate from the inventory, the observed behaviour and the
//! reconciled specification. Each operation becomes a request builder and a
//! response interpreter with no I/O between them. What cannot be generated
//! faithfully is left out and recorded, never approximated.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ferry_rt::Json;

use crate::facts::{
    ApiFacts, Binding, Facts, Inventory, Literal, Operation, PathPart, Placement, RequestModel,
    ResultModel, Transfer, TypeRef,
};
use crate::lower::{Ctx, Mutation, R, RustTypes, Widen, variants_of};
use crate::operation::{OpText, operation};
use crate::render::{Entry, module_tree, render};
use crate::text::{calm, module_of, pascal, rs, snake};

/// What became of one input of an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputOutcome {
    /// Parameter name then member, as a caller names it.
    pub name: String,
    /// generated, no-effect, refused or excluded.
    pub disposition: &'static str,
    pub why: Option<String>,
    pub placements: Vec<String>,
}

/// How the generated result relates to what the SDK method returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Project {
    Whole,
    Member(String),
    Fields {
        names: Vec<String>,
        ignore: Vec<String>,
    },
}

/// What became of one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpOutcome {
    pub id: String,
    /// Rust module path under the crate, when anything was generated.
    pub rust: Option<String>,
    pub endpoint: Option<String>,
    /// generated or gap.
    pub request: &'static str,
    pub request_why: Option<String>,
    /// generated, stream, raw, gap or none.
    pub response: &'static str,
    pub response_why: Option<String>,
    pub inputs: Vec<InputOutcome>,
    pub notes: Vec<String>,
    /// Keys of the Rust items the operation reaches.
    pub items: Vec<String>,
    /// Lowered argument types, in order.
    pub arg_types: Vec<R>,
    /// Lowered result or stream item type.
    pub output: Option<R>,
    pub project: Option<Project>,
}

impl OpOutcome {
    pub fn new(id: &str) -> OpOutcome {
        OpOutcome {
            id: id.to_owned(),
            rust: None,
            endpoint: None,
            request: "gap",
            request_why: None,
            response: "none",
            response_why: None,
            inputs: Vec::new(),
            notes: Vec::new(),
            items: Vec::new(),
            arg_types: Vec::new(),
            output: None,
            project: None,
        }
    }
}

/// What became of one input of the client constructor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigOutcome {
    pub name: String,
    /// generated, no-effect or gap.
    pub disposition: &'static str,
    pub why: Option<String>,
    pub rust: Option<String>,
}

/// A constructor input that became a member of the generated `Config`.
#[derive(Debug, Clone)]
pub struct ConfigField {
    pub rust: String,
    pub required: bool,
    pub placement: Placement,
    /// Index of the binding it came from.
    binding: usize,
}

pub struct Emitted<'a> {
    pub files: BTreeMap<String, String>,
    pub ops: Vec<OpOutcome>,
    pub types: RustTypes<'a>,
    pub config: Vec<ConfigOutcome>,
    /// Header name and why it is left out.
    pub excluded_headers: Vec<(String, String)>,
    pub error_classes: Vec<(u64, String)>,
    pub retried: Vec<u64>,
    pub success_rule: String,
}

pub struct Input<'a> {
    pub facts: &'a Facts,
    pub reconciled: Option<&'a Json>,
    /// Runtime source files by name.
    pub runtime: &'a [(String, String)],
    /// Source of the conformance runner, written into the crate as a binary.
    pub conform: &'a str,
    pub provenance: &'a [String],
    pub mutation: Mutation,
}

/// State shared by every operation while it is emitted.
pub struct Shared<'a> {
    pub facts: &'a Facts,
    pub inventory: &'a Inventory,
    pub api: Option<&'a ApiFacts>,
    pub types: RustTypes<'a>,
    pub config_fields: Vec<ConfigField>,
    pub excluded_headers: Vec<(String, String)>,
    used_op_names: HashMap<String, HashSet<String>>,
}

impl Shared<'_> {
    /// Why a header is left out of generated requests, when it is.
    pub fn excluded(&self, name: &str) -> Option<String> {
        if let Some(api) = self.api {
            if api.environment_headers.iter().any(|held| held == name) {
                return Some("its value describes the host platform".to_owned());
            }
            if api.attempt_headers.iter().any(|held| held == name) {
                return Some("its value changes between attempts at one request".to_owned());
            }
        }
        self.facts
            .settings
            .exclude_headers
            .iter()
            .find(|(rule, _)| rule.test(name))
            .map(|(_, why)| why.clone())
            .filter(|why| !why.is_empty())
    }

    pub fn note_excluded(&mut self, name: &str, why: &str) {
        if !self.excluded_headers.iter().any(|(held, _)| held == name) {
            self.excluded_headers.push((name.to_owned(), why.to_owned()));
        }
    }

    pub fn origin_field(&self) -> Option<&ConfigField> {
        self.config_fields
            .iter()
            .find(|field| field.placement == Placement::Origin)
    }

    pub fn config_header(&self, name: &str) -> Option<&ConfigField> {
        self.config_fields.iter().find(
            |field| matches!(&field.placement, Placement::Header { name: held, .. } if held == name),
        )
    }

    /// A module name for an operation that no other operation of the same
    /// resource has taken.
    pub fn op_name(&mut self, module: &[String], wanted: &str, op: &Operation) -> String {
        let used = self.used_op_names.entry(module.join("/")).or_default();
        let mut name = if op.overloads > 1 {
            format!("{wanted}_{}", op.overload)
        } else {
            wanted.to_owned()
        };
        let mut n = 2;
        while used.contains(&name) {
            name = format!("{wanted}_{}_{n}", op.overload);
            n += 1;
        }
        used.insert(name.clone());
        name
    }
}

/// The Rust expression for an observed rewrite, when it can be generated.
pub fn transfer_rust(t: &Transfer) -> Option<String> {
    match t {
        Transfer::Same => Some("&Transfer::Same".to_owned()),
        Transfer::Array(of) => Some(format!("&Transfer::Array({})", transfer_rust(of)?)),
        Transfer::Object {
            members,
            dropped,
            constants,
            rest,
        } => {
            let mut parts = Vec::new();
            for (wire, from, via) in members {
                parts.push(format!("({}, {}, {})", rs(from), rs(wire), transfer_rust(via)?));
            }
            if *constants {
                return None;
            }
            let dropped: Vec<String> = dropped.iter().map(|name| rs(name)).collect();
            Some(format!(
                "&Transfer::Object {{ members: &[{}], dropped: &[{}], rest: {rest} }}",
                parts.join(", "),
                dropped.join(", ")
            ))
        }
        Transfer::Unknown => None,
    }
}

/// The item type of a stream result, looking through the members the SDK adds.
pub fn stream_item<'a>(t: &'a TypeRef, inventory: &'a Inventory, depth: usize) -> Option<&'a TypeRef> {
    if depth > 8 {
        return None;
    }
    match t {
        TypeRef::Intersection(of) | TypeRef::Union(of) => of
            .iter()
            .find_map(|part| stream_item(part, inventory, depth + 1)),
        TypeRef::Ref(id) => match &inventory.defs.get(id)?.body {
            crate::facts::DefBody::Class { stream, .. } => stream.as_ref(),
            crate::facts::DefBody::Alias(of) => stream_item(of, inventory, depth + 1),
            _ => None,
        },
        _ => None,
    }
}

fn widen_map(reconciled: Option<&Json>) -> HashMap<String, Widen> {
    let mut widen: HashMap<String, Widen> = HashMap::new();
    let disagreements = reconciled
        .and_then(|r| r.get("disagreements"))
        .and_then(Json::as_array)
        .unwrap_or(&[]);
    for d in disagreements {
        let text = |key: &str| {
            d.get("sdk")
                .and_then(|sdk| sdk.get(key))
                .and_then(Json::as_str)
                .filter(|value| !value.is_empty())
        };
        let (Some(def), Some(field)) = (text("def"), text("field")) else {
            continue;
        };
        let key = format!("{def}#{field}");
        let mut held = widen.get(&key).copied().unwrap_or_default();
        match d.get("kind").and_then(Json::as_str) {
            Some("optionality") => held.optional = true,
            Some("nullability") => held.nullable = true,
            Some("type") => held.opaque = true,
            _ => continue,
        }
        widen.insert(key, held);
    }
    widen
}

/// Reads the client constructor's inputs into `Config` members.
fn config(shared: &mut Shared<'_>) -> Vec<ConfigOutcome> {
    let mut outcomes = Vec::new();
    let Some(api) = shared.api else {
        return outcomes;
    };
    let internal = shared.facts.settings.internal.as_ref();
    for (at, binding) in api.config.iter().enumerate() {
        let first = binding.source.first().map_or("undefined", String::as_str);
        let param = first
            .parse::<usize>()
            .ok()
            .and_then(|i| shared.inventory.client.constructor_params.get(i));
        let name = match (binding.source.get(1), param) {
            (Some(member), _) => member.clone(),
            (None, Some(param)) => param.name.clone(),
            (None, None) => format!("arg{first}"),
        };
        let mut out = ConfigOutcome {
            name: name.clone(),
            disposition: "gap",
            why: None,
            rust: None,
        };
        let placement = binding.placements.first();
        let usable = binding.status == "bound"
            && binding.effects.is_empty()
            && binding.placements.len() == 1
            && matches!(placement, Some(Placement::Header { .. } | Placement::Origin));
        let baseline = api
            .baseline
            .iter()
            .find(|(source, _)| source.join("/") == binding.source_key());
        if internal.is_some_and(|rule| rule.test(&name)) {
            out.why = Some("internal by the naming rule in the settings".to_owned());
        } else if binding.status == "none" {
            out.disposition = "no-effect";
            out.why = Some("no effect on the request was observed".to_owned());
        } else if !usable {
            out.why = Some(binding.why.clone().unwrap_or_else(|| {
                if binding.effects.is_empty() {
                    format!("status {}", binding.status)
                } else {
                    format!(
                        "changes {} in a way that was not generalised",
                        binding.effects.join(", ")
                    )
                }
            }));
        } else if baseline.is_some_and(|(_, value)| value.as_str().is_none()) {
            out.why = Some("the settings give a value that is not text".to_owned());
        } else if let Some(placement) = placement {
            let taken = |rust: &str| {
                shared.config_fields.iter().any(|field| field.rust == rust)
                    || rust == "max_response_bytes"
            };
            let mut rust = snake(if name == "baseURL" { "base_url" } else { &name });
            let mut n = 2;
            while taken(&rust) {
                rust = format!("{}_{n}", snake(&name));
                n += 1;
            }
            out.disposition = "generated";
            out.rust = Some(format!("client::Config.{rust}"));
            shared.config_fields.push(ConfigField {
                rust,
                required: baseline.is_some(),
                placement: placement.clone(),
                binding: at,
            });
        }
        outcomes.push(out);
    }
    outcomes
}

/// Which statuses the SDK treats as success, which error class it raises for
/// each other status, and after which it sends the request again.
struct StatusRules {
    range: bool,
    successes: Vec<u64>,
    rule: String,
    error_classes: Vec<(u64, String)>,
    retried: Vec<u64>,
}

fn status_rules(facts: &Facts) -> StatusRules {
    let mut success_seen: BTreeMap<u64, bool> = BTreeMap::new();
    let mut class_seen: BTreeMap<u64, Vec<(String, u64)>> = BTreeMap::new();
    let mut retried: BTreeSet<u64> = BTreeSet::new();
    let results = &facts.observations.results;
    for op in &facts.inventory.operations {
        let Some(result) = results.get(&op.id).filter(|r| r.kind != "unknown") else {
            continue;
        };
        let ok = result.rows.first();
        for (n, row) in result.rows.iter().enumerate() {
            if row.status == 0 || row.case == "error-text" {
                continue;
            }
            let mut success = row.outcome == "value";
            if let Some(ok) = ok
                && success
                && n != 0
                && result.kind == "shaped"
                && row.shape_json != ok.shape_json
            {
                success = false;
            }
            success_seen
                .entry(row.status)
                .and_modify(|held| {
                    if *held != success {
                        *held = false;
                    }
                })
                .or_insert(success);
            if row.outcome == "throw"
                && let Some(class) = row.lineage.first().filter(|class| !class.is_empty())
            {
                let held = class_seen.entry(row.status).or_default();
                match held.iter_mut().find(|(name, _)| name == class) {
                    Some((_, count)) => *count += 1,
                    None => held.push((class.clone(), 1)),
                }
            }
            if row.requests > 1 {
                retried.insert(row.status);
            }
        }
    }
    let api = facts.observations.api.as_ref();
    let reference_ok = api
        .and_then(|api| results.get(&api.reference))
        .and_then(|result| result.rows.first());
    for seen in api.map_or(&[][..], |api| &api.statuses) {
        let mut success = seen.outcome == "value";
        if success && let Some(member) = reference_ok.and_then(|row| row.shape.envelope_member()) {
            success = !seen.nulls.iter().any(|name| name == member);
        }
        success_seen.entry(seen.status).or_insert(success);
        if seen.outcome == "throw"
            && let Some(class) = seen.lineage.first().filter(|class| !class.is_empty())
        {
            class_seen
                .entry(seen.status)
                .or_insert_with(|| vec![(class.clone(), 1)]);
        }
        if seen.requests > 1 {
            retried.insert(seen.status);
        }
    }
    let successes: Vec<u64> = success_seen
        .iter()
        .filter(|(_, success)| **success)
        .map(|(status, _)| *status)
        .collect();
    let range = !success_seen.is_empty()
        && success_seen
            .iter()
            .all(|(status, success)| (200..300).contains(status) == *success);
    let rule = if range {
        "every status from 200 to 299".to_owned()
    } else {
        let list: Vec<String> = successes.iter().map(u64::to_string).collect();
        format!("only the statuses {}", list.join(", "))
    };
    let error_classes = class_seen
        .into_iter()
        .filter_map(|(status, mut held)| {
            held.sort_by(|a, b| {
                b.1.cmp(&a.1)
                    .then_with(|| crate::text::cmp_utf16(&a.0, &b.0))
            });
            held.into_iter().next().map(|(class, _)| (status, class))
        })
        .collect();
    StatusRules {
        range,
        successes,
        rule,
        error_classes,
        retried: retried.into_iter().collect(),
    }
}

const BANNER: &str = "// Generated by ferry. Do not edit: change the generator or its inputs, which PROVENANCE names.\n";

fn client_file(shared: &Shared<'_>) -> String {
    let fields = &shared.config_fields;
    let origin = rs(shared.api.map_or("", |api| api.origin.as_str()));
    let mut lines: Vec<String> = [
        BANNER,
        "use crate::rt::Transport;",
        "",
        "/// Bytes of an error body read before a stream is abandoned.",
        "pub const ERROR_BODY_LIMIT: usize = 1 << 20;",
        "",
        "/// What the SDK client is constructed with, where it reaches the request.",
        "#[derive(Debug, Clone, PartialEq)]",
        "pub struct Config {",
    ]
    .map(str::to_owned)
    .to_vec();
    for field in fields {
        let ty = if field.required {
            "String"
        } else {
            "Option<String>"
        };
        lines.push(format!("    pub {}: {ty},", field.rust));
    }
    lines.extend(
        [
            "    /// Largest response body `call` reads into memory.",
            "    pub max_response_bytes: usize,",
            "}",
            "",
            "impl Config {",
        ]
        .map(str::to_owned),
    );
    let required: Vec<String> = fields
        .iter()
        .filter(|field| field.required)
        .map(|field| format!("{}: String", field.rust))
        .collect();
    lines.push(format!("    pub fn new({}) -> Config {{", required.join(", ")));
    let mut start: Vec<String> = fields
        .iter()
        .map(|field| {
            if field.required {
                field.rust.clone()
            } else {
                format!("{}: None", field.rust)
            }
        })
        .collect();
    start.push("max_response_bytes: 64 << 20".to_owned());
    lines.push(format!("        Config {{ {} }}", start.join(", ")));
    lines.extend(
        [
            "    }",
            "",
            "    /// Scheme and authority requests go to.",
            "    pub fn origin(&self) -> &str {",
        ]
        .map(str::to_owned),
    );
    lines.push(match shared.origin_field() {
        Some(field) => format!("        self.{}.as_deref().unwrap_or({origin})", field.rust),
        None => format!("        {origin}"),
    });
    lines.extend(
        [
            "    }",
            "}",
            "",
            "/// A configuration and the transport the caller supplies.",
            "pub struct Client<T: Transport> {",
            "    pub config: Config,",
            "    pub transport: T,",
            "}",
            "",
        ]
        .map(str::to_owned),
    );
    lines.join("\n")
}

fn meta_file(shared: &Shared<'_>, rules: &StatusRules, meta: &[String]) -> String {
    let mut lines: Vec<String> = vec![
        BANNER.to_owned(),
        format!("pub const API: &str = {};", rs(&shared.facts.api)),
        String::new(),
        "/// Operation id, method and path template of every generated request.".to_owned(),
        "pub const OPERATIONS: &[(&str, &str, &str)] = &[".to_owned(),
    ];
    lines.extend(meta.iter().cloned());
    lines.push("];".to_owned());
    lines.push(String::new());
    lines.push(format!("/// The SDK treats {} as success.", rules.rule));
    lines.push("pub fn is_success(status: u16) -> bool {".to_owned());
    lines.push(if rules.range {
        "    (200..300).contains(&status)".to_owned()
    } else {
        let list: Vec<String> = rules.successes.iter().map(u64::to_string).collect();
        format!(
            "    matches!(status, {}) && status != 0",
            if list.is_empty() {
                "0".to_owned()
            } else {
                list.join(" | ")
            }
        )
    });
    lines.extend(
        [
            "}",
            "",
            "/// The error class the SDK raises for a status, where one was observed.",
            "pub fn error_class(status: u16) -> Option<&'static str> {",
            "    match status {",
        ]
        .map(str::to_owned),
    );
    for (status, class) in &rules.error_classes {
        lines.push(format!("        {status} => Some({}),", rs(class)));
    }
    lines.extend(["        _ => None,", "    }", "}", ""].map(str::to_owned));
    let retried: Vec<String> = rules.retried.iter().map(u64::to_string).collect();
    lines.push(
        "/// Statuses after which the SDK sent the request again. Retrying is left to the caller."
            .to_owned(),
    );
    lines.push(format!(
        "pub const RETRIED_STATUSES: &[u16] = &[{}];",
        retried.join(", ")
    ));
    lines.push(String::new());
    let mut excluded: Vec<String> = shared
        .excluded_headers
        .iter()
        .map(|(name, _)| rs(name))
        .collect();
    excluded.sort_by(|a, b| crate::text::cmp_utf16(a, b));
    lines.push("/// Headers the SDK sends that generated requests leave out.".to_owned());
    lines.push(format!(
        "pub const EXCLUDED_HEADERS: &[&str] = &[{}];",
        excluded.join(", ")
    ));
    lines.push(String::new());
    lines.join("\n")
}

fn table(arms: &[String]) -> Vec<String> {
    if arms.is_empty() {
        return vec!["    None".to_owned()];
    }
    let mut out = vec!["    Some(match op {".to_owned()];
    out.extend(arms.iter().cloned());
    out.push("        _ => return None,".to_owned());
    out.push("    })".to_owned());
    out
}

fn dispatch_file(shared: &Shared<'_>, text: &OpText) -> String {
    let mut lines: Vec<String> = [
        BANNER,
        "//! Operations by SDK identifier with JSON arguments and results, for",
        "//! checking generated behaviour against the SDK itself.",
        "",
        "use crate::client::Config;",
        "use crate::rt::*;",
        "",
        "fn build<A>(args: &[Json], decode: fn(&[Json], &mut Cx) -> Result<A, DecodeError>, request: impl Fn(&A) -> Result<Request, BuildError>) -> Result<(Request, Vec<Note>), Error> {",
        "    let mut cx = Cx::new();",
        "    let decoded = decode(args, &mut cx).map_err(Error::Decode)?;",
        "    Ok((request(&decoded)?, cx.notes().to_vec()))",
        "}",
        "",
        "#[allow(dead_code)]",
        "fn collect<T: Encode>(mut stream: EventStream<T>) -> (Vec<Result<Json, Error>>, Vec<Note>) {",
        "    let mut items = Vec::new();",
        "    for item in stream.by_ref() {",
        "        items.push(item.map(|value| value.encode()));",
        "    }",
        "    (items, stream.notes)",
        "}",
        "",
        "/// The request for an operation, with notes on argument members the types do not declare.",
        "#[allow(unused_variables)]",
        "pub fn request(op: &str, config: &Config, args: &[Json]) -> Option<Result<(Request, Vec<Note>), Error>> {",
    ]
    .map(str::to_owned)
    .to_vec();
    lines.extend(table(&text.dispatch_request));
    lines.extend(
        [
            "}",
            "",
            "/// The decoded result of a complete response, encoded again as JSON.",
            "#[allow(unused_variables)]",
            "pub fn response(op: &str, status: u16, headers: &[(String, String)], body: &[u8]) -> Option<Result<(Json, Vec<Note>), Error>> {",
        ]
        .map(str::to_owned),
    );
    lines.extend(table(&text.dispatch_response));
    lines.extend(
        [
            "}",
            "",
            "/// Every item of a streamed response, read to the end.",
            "#[allow(unused_variables, clippy::type_complexity)]",
            "pub fn stream(op: &str, status: u16, headers: Headers, body: Box<dyn Body>) -> Option<Result<(Vec<Result<Json, Error>>, Vec<Note>), Error>> {",
        ]
        .map(str::to_owned),
    );
    lines.extend(table(&text.dispatch_stream));
    lines.push("}".to_owned());
    lines.push(String::new());
    let baseline: Vec<String> = shared
        .config_fields
        .iter()
        .filter(|field| field.required)
        .map(|field| {
            let value = shared.api.and_then(|api| {
                let binding = api.config.get(field.binding)?;
                api.baseline
                    .iter()
                    .find(|(source, _)| source.join("/") == binding.source_key())
                    .and_then(|(_, value)| value.as_str())
            });
            format!("{}.to_owned()", rs(value.unwrap_or("")))
        })
        .collect();
    lines.push("/// The configuration the recorded SDK client was constructed with.".to_owned());
    lines.push("pub fn reference() -> Config {".to_owned());
    lines.push(format!("    Config::new({})", baseline.join(", ")));
    lines.push("}".to_owned());
    lines.push(String::new());
    lines.join("\n")
}

fn lib_file(api: &str) -> String {
    let lints = [
        "enum_variant_names",
        "large_enum_variant",
        "match_single_binding",
        "module_inception",
        "new_without_default",
        "result_large_err",
        "too_many_arguments",
        "type_complexity",
    ];
    let mut lines: Vec<String> = vec![
        BANNER.trim_end().to_owned(),
        format!("//! Rust client for the {api} API, generated from its TypeScript SDK and its"),
        "//! specification. `FINDINGS.md` lists what was generated, what was not and why."
            .to_owned(),
        String::new(),
        "// Generated items follow the SDK's shapes: wide argument lists, large enum".to_owned(),
        "// variants, long type paths and enums whose declarations list nothing are the"
            .to_owned(),
        "// SDK's, not choices made here.".to_owned(),
        "#![allow(".to_owned(),
    ];
    for (n, lint) in lints.iter().enumerate() {
        let comma = if n == lints.len() - 1 { "" } else { "," };
        lines.push(format!("    clippy::{lint}{comma}"));
    }
    lines.extend(
        [
            ")]",
            "",
            "#[rustfmt::skip]",
            "pub mod client;",
            "#[rustfmt::skip]",
            "pub mod dispatch;",
            "#[rustfmt::skip]",
            "pub mod meta;",
            "#[rustfmt::skip]",
            "pub mod ops;",
            "pub mod rt;",
            "#[rustfmt::skip]",
            "pub mod types;",
            "",
        ]
        .map(str::to_owned),
    );
    lines.join("\n")
}

/// The package name part for an API: anything but lower-case letters and
/// digits becomes an underscore.
fn crate_ident(api: &str) -> String {
    api.chars()
        .flat_map(|ch| {
            let keep = ch.is_ascii_lowercase() || ch.is_ascii_digit();
            // One underscore per UTF-16 code unit replaced, as the first
            // implementation gave.
            std::iter::repeat_n(if keep { ch } else { '_' }, if keep { 1 } else { ch.len_utf16() })
        })
        .collect()
}

pub fn emit<'a>(input: &Input<'a>) -> Emitted<'a> {
    let facts = input.facts;
    let inventory = &facts.inventory;
    let joins = input.reconciled.and_then(|r| r.get("joins"));
    let types = RustTypes::new(
        &inventory.defs,
        joins,
        widen_map(input.reconciled),
        facts.settings.internal.clone(),
        input.mutation.clone(),
    );
    let mut shared = Shared {
        facts,
        inventory,
        api: facts.observations.api.as_ref(),
        types,
        config_fields: Vec::new(),
        excluded_headers: Vec::new(),
        used_op_names: HashMap::new(),
    };
    let mut config = config(&mut shared);
    let rules = status_rules(facts);

    let mut outcomes: Vec<OpOutcome> = Vec::new();
    let mut text = OpText::default();
    for op in &inventory.operations {
        outcomes.push(operation(&mut shared, op, &mut text));
    }

    // Exported types that no operation reached.
    for exported in &inventory.exports {
        let Some(def) = exported.def.as_deref().and_then(|id| inventory.defs.get(id)) else {
            continue;
        };
        if def.body.k() == "class" {
            continue;
        }
        let ctx = Ctx {
            module: module_of(&def.loc.file),
            hint: pascal(&def.name),
            owner: def.name.clone(),
            def: Some(def.id.clone()),
            loc: Some(def.loc.clone()),
            ..Ctx::default()
        };
        shared.types.lower(&TypeRef::Ref(def.id.clone()), &ctx);
    }
    shared.types.finish();

    // The pinned inputs are named once, in PROVENANCE, so a new revision
    // changes only the files whose content changes.
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    files.insert(
        "PROVENANCE".to_owned(),
        format!("{}\n", input.provenance.join("\n")),
    );
    let item_entries: Vec<Entry> = shared
        .types
        .items()
        .iter()
        .map(|item| Entry {
            module: item.module.clone(),
            name: item.name.clone(),
            text: render(&shared.types, item),
        })
        .collect();
    module_tree(
        "src/types",
        &format!("{BANNER}#![allow(unused_imports)]\nuse crate::rt::*;\n"),
        item_entries,
        &mut files,
    );
    module_tree("src/ops", BANNER, std::mem::take(&mut text.entries), &mut files);
    files.insert("src/client.rs".to_owned(), client_file(&shared));
    files.insert("src/meta.rs".to_owned(), meta_file(&shared, &rules, &text.meta));
    files.insert("src/dispatch.rs".to_owned(), dispatch_file(&shared, &text));
    files.insert(
        "src/bin/conform.rs".to_owned(),
        format!(
            "{BANNER}\nuse ferry_{} as sdk;\n\n{}",
            crate_ident(&facts.api),
            input.conform
        ),
    );
    for (name, source) in input.runtime {
        let name = if name == "lib.rs" { "mod.rs" } else { name };
        files.insert(format!("src/rt/{name}"), source.clone());
    }
    files.insert("src/lib.rs".to_owned(), lib_file(&facts.api));
    files.insert(
        "Cargo.toml".to_owned(),
        format!(
            "# Generated by ferry. Do not edit.\n[package]\nname = \"ferry-{}\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n[lib]\npath = \"src/lib.rs\"\n\n# Nothing outside the standard library.\n[dependencies]\n\n# Standalone: not a member of any enclosing workspace.\n[workspace]\n",
            facts.api
        ),
    );
    files.insert(
        "clippy.toml".to_owned(),
        "# Generated code owns decoded values, request bodies and header lists on the\n# heap by design, so it does not inherit lint settings from an enclosing\n# directory.\n".to_owned(),
    );
    files.insert(".gitignore".to_owned(), "/target/\n".to_owned());

    for outcome in &mut outcomes {
        outcome.request_why = outcome.request_why.as_deref().map(calm);
        outcome.response_why = outcome.response_why.as_deref().map(calm);
        for item in &mut outcome.inputs {
            item.why = item.why.as_deref().map(calm);
        }
        for note in &mut outcome.notes {
            *note = calm(note);
        }
    }
    for entry in &mut config {
        entry.why = entry.why.as_deref().map(calm);
    }
    Emitted {
        files,
        ops: outcomes,
        types: shared.types,
        config,
        excluded_headers: shared.excluded_headers,
        error_classes: rules.error_classes,
        retried: rules.retried,
        success_rule: rules.rule,
    }
}

/// Helpers the operation stage shares with this one.
pub fn result_of<'a>(facts: &'a Facts, op: &Operation) -> Option<&'a ResultModel> {
    facts.observations.results.get(&op.id)
}

pub fn request_of<'a>(facts: &'a Facts, op: &Operation) -> Option<&'a RequestModel> {
    facts
        .observations
        .ops
        .get(&op.id)
        .and_then(|probe| probe.request.as_ref())
}

/// The members of a result shape that are the whole body.
pub fn whole_members(result: &ResultModel) -> Vec<&str> {
    let Some(ok) = result.rows.first() else {
        return Vec::new();
    };
    if ok.shape.src != "object" {
        return Vec::new();
    }
    ok.shape
        .fields
        .iter()
        .filter(|(_, leaf)| leaf.whole_body())
        .map(|(name, _)| name.as_str())
        .collect()
}

/// The declared type of the body when the result wraps it in one member.
pub fn wrapped_body<'a>(
    result: &'a ResultModel,
    inventory: &'a Inventory,
    whole: &[&str],
) -> Option<TypeRef> {
    if let Some(declared) = &result.body_type {
        return Some(declared.clone());
    }
    let variants = variants_of(&result.wire, &inventory.defs, 0).unwrap_or_default();
    for name in whole {
        for variant in &variants {
            let Some(field) = variant.fields.iter().find(|field| field.name == *name) else {
                continue;
            };
            let t = match &field.ty {
                TypeRef::Nullable(of) => of.as_ref(),
                other => other,
            };
            if !matches!(
                t,
                TypeRef::Null | TypeRef::Json | TypeRef::Unsupported { .. } | TypeRef::Undefined
            ) {
                return Some(t.clone());
            }
        }
    }
    None
}

/// Names of the bindings whose placements include a kind the builder cannot add to.
pub fn replaces(binding: &Binding) -> bool {
    binding.placements.iter().any(|p| {
        matches!(
            p,
            Placement::QueryEntries
                | Placement::HeaderEntries
                | Placement::BodyRoot { .. }
                | Placement::Origin
        )
    })
}

/// Whether a path part is literal text.
pub fn template(model: &RequestModel) -> String {
    model
        .path
        .iter()
        .map(|part| match part {
            PathPart::Lit(text) => text.as_str(),
            PathPart::Input { .. } => "{}",
        })
        .collect()
}

/// A literal shared with rendering, re-exported for the operation stage.
pub type Lit = Literal;
