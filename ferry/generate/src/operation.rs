//! One SDK method as a Rust module: its arguments, the request it builds and
//! how it reads the response. An input whose effect was not derived is
//! refused when set; a required one leaves the whole request ungenerated.

use std::collections::HashMap;

use crate::emit::{
    InputOutcome, OpOutcome, Project, Shared, stream_item, template, transfer_rust, whole_members,
    wrapped_body,
};
use crate::facts::{
    Literal, Operation, PathPart, Placement, RequestModel, ResultModel, StreamRule, Transfer,
    TypeRef,
};
use crate::lower::{Ctx, ItemBody, R, RustTypes};
use crate::render::{Entry, literal_json};
use crate::text::{Encoding, calm, encode_name, mod_name, module_of, pascal, rs, snake};

/// Text gathered across operations for the files they share.
#[derive(Default)]
pub struct OpText {
    pub entries: Vec<Entry>,
    pub dispatch_request: Vec<String>,
    pub dispatch_response: Vec<String>,
    pub dispatch_stream: Vec<String>,
    pub meta: Vec<String>,
}

/// ASCII punctuation: when all of it is sent as given or refused, a path part
/// needs no encoding.
const SPECIALS: &str = " !\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";

/// How an input is read from the arguments.
enum Access {
    /// An expression of type `Option<&T>`.
    Value(String),
    /// A condition under which a fixed value is sent.
    Const(String, Literal),
}

impl Access {
    /// Opens a block in which `j` is the input as JSON.
    fn open(&self) -> String {
        match self {
            Access::Value(expr) => format!("if let Some(v) = {expr} {{ let j = v.encode();"),
            Access::Const(expr, literal) => {
                format!("if {expr} {{ let j = {};", literal_json(literal))
            }
        }
    }

    /// A refusal for when the input is set.
    fn refuse(&self, name: &str, why: &str) -> String {
        let err = format!(
            "return Err(BuildError::Unsupported {{ input: {}, reason: {} }});",
            rs(name),
            rs(&calm(why))
        );
        match self {
            Access::Value(expr) => format!("if {expr}.is_some() {{ {err} }}"),
            Access::Const(expr, _) => format!("if {expr} {{ {err} }}"),
        }
    }
}

/// The arguments of one operation as the generated module declares them.
struct Args<'o> {
    op: &'o Operation,
    names: Vec<String>,
    types: Vec<R>,
}

/// Looks through null and boxing to the value an expression reaches.
fn unwrap(expr: String, r: &R) -> (String, &R) {
    match r {
        R::Nullable(of) => unwrap(
            format!("{expr}.and_then(|v| v.as_ref().into_option())"),
            of,
        ),
        R::Box(of) => unwrap(format!("{expr}.map(|v| v.as_ref())"), of),
        other => (expr, other),
    }
}

impl Args<'_> {
    fn index(&self, source: &[String]) -> Option<usize> {
        let at = source.first()?.parse::<usize>().ok()?;
        (at < self.op.params.len()).then_some(at)
    }

    fn base(&self, i: usize) -> String {
        if self.op.params[i].optional {
            format!("args.{}.as_ref()", self.names[i])
        } else {
            format!("Some(&args.{})", self.names[i])
        }
    }

    fn access(&self, types: &RustTypes<'_>, source: &[String]) -> Result<Access, &'static str> {
        let Some(i) = self.index(source) else {
            return Err("no such parameter");
        };
        if source.len() == 1 {
            return Ok(Access::Value(self.base(i)));
        }
        if source.len() > 2 {
            return Err("nested deeper than one member");
        }
        let (expr, inner) = unwrap(self.base(i), &self.types[i]);
        let fields = match types.struct_of(inner).map(|item| &item.body) {
            Some(ItemBody::Struct { fields }) => fields,
            _ => return Err("the parameter has no generated struct"),
        };
        let Some(field) = fields.iter().find(|field| field.wire == source[1]) else {
            return Err("the member is not part of the generated type");
        };
        let rust = &field.rust;
        Ok(if let Some(literal) = &field.literal {
            Access::Const(format!("{expr}.is_some()"), literal.clone())
        } else if let Some(flag) = &field.flag {
            Access::Const(format!("{expr}.is_some_and(|p| p.{rust})"), flag.clone())
        } else if field.optional {
            Access::Value(format!("{expr}.and_then(|p| p.{rust}.as_ref())"))
        } else {
            Access::Value(format!("{expr}.map(|p| &p.{rust})"))
        })
    }

    /// An input as a caller names it: the parameter, then the member.
    fn input_name(&self, source: &[String]) -> String {
        let Some(first) = source.first() else {
            return String::new();
        };
        let head = match self.index(source) {
            Some(i) => self.op.params[i].name.as_str(),
            None => first.as_str(),
        };
        let mut parts = vec![head];
        parts.extend(source[1..].iter().map(String::as_str));
        parts.join(".")
    }
}

fn rank(name: &str, order: &[&str]) -> usize {
    order
        .iter()
        .position(|held| *held == name)
        .unwrap_or(order.len())
}

fn replaces(p: &Placement) -> bool {
    matches!(
        p,
        Placement::QueryEntries
            | Placement::HeaderEntries
            | Placement::BodyRoot { .. }
            | Placement::Origin
    )
}

/// The parts of a request gathered from the inputs.
#[derive(Default)]
struct Parts {
    /// Accessor expressions of the inputs placed in the path, by source.
    path: HashMap<String, String>,
    query: Vec<(String, String)>,
    headers: Vec<String>,
    body: Vec<(String, String)>,
    body_root: Option<String>,
    refusals: Vec<String>,
    /// Why no request can be generated, when it cannot.
    blocked: Option<String>,
}

impl Parts {
    fn block(&mut self, why: String) {
        if self.blocked.is_none() {
            self.blocked = Some(why);
        }
    }
}

/// The body of the request builder, or why there is none.
fn request_lines(
    shared: &mut Shared<'_>,
    args: &Args<'_>,
    model: &RequestModel,
    outcome: &mut OpOutcome,
) -> Result<Vec<String>, String> {
    let op = args.op;
    let internal = shared.facts.settings.internal.clone();
    let query_encoding = model.query_encoding.clone().unwrap_or(Encoding {
        safe: "-_.!~*'()".to_owned(),
        rejected: String::new(),
        space_as_plus: false,
        raw: false,
        unknown: None,
    });
    let sent_name = |name: &str| -> String {
        match model.query_name(name) {
            Some(sent) => sent.to_owned(),
            None => encode_name(name, &query_encoding),
        }
    };
    let mut parts = Parts::default();

    for binding in &model.bindings {
        let name = args.input_name(&binding.source);
        let placements: Vec<String> = binding.placements.iter().map(Placement::text).collect();
        let mut out = InputOutcome {
            name: name.clone(),
            disposition: "refused",
            why: None,
            placements: placements.clone(),
        };
        let access = args.access(&shared.types, &binding.source);
        let is_internal = binding.source.len() > 1
            && internal
                .as_ref()
                .is_some_and(|rule| rule.test(&binding.source[1]));
        if is_internal {
            out.disposition = "excluded";
            out.why = Some("internal by the naming rule in the settings".to_owned());
            outcome.inputs.push(out);
            continue;
        }
        if binding.status == "none" {
            out.disposition = "no-effect";
            out.why = Some("setting it changed nothing in the request".to_owned());
            outcome.inputs.push(out);
            continue;
        }
        let entries = |p: &Placement| {
            matches!(
                p,
                Placement::QueryEntries | Placement::HeaderEntries | Placement::Origin
            )
        };
        let mut why: Option<String> = if binding.status != "bound" {
            Some(
                binding
                    .why
                    .clone()
                    .unwrap_or_else(|| format!("status {}", binding.status)),
            )
        } else if !binding.effects.is_empty() {
            Some(format!(
                "it changes {} in a way that was not generalised",
                binding.effects.join(", ")
            ))
        } else if binding.placements.is_empty() {
            Some("no placement was derived".to_owned())
        } else if binding.optional && binding.placements.iter().any(replaces) {
            Some(format!(
                "it replaces the {} rather than adding to it",
                placements.join(" and ")
            ))
        } else if binding.placements.iter().any(entries) {
            Some(format!(
                "placement {} is not generated",
                placements.join(", ")
            ))
        } else if binding.null_sent.as_deref() == Some("other") {
            Some("a null value is rewritten by the SDK".to_owned())
        } else {
            None
        };
        why = why.filter(|why| !why.is_empty());
        let access = match access {
            Ok(access) => access,
            Err(reason) => {
                if !binding.optional {
                    parts.block(format!("required input {name}: {reason}"));
                }
                out.disposition = "excluded";
                out.why = Some(match why {
                    Some(why) => format!("{why}; {reason}"),
                    None => reason.to_owned(),
                });
                outcome.inputs.push(out);
                continue;
            }
        };
        if why.is_none() {
            for p in &binding.placements {
                match p {
                    Placement::Path => match &access {
                        Access::Value(expr) => {
                            parts.path.insert(binding.source_key(), expr.clone());
                        }
                        Access::Const(..) => {
                            why = Some("a constant cannot fill a path position".to_owned());
                        }
                    },
                    Placement::Query {
                        name: wire,
                        style,
                    } => {
                        let brackets = style == "brackets";
                        let listed = format!("{wire}[]");
                        let raw = if brackets {
                            match model.query_name(&listed) {
                                Some(sent) => sent.to_owned(),
                                None => format!("{}[]", encode_name(wire, &query_encoding)),
                            }
                        } else {
                            sent_name(wire)
                        };
                        let call = if style == "scalar" {
                            format!(
                                "api::query_scalar(&mut query, {}, &j, {})?;",
                                rs(&raw),
                                rs(&name)
                            )
                        } else {
                            format!(
                                "api::query_list(&mut query, {}, &j, ListStyle::{}, {})?;",
                                rs(&raw),
                                pascal(style),
                                rs(&name)
                            )
                        };
                        parts.query.push((
                            if brackets { listed } else { wire.clone() },
                            format!("{} {call} }}", access.open()),
                        ));
                    }
                    Placement::Header {
                        name: header,
                        prefix,
                        suffix,
                        join,
                    } => {
                        let join = match join {
                            Some(join) => format!("Some({})", rs(join)),
                            None => "None".to_owned(),
                        };
                        let text = format!("api::header_text(&j, {join}, {})?", rs(&name));
                        let value = if prefix.is_empty() && suffix.is_empty() {
                            text
                        } else {
                            format!(
                                "format!(\"{{}}{{}}{{}}\", {}, {text}, {})",
                                rs(prefix),
                                rs(suffix)
                            )
                        };
                        parts.headers.push(format!(
                            "{} api::set_header(&mut headers, {}, {value}); }}",
                            access.open(),
                            rs(header)
                        ));
                    }
                    Placement::Body { via, .. } | Placement::BodyRoot { via } => {
                        let Some(rewrite) = transfer_rust(via) else {
                            why = Some(
                                "the SDK rewrites the value in a way that was not derived"
                                    .to_owned(),
                            );
                            break;
                        };
                        let value = if *via == Transfer::Same {
                            "j".to_owned()
                        } else {
                            format!("api::transfer(&j, {rewrite}, {})?", rs(&name))
                        };
                        let open = access.open();
                        match p {
                            Placement::Body { key, .. } => {
                                let push =
                                    format!("body.push(({}.to_owned(), {value}));", rs(key));
                                let code = if binding.null_sent.as_deref() == Some("absent") {
                                    format!("{open} if !j.is_null() {{ {push} }} }}")
                                } else {
                                    format!("{open} {push} }}")
                                };
                                parts.body.push((key.clone(), code));
                            }
                            _ => {
                                parts.body_root = Some(format!("{open} root = Some({value}); }}"));
                            }
                        }
                    }
                    Placement::QueryEntries | Placement::HeaderEntries | Placement::Origin => {}
                }
            }
        }
        match why {
            // The input exists in the generated types but its effect is not
            // generated: refuse it when set.
            Some(why) => {
                if binding.optional {
                    parts.refusals.push(access.refuse(&name, &why));
                } else {
                    parts.block(format!("required input {name}: {why}"));
                }
                out.why = Some(why);
            }
            None => out.disposition = "generated",
        }
        outcome.inputs.push(out);
    }

    // Path.
    let mut url_lines: Vec<String> = Vec::new();
    let own_origin = shared.api.is_some_and(|api| api.origin == model.origin);
    if own_origin && shared.origin_field().is_some() {
        url_lines.push("let mut url = config.origin().to_owned();".to_owned());
    } else {
        url_lines.push(format!("let mut url = {}.to_owned();", rs(&model.origin)));
        if shared.api.is_some() && !own_origin {
            outcome.notes.push(format!(
                "requests go to {}, not the client's origin",
                model.origin
            ));
        }
    }
    for part in &model.path {
        let (source, e) = match part {
            PathPart::Lit(lit) => {
                url_lines.push(format!("url.push_str({});", rs(lit)));
                continue;
            }
            PathPart::Input { source, encoding } => (source, encoding),
        };
        let name = args.input_name(source);
        let Some(expr) = parts.path.get(&source.join("/")) else {
            parts.block(format!("path input {name} has no generated accessor"));
            continue;
        };
        if let Some(unknown) = &e.unknown {
            parts.block(format!(
                "path encoding of {name} was not derived: {unknown}"
            ));
            continue;
        }
        url_lines.push(format!(
            "{{ let Some(v) = {expr} else {{ return Err(BuildError::Missing {{ input: {} }}); }};",
            rs(&name)
        ));
        url_lines.push(format!(
            "  let Some(text) = api::scalar_text(&v.encode()) else {{ return Err(BuildError::Unsupported {{ input: {}, reason: \"the value has no textual form in a path\" }}); }};",
            rs(&name)
        ));
        if !e.rejected.is_empty() {
            url_lines.push(format!(
                "  api::check_rejected({}, &text, {})?;",
                rs(&name),
                rs(&e.rejected)
            ));
        }
        let all_safe = SPECIALS
            .chars()
            .all(|ch| e.safe.contains(ch) || e.rejected.contains(ch));
        if e.raw && all_safe {
            url_lines.push("  url.push_str(&text); }".to_owned());
        } else if e.raw {
            parts.block(format!(
                "path encoding of {name} leaves text beyond ASCII as given but encodes some ASCII, which is not generated"
            ));
            url_lines.push("}".to_owned());
        } else {
            url_lines.push(format!(
                "  percent_encode(&text, {}, {}, &mut url); }}",
                rs(&e.safe),
                e.space_as_plus
            ));
        }
    }
    if let Some(blocked) = parts.blocked {
        return Err(blocked);
    }

    // Members no declaration names: sent where the SDK sends them, refused
    // elsewhere.
    let mut rest_body: Vec<String> = Vec::new();
    let mut rest_query: Vec<String> = Vec::new();
    for (i, param) in op.params.iter().enumerate() {
        let (expr, inner) = unwrap(args.base(i), &args.types[i]);
        if shared.types.struct_of(inner).is_none() {
            continue;
        }
        let rest = model.rest.iter().find(|(arg, _)| *arg == i as u64);
        match rest.map(|(_, to)| to.as_str()) {
            None => parts.refusals.push(format!(
                "if {expr}.is_some_and(|p| !p.extra.is_empty()) {{ return Err(BuildError::Unsupported {{ input: {}, reason: \"members the SDK does not name are not sent\" }}); }}",
                rs(&param.name)
            )),
            Some("body") => rest_body.push(format!(
                "if let Some(p) = {expr} {{ for (key, value) in &p.extra {{ body.push((key.clone(), value.clone())); }} }}"
            )),
            Some(_) => rest_query.push(format!(
                "if let Some(p) = {expr} {{ for (key, value) in &p.extra {{ let mut name = String::new(); percent_encode(key, {}, {}, &mut name); api::query_scalar(&mut query, &name, value, {})?; }} }}",
                rs(&query_encoding.safe),
                query_encoding.space_as_plus,
                rs(&param.name)
            )),
        }
    }

    let mut lines: Vec<String> = Vec::new();
    lines.append(&mut parts.refusals);
    lines.append(&mut url_lines);
    // Query, in the order the SDK wrote it.
    let query_order: Vec<&str> = model
        .query_names
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let mut query_all: Vec<(String, String)> = model
        .const_query
        .iter()
        .map(|(name, value)| {
            (
                name.clone(),
                format!(
                    "query.push(({}.to_owned(), {}.to_owned()));",
                    rs(&sent_name(name)),
                    rs(value)
                ),
            )
        })
        .collect();
    let query_inputs = parts.query.len();
    query_all.append(&mut parts.query);
    if !query_all.is_empty() || !rest_query.is_empty() {
        lines.push("let mut query: Vec<(String, String)> = Vec::new();".to_owned());
        query_all.sort_by_key(|(name, _)| rank(name, &query_order));
        lines.extend(query_all.into_iter().map(|(_, code)| code));
        lines.append(&mut rest_query);
        lines.push(format!(
            "api::append_query(&mut url, &query, {}, {});",
            rs(&query_encoding.safe),
            query_encoding.space_as_plus
        ));
        if model.query_encoding.is_none() && query_inputs > 0 {
            outcome.notes.push(
                "no text input reached the query, so its values are encoded as URI components by assumption"
                    .to_owned(),
            );
        }
    }
    // Headers.
    lines.push("let mut headers: Headers = Vec::new();".to_owned());
    for (name, value) in &model.const_headers {
        let constant = format!(
            "api::set_header(&mut headers, {}, {}.to_owned());",
            rs(name),
            rs(value)
        );
        let field = shared.config_header(name).cloned();
        if let Some(field) = field
            && let Placement::Header { prefix, suffix, .. } = &field.placement
        {
            let set = |v: &str| {
                format!(
                    "api::set_header(&mut headers, {}, format!(\"{{}}{{}}{{}}\", {}, {v}, {}));",
                    rs(name),
                    rs(prefix),
                    rs(suffix)
                )
            };
            if field.required {
                lines.push(set(&format!("config.{}", field.rust)));
                continue;
            }
            let why = shared.excluded(name);
            if let Some(why) = &why {
                shared.note_excluded(name, why);
            }
            lines.push(format!(
                "if let Some(v) = &config.{} {{ {} }}{}",
                field.rust,
                set("v"),
                if why.is_some() {
                    String::new()
                } else {
                    format!(" else {{ {constant} }}")
                }
            ));
            continue;
        }
        if let Some(why) = shared.excluded(name) {
            shared.note_excluded(name, &why);
            continue;
        }
        lines.push(constant);
    }
    for field in &shared.config_fields {
        let Placement::Header {
            name,
            prefix,
            suffix,
            ..
        } = &field.placement
        else {
            continue;
        };
        if model.const_headers.iter().any(|(held, _)| held == name) {
            continue;
        }
        let open = if field.required {
            format!("{{ let v = &config.{};", field.rust)
        } else {
            format!("if let Some(v) = &config.{} {{", field.rust)
        };
        lines.push(format!(
            "{open} api::set_header(&mut headers, {}, format!(\"{{}}{{}}{{}}\", {}, v, {})); }}",
            rs(name),
            rs(prefix),
            rs(suffix)
        ));
    }
    lines.append(&mut parts.headers);
    lines.push("headers.sort();".to_owned());
    // Body.
    if model.body_kind == "json" {
        if let Some(root) = parts.body_root {
            let first = op.params.first().map_or("body", |param| param.name.as_str());
            lines.push("let mut root: Option<Json> = None;".to_owned());
            lines.push(root);
            lines.push(format!(
                "let Some(root) = root else {{ return Err(BuildError::Missing {{ input: {} }}); }};",
                rs(first)
            ));
            lines.push("let body = Some(root.to_bytes());".to_owned());
        } else {
            let order: Vec<&str> = model.body_order.iter().map(String::as_str).collect();
            let mut body_all: Vec<(String, String)> = model
                .const_body
                .iter()
                .map(|(key, value)| {
                    (
                        key.clone(),
                        format!(
                            "body.push(({}.to_owned(), api::constant({})));",
                            rs(key),
                            rs(&value.to_text())
                        ),
                    )
                })
                .collect();
            body_all.append(&mut parts.body);
            lines.push("let mut body: Map<Json> = Vec::new();".to_owned());
            body_all.sort_by_key(|(key, _)| rank(key, &order));
            lines.extend(body_all.into_iter().map(|(_, code)| code));
            lines.append(&mut rest_body);
            lines.push("let body = Some(Json::Object(body).to_bytes());".to_owned());
        }
    } else {
        lines.push("let body = None;".to_owned());
        if !parts.body.is_empty() || parts.body_root.is_some() {
            outcome.notes.push(
                "an input is placed in the body although the baseline request has none".to_owned(),
            );
        }
    }
    lines.push(format!(
        "Ok(Request {{ method: {}.to_owned(), url, headers, body }})",
        rs(&model.method)
    ));
    Ok(lines)
}

fn push(text: &mut Vec<String>, lines: &[&str]) {
    text.extend(lines.iter().map(|line| (*line).to_owned()));
}

/// Where the response half of an operation is written.
struct Half<'t> {
    op: &'t Operation,
    rust_path: &'t str,
    text: &'t mut Vec<String>,
    shared_text: &'t mut OpText,
    outcome: &'t mut OpOutcome,
}

impl Half<'_> {
    fn fail(&mut self, why: String) {
        self.outcome.response = "gap";
        self.outcome.response_why = Some(why);
    }

    /// A response read whole and decoded as one value.
    fn decode(&mut self, types: &RustTypes<'_>, out: R) {
        if self.outcome.project.is_none() {
            self.outcome.project = Some(Project::Whole);
        }
        self.text.push(String::new());
        self.text
            .push(format!("    pub type Output = {};", types.path(&out)));
        push(
            self.text,
            &[
                "",
                "    /// Interprets a complete response as the SDK does.",
                "    pub fn response(status: u16, headers: &[(String, String)], body: &[u8]) -> Result<Reply<Output>, Error> {",
                "        if !crate::meta::is_success(status) {",
                "            return Err(Error::Api(ApiError::new(status, headers, body, crate::meta::error_class(status))));",
                "        }",
                "        api::decode_reply(status, headers, body)",
                "    }",
                "",
                "    pub fn call<T: Transport>(client: &mut Client<T>, args: &Args) -> Result<Reply<Output>, Error> {",
                "        let request = request(&client.config, args)?;",
                "        let (status, headers, body) = client.transport.send(request)?.read_all(client.config.max_response_bytes)?;",
                "        response(status, &headers, &body)",
                "    }",
            ],
        );
        self.shared_text.dispatch_response.push(format!(
            "        {} => {}::response(status, headers, body).map(|reply| (reply.value.encode(), reply.notes)),",
            rs(&self.op.id),
            self.rust_path
        ));
        self.outcome.output = Some(out);
        self.outcome.response = "generated";
    }

    fn raw(&mut self) {
        push(
            self.text,
            &[
                "",
                "    /// The SDK hands the response to the caller unread; so does this.",
                "    pub fn call<T: Transport>(client: &mut Client<T>, args: &Args) -> Result<Response, Error> {",
                "        let request = request(&client.config, args)?;",
                "        Ok(client.transport.send(request)?)",
                "    }",
            ],
        );
        self.outcome.response = "raw";
    }
}

fn action(outcome: &str) -> String {
    format!("Action::{}", pascal(outcome))
}

/// What the first lowering of a result needs to know about where it sits.
struct OutCtx<'o> {
    op: &'o Operation,
    module: Vec<String>,
    hint: &'o str,
}

impl OutCtx<'_> {
    fn lower(&self, types: &mut RustTypes<'_>, t: &TypeRef, hint: &str) -> R {
        let ctx = Ctx {
            module: self.module.clone(),
            hint: format!("{}{hint}", self.hint),
            owner: format!("{} result", self.op.id),
            op: Some(self.op.id.clone()),
            classes: true,
            loc: Some(self.op.loc.clone()),
            ..Ctx::default()
        };
        types.lower(t, &ctx)
    }
}

fn stream_half(shared: &mut Shared<'_>, result: &ResultModel, at: &OutCtx<'_>, half: &mut Half<'_>) {
    let inventory = shared.inventory;
    let stream = result.stream.as_ref();
    let item_type = stream_item(&result.wire, inventory, 0);
    let rules: &[StreamRule] = stream.map_or(&[], |stream| &stream.rules);
    let json_rules: Vec<&StreamRule> = rules.iter().filter(|rule| rule.data == "json").collect();
    let unclear = rules.iter().find(|rule| rule.outcome == "unclear");
    let other_named = json_rules
        .iter()
        .find(|rule| rule.event.as_deref() == Some("zqunknown"));
    let unnamed = json_rules.iter().find(|rule| rule.event.is_none());
    let empty = rules.iter().find(|rule| rule.data == "empty");
    let text500 = rules.iter().find(|rule| rule.data == "text");
    let Some(stream) = stream.filter(|stream| stream.framing == "sse") else {
        half.fail(format!(
            "stream framing {} is not generated",
            stream.map_or("unknown", |stream| stream.framing.as_str())
        ));
        return;
    };
    let Some(item_type) = item_type else {
        half.fail("the stream item type was not found".to_owned());
        return;
    };
    if !stream.passthrough {
        half.fail("the SDK changes stream items before yielding them".to_owned());
        return;
    }
    let (Some(other_named), Some(unnamed), Some(empty), None) =
        (other_named, unnamed, empty, unclear)
    else {
        half.fail(format!(
            "stream rules are incomplete{}",
            match unclear {
                Some(rule) => format!(
                    ": {} {} is unclear",
                    rule.event.as_deref().unwrap_or("unnamed"),
                    rule.data
                ),
                None => String::new(),
            }
        ));
        return;
    };
    if text500.is_some_and(|rule| rule.outcome != "throw") {
        half.fail("data that is not JSON does not end the stream with an error".to_owned());
        return;
    }
    let out = at.lower(&mut shared.types, item_type, "Item");
    let named: Vec<String> = json_rules
        .iter()
        .filter(|rule| {
            rule.event.as_deref().is_some_and(|event| event != "zqunknown")
                && rule.outcome != other_named.outcome
        })
        .map(|rule| {
            format!(
                "({}, {})",
                rs(rule.event.as_deref().unwrap_or("")),
                action(&rule.outcome)
            )
        })
        .collect();
    let done = |event: bool| -> String {
        let rule = rules
            .iter()
            .find(|rule| rule.data == "done-marker" && rule.event.is_some() == event);
        let Some(rule) = rule else {
            return "None".to_owned();
        };
        let usual = if event {
            &other_named.outcome
        } else {
            &unnamed.outcome
        };
        let expected = if usual == "yield" { "throw" } else { usual };
        if rule.outcome == expected {
            "None".to_owned()
        } else {
            format!("Some({})", action(&rule.outcome))
        }
    };
    half.text.push(String::new());
    half.text
        .push(format!("    pub type Item = {};", shared.types.path(&out)));
    half.text.push(String::new());
    half.text
        .push("    /// What the SDK does with each event, as observed.".to_owned());
    half.text.push(format!(
        "    pub static RULES: StreamRules = StreamRules {{ named: &[{}], other_named: {}, unnamed: {}, empty_data: {}, done_marker: ({}, {}) }};",
        named.join(", "),
        action(&other_named.outcome),
        action(&unnamed.outcome),
        action(&empty.outcome),
        done(false),
        done(true)
    ));
    push(
        half.text,
        &[
            "",
            "    /// Interprets a response whose body is still arriving.",
            "    pub fn open(status: u16, headers: Headers, body: Box<dyn Body>) -> Result<EventStream<Item>, Error> {",
            "        if !crate::meta::is_success(status) {",
            "            let (status, headers, body) = Response { status, headers, body }.read_all(crate::client::ERROR_BODY_LIMIT)?;",
            "            return Err(Error::Api(ApiError::new(status, &headers, &body, crate::meta::error_class(status))));",
            "        }",
            "        Ok(EventStream::new(status, headers, body, &RULES, <Item as Decode>::decode))",
            "    }",
            "",
            "    pub fn call<T: Transport>(client: &mut Client<T>, args: &Args) -> Result<EventStream<Item>, Error> {",
            "        let request = request(&client.config, args)?;",
            "        let response = client.transport.send(request)?;",
            "        open(response.status, response.headers, response.body)",
            "    }",
        ],
    );
    half.shared_text.dispatch_stream.push(format!(
        "        {} => {}::open(status, headers, body).map(collect),",
        rs(&half.op.id),
        half.rust_path
    ));
    half.outcome.response = "stream";
    half.outcome.output = Some(out);
}

/// A result the SDK wraps or rearranges the body into.
fn shaped_half(shared: &mut Shared<'_>, result: &ResultModel, at: &OutCtx<'_>, half: &mut Half<'_>) {
    let inventory = shared.inventory;
    let fields: &[(String, crate::facts::Leaf)] = match result.rows.first() {
        Some(ok) if ok.shape.src == "object" => &ok.shape.fields,
        _ => &[],
    };
    let whole = whole_members(result);
    let declared = wrapped_body(result, inventory, &whole);
    let direct: Vec<&str> = fields
        .iter()
        .filter(|(name, leaf)| {
            leaf.src == "body" && leaf.pointer.as_deref() == Some(format!("/{name}").as_str())
        })
        .map(|(name, _)| name.as_str())
        .collect();
    if let Some(declared) = declared {
        let member = whole.first().copied().unwrap_or("undefined");
        half.outcome.notes.push(format!(
            "the SDK returns the body as member {member} of its result; the generated function returns the body itself"
        ));
        half.outcome.project = Some(Project::Member(member.to_owned()));
        let out = at.lower(&mut shared.types, &declared, "Output");
        half.decode(&shared.types, out);
    } else if !direct.is_empty() {
        let out = at.lower(&mut shared.types, &result.wire, "Output");
        let held = shared.types.struct_of(&out).map(|item| {
            let wires: Vec<String> = match &item.body {
                ItemBody::Struct { fields } => {
                    fields.iter().map(|field| field.wire.clone()).collect()
                }
                _ => Vec::new(),
            };
            (item.key.clone(), wires)
        });
        let Some((key, wires)) = held else {
            half.fail("the result type has no generated struct".to_owned());
            return;
        };
        let dropped: Vec<&str> = wires
            .iter()
            .map(String::as_str)
            .filter(|wire| !direct.contains(wire))
            .collect();
        if !dropped.is_empty() {
            shared
                .types
                .retain_fields(&key, |field| direct.contains(&field.wire.as_str()));
            half.outcome.notes.push(format!(
                "members the SDK adds to the result are not part of the body and are left out: {}",
                dropped.join(", ")
            ));
        }
        let added: Vec<&str> = fields
            .iter()
            .map(|(name, _)| name.as_str())
            .filter(|name| {
                !direct.contains(name) && !dropped.contains(name) && !whole.contains(name)
            })
            .collect();
        if !added.is_empty() {
            half.outcome.notes.push(format!(
                "result members the SDK computes are not generated: {}",
                added.join(", ")
            ));
        }
        half.outcome.project = Some(Project::Fields {
            names: direct.iter().map(|name| (*name).to_owned()).collect(),
            ignore: fields
                .iter()
                .map(|(name, _)| name.as_str())
                .filter(|name| !direct.contains(name))
                .map(str::to_owned)
                .collect(),
        });
        half.decode(&shared.types, out);
    } else if !matches!(result.wire, TypeRef::Unsupported { .. }) {
        half.outcome.notes.push(
            "the SDK rearranges the body in a way that was not derived; the generated function decodes the declared type from the body"
                .to_owned(),
        );
        let out = at.lower(&mut shared.types, &result.wire, "Output");
        half.decode(&shared.types, out);
    } else {
        half.fail("the SDK rearranges the body and the declared type is unsupported".to_owned());
    }
}

/// Emits one operation and says what became of it.
pub fn operation(shared: &mut Shared<'_>, op: &Operation, shared_text: &mut OpText) -> OpOutcome {
    let facts = shared.facts;
    let probe = facts.observations.ops.get(&op.id);
    let result = facts.observations.results.get(&op.id);
    let mut outcome = OpOutcome::new(&op.id);
    // Argument types are lowered even when no request can be generated, so a
    // gap can name the types it blocks.
    let op_module: Vec<String> = op.path[..op.path.len().saturating_sub(1)]
        .iter()
        .map(|part| mod_name(part))
        .collect();
    let type_module = module_of(&op.loc.file);
    let items_before = shared.types.items().len();
    let mut op_hint = pascal(&op.path.join(" "));
    if op.overloads > 1 {
        op_hint.push_str(&op.overload.to_string());
    }
    let mut args = Args {
        op,
        names: Vec::new(),
        types: Vec::new(),
    };
    for param in &op.params {
        let wanted = snake(&param.name);
        let mut name = wanted.clone();
        let mut n = 2;
        while args.names.contains(&name) {
            name = format!("{wanted}_{n}");
            n += 1;
        }
        args.names.push(name);
        let ctx = Ctx {
            module: type_module.clone(),
            hint: format!("{op_hint}{}", pascal(&param.name)),
            owner: format!("{} parameter {}", op.id, param.name),
            op: Some(op.id.clone()),
            loc: Some(param.loc.clone()),
            ..Ctx::default()
        };
        args.types.push(shared.types.lower(&param.ty, &ctx));
    }
    outcome.arg_types = args.types.clone();

    let model = match probe {
        Some(probe) if probe.status == "wire" => probe.request.as_ref(),
        _ => None,
    };
    let Some(model) = model else {
        outcome.request_why = Some(match probe {
            Some(probe) => format!(
                "{}: {}",
                probe.status,
                probe.why.as_deref().unwrap_or("no request was observed")
            ),
            None => "the operation was not probed".to_owned(),
        });
        return outcome;
    };
    let template = template(model);
    outcome.endpoint = Some(format!("{} {template}", model.method));
    outcome.notes.extend(model.notes.iter().cloned());
    if model.body_kind != "none" && model.body_kind != "json" {
        outcome.request_why = Some(format!(
            "the request body is {}, which is not generated",
            if model.body_kind == "form" {
                "multipart form data"
            } else {
                &model.body_kind
            }
        ));
        return outcome;
    }
    if op.params.iter().any(|param| param.rest) {
        outcome.request_why = Some("the method takes a variable number of arguments".to_owned());
        return outcome;
    }
    let new_items = |shared: &Shared<'_>| -> Vec<String> {
        shared.types.items()[items_before..]
            .iter()
            .map(|item| item.key.clone())
            .collect()
    };
    let lines = match request_lines(shared, &args, model, &mut outcome) {
        Ok(lines) => lines,
        Err(blocked) => {
            outcome.request_why = Some(blocked);
            outcome.items = new_items(shared);
            return outcome;
        }
    };

    // The Rust module for the operation.
    let fn_name = shared.op_name(&op_module, &mod_name(&op.method), op);
    let mut path = op_module.clone();
    path.push(fn_name.clone());
    let rust = format!("ops::{}", path.join("::"));
    let rust_path = format!("crate::{rust}");
    outcome.rust = Some(rust);
    outcome.request = "generated";

    let mut text: Vec<String> = vec![
        format!(
            "/// `{}` (`{}:{}`): {} {template}",
            op.id, op.loc.file, op.loc.line, model.method
        ),
        format!("pub mod {fn_name} {{"),
    ];
    push(
        &mut text,
        &[
            "    #[allow(unused_imports)]",
            "    use crate::client::{Client, Config};",
            "    #[allow(unused_imports)]",
            "    use crate::rt::*;",
            "",
        ],
    );
    text.push(format!("    pub const ID: &str = {};", rs(&op.id)));
    push(
        &mut text,
        &[
            "",
            "    #[derive(Debug, Clone, PartialEq)]",
            "    pub struct Args {",
        ],
    );
    for (i, param) in op.params.iter().enumerate() {
        let ty = shared.types.path(&args.types[i]);
        text.push(if param.optional {
            format!("        pub {}: Option<{ty}>,", args.names[i])
        } else {
            format!("        pub {}: {ty},", args.names[i])
        });
    }
    push(
        &mut text,
        &[
            "    }",
            "",
            "    /// Positional arguments as JSON, in the order the SDK method takes them.",
            "    #[allow(unused_variables)]",
            "    pub fn args_from_json(args: &[Json], cx: &mut Cx) -> Result<Args, DecodeError> {",
        ],
    );
    let decoded: Vec<String> = op
        .params
        .iter()
        .enumerate()
        .map(|(i, param)| {
            format!(
                "{}: api::{}(cx, args, {i})?",
                args.names[i],
                if param.optional { "opt_arg" } else { "arg" }
            )
        })
        .collect();
    text.push(format!("        Ok(Args {{ {} }})", decoded.join(", ")));
    push(
        &mut text,
        &[
            "    }",
            "",
            "    /// The request the SDK sends for these arguments. Nothing is sent.",
            "    #[allow(unused_variables, unused_mut)]",
            "    pub fn request(config: &Config, args: &Args) -> Result<Request, BuildError> {",
        ],
    );
    text.extend(lines.iter().map(|line| format!("        {line}")));
    text.push("    }".to_owned());

    // Response.
    let at = OutCtx {
        op,
        module: type_module,
        hint: &op_hint,
    };
    let mut half = Half {
        op,
        rust_path: &rust_path,
        text: &mut text,
        shared_text,
        outcome: &mut outcome,
    };
    match (result, result.and_then(|result| result.rows.first())) {
        (Some(result), Some(ok)) => match result.kind.as_str() {
            "unknown" | "void" => half.fail(
                result
                    .why
                    .clone()
                    .unwrap_or_else(|| format!("the result is {}", result.kind)),
            ),
            "raw" => half.raw(),
            "stream" => stream_half(shared, result, &at, &mut half),
            _ if ok.outcome != "value" => {
                half.fail("a 200 response did not produce a value".to_owned());
            }
            "json" => {
                let out = at.lower(&mut shared.types, &result.wire, "Output");
                half.decode(&shared.types, out);
            }
            _ => shaped_half(shared, result, &at, &mut half),
        },
        _ => half.fail("no response was interpreted".to_owned()),
    }
    for (name, leaf) in result.map_or(&[][..], |result| &result.extras) {
        let from = if leaf.src == "header" {
            format!(
                " from the {} response header",
                leaf.name.as_deref().unwrap_or("undefined")
            )
        } else {
            String::new()
        };
        outcome.notes.push(format!(
            "the SDK adds {name} to the result{from}; read it from Reply.headers"
        ));
    }
    text.push("}".to_owned());
    text.push(String::new());
    shared_text.entries.push(Entry {
        module: op_module,
        name: fn_name,
        text: text.join("\n"),
    });
    shared_text.dispatch_request.push(format!(
        "        {} => build(args, {rust_path}::args_from_json, |a| {rust_path}::request(config, a)),",
        rs(&op.id)
    ));
    shared_text.meta.push(format!(
        "    ({}, {}, {}),",
        rs(&op.id),
        rs(&model.method),
        rs(&template)
    ));
    outcome.items = new_items(shared);
    outcome
}
