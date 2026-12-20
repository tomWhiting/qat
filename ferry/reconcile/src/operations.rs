//! Pairing SDK operations with specification operations by the request that
//! was observed, then relating inputs, bodies and results.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ferry_rt::Json;

use crate::doc::unescape_segment;
use crate::ir::{Body, Inventory, Kind, Operation, Ty, truthy, ty};
use crate::spec::{Additional, SpecDoc, SpecOp, SpecParam, SpecResponse, View};
use crate::transfer::{Mapping, MemberTransfer, Transfer};
use crate::walk::{
    Member, Reconciler, Via, Where, component_of, fields_of, flatten, names_of, object_schema,
    objectish, owners_of, peel,
};
use crate::{Error, js, output};

/// What reconciliation records for one SDK operation.
#[derive(Debug, Default)]
pub struct OpJoin {
    /// The matched specification operation id.
    pub spec: Option<String>,
    /// Operations with the same method and path shape that were considered.
    pub candidates: Vec<String>,
    pub why: Option<String>,
    /// SDK input source to the specification position it feeds.
    pub params: Vec<(Vec<String>, String)>,
}

/// A specification operation with its path reduced to a shape.
struct Shaped {
    op: usize,
    /// The path with each parameter written `{}` and no query suffix.
    template: String,
    /// Parameter names in the path, in order.
    names: Vec<String>,
    /// Query pairs written after `?` in the path key.
    suffix: Vec<(String, String)>,
}

enum PathPart {
    Literal(String),
    Input(Vec<String>),
}

enum Placement {
    Body {
        key: String,
        via: Rc<Transfer>,
    },
    BodyRoot {
        via: Rc<Transfer>,
    },
    Query {
        name: String,
        scalar: bool,
    },
    Header {
        name: String,
        whole: bool,
        joined: bool,
    },
    Elsewhere,
}

struct Binding {
    source: Vec<String>,
    optional: bool,
    status: String,
    placements: Vec<Placement>,
    /// Slots the input was seen to change without being copied into them.
    effects: Vec<String>,
}

/// The observed request of an SDK operation.
struct Request {
    method: String,
    path: Vec<PathPart>,
    const_query: Vec<(String, Option<String>)>,
    base_headers: Vec<String>,
    body_kind: String,
    const_body: Vec<String>,
    bindings: Vec<Binding>,
}

fn text(value: &Json, key: &str) -> String {
    value
        .get(key)
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn list<'j>(value: &'j Json, key: &str) -> &'j [Json] {
    value.get(key).and_then(Json::as_array).unwrap_or(&[])
}

fn strings(value: &Json, key: &str) -> Vec<String> {
    list(value, key)
        .iter()
        .filter_map(Json::as_str)
        .map(str::to_owned)
        .collect()
}

/// The first element of each pair in a list of pairs.
fn firsts(value: &Json, key: &str) -> Vec<String> {
    list(value, key)
        .iter()
        .filter_map(|pair| pair.as_array()?.first()?.as_str())
        .map(str::to_owned)
        .collect()
}

impl Request {
    fn read(value: &Json) -> Self {
        let transfer = |placement: &Json| {
            placement
                .get("via")
                .map_or_else(Transfer::same, Transfer::read)
        };
        let placement = |placement: &Json| match placement.get("at").and_then(Json::as_str) {
            Some("body") => Placement::Body {
                key: text(placement, "key"),
                via: transfer(placement),
            },
            Some("body-root") => Placement::BodyRoot {
                via: transfer(placement),
            },
            Some("query") => Placement::Query {
                name: text(placement, "name"),
                scalar: placement.get("style").and_then(Json::as_str) == Some("scalar"),
            },
            Some("header") => Placement::Header {
                name: text(placement, "name"),
                whole: placement.get("prefix").and_then(Json::as_str) == Some("")
                    && placement.get("suffix").and_then(Json::as_str) == Some(""),
                joined: placement.get("join").is_some(),
            },
            _ => Placement::Elsewhere,
        };
        Self {
            method: text(value, "method"),
            path: list(value, "path")
                .iter()
                .map(|part| match part.get("lit") {
                    Some(literal) => {
                        PathPart::Literal(literal.as_str().unwrap_or_default().to_owned())
                    }
                    None => PathPart::Input(strings(part, "source")),
                })
                .collect(),
            const_query: list(value, "constQuery")
                .iter()
                .filter_map(|pair| {
                    let pair = pair.as_array()?;
                    let value = pair.get(1).and_then(Json::as_str).map(str::to_owned);
                    Some((pair.first()?.as_str()?.to_owned(), value))
                })
                .collect(),
            base_headers: firsts(value, "baseHeaders"),
            body_kind: text(value, "bodyKind"),
            const_body: firsts(value, "constBody"),
            bindings: list(value, "bindings")
                .iter()
                .map(|binding| Binding {
                    source: strings(binding, "source"),
                    optional: truthy(binding.get("optional")),
                    status: text(binding, "status"),
                    placements: list(binding, "placements").iter().map(placement).collect(),
                    effects: list(binding, "effects")
                        .iter()
                        .map(|effect| text(effect, "slot"))
                        .collect(),
                })
                .collect(),
        }
    }

    /// The path with each input written `{}`.
    fn template(&self) -> String {
        self.path
            .iter()
            .map(|part| match part {
                PathPart::Literal(literal) => literal.as_str(),
                PathPart::Input(_) => "{}",
            })
            .collect()
    }

    /// Whether a query pair is sent whatever the inputs are.
    fn sends(&self, name: &str, value: &str) -> bool {
        self.const_query
            .iter()
            .any(|(n, v)| n == name && v.as_deref() == Some(value))
    }

    /// Header and query names the request was seen to carry, constant or
    /// fed by an input.
    fn carried(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut add = |name: String| {
            if !out.contains(&name) {
                out.push(name);
            }
        };
        for name in &self.base_headers {
            add(format!("header:{}", name.to_lowercase()));
        }
        for (name, _) in &self.const_query {
            add(format!("query:{name}"));
        }
        for binding in self.bindings.iter().filter(|b| b.status == "bound") {
            for placement in &binding.placements {
                match placement {
                    Placement::Header { name, .. } => {
                        add(format!("header:{}", name.to_lowercase()))
                    }
                    Placement::Query { name, .. } => add(format!("query:{name}")),
                    _ => {}
                }
            }
            for effect in &binding.effects {
                if effect.starts_with("header:") {
                    add(effect.to_lowercase());
                } else if effect.starts_with("query:") {
                    add(effect.clone());
                }
            }
        }
        out
    }
}

/// The slot an effect names, as `header` or `query` and the name, when the
/// name holds no line break.
fn slot_of(effect: &str) -> Option<(&str, &str)> {
    let (place, name) = effect.split_once(':')?;
    (matches!(place, "header" | "query") && !name.contains(js::is_line_terminator))
        .then_some((place, name))
}

/// The path of a specification operation as a shape.
fn shape(op: usize, path: &str) -> Shaped {
    let (bare, query) = match path.split_once('?') {
        Some((bare, query)) => (bare, Some(query)),
        None => (path, None),
    };
    let mut template = String::new();
    let mut names = Vec::new();
    let mut rest = bare;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|at| at + open) else {
            break;
        };
        template.push_str(&rest[..open]);
        template.push_str("{}");
        names.push(rest[open + 1..close].to_owned());
        rest = &rest[close + 1..];
    }
    template.push_str(rest);
    Shaped {
        op,
        template,
        names,
        suffix: query.map(js::query_pairs).unwrap_or_default(),
    }
}

/// The media type of a JSON body among those declared: `application/json`
/// itself, or failing that one whose name the test accepts.
fn json_media(
    media: &[(String, String)],
    accepts: impl Fn(&str) -> bool,
) -> Option<&(String, String)> {
    let exact =
        |name: &str| js::trim(name.split(';').next().unwrap_or_default()) == "application/json";
    media
        .iter()
        .find(|(name, _)| exact(name))
        .or_else(|| media.iter().find(|(name, _)| accepts(name)))
}

fn is_line_stream(media: &str) -> bool {
    js::contains_ignoring_case(media, "jsonl") || js::contains_ignoring_case(media, "ndjson")
}

/// The lowest success response of an operation and its JSON schema.
struct Success<'s> {
    response: Option<&'s SpecResponse>,
    json: Option<&'s str>,
}

fn success_of(spec: &SpecOp) -> Success<'_> {
    let numbered = |status: &str| {
        let bytes = status.as_bytes();
        bytes.len() == 3 && bytes[0] == b'2' && bytes[1..].iter().all(u8::is_ascii_digit)
    };
    let mut numeric: Vec<&SpecResponse> = spec
        .responses
        .iter()
        .filter(|r| numbered(&r.status))
        .collect();
    numeric.sort_by_key(|r| r.status.parse::<u32>().unwrap_or(0));
    let response = numeric
        .first()
        .copied()
        .or_else(|| {
            spec.responses
                .iter()
                .find(|r| r.status.eq_ignore_ascii_case("2xx"))
        })
        .or_else(|| spec.responses.iter().find(|r| r.status == "default"));
    let Some(response) = response else {
        return Success {
            response: None,
            json: None,
        };
    };
    let found = json_media(&response.content, |m| {
        js::contains_ignoring_case(m, "json") && !is_line_stream(m)
    });
    let json = found
        .map(|(_, pointer)| pointer.as_str())
        .filter(|pointer| !pointer.is_empty());
    Success {
        response: Some(response),
        json,
    }
}

/// How far the type of an input is compared with the schema of the
/// parameter it feeds.
#[derive(Clone, Copy, PartialEq)]
enum Compare {
    /// The input is only part of the value sent, so the types are not
    /// compared.
    Nothing,
    Whole,
    /// The input is a list sent value by value: its elements are compared
    /// unless the schema is itself an array.
    Elements,
}

impl Compare {
    fn listed(as_list: bool) -> Self {
        if as_list {
            Compare::Elements
        } else {
            Compare::Whole
        }
    }
}

/// The type an SDK input has, and where findings about it are reported.
struct Source<'a> {
    ty: Option<Ty>,
    place: Where,
    owners: Vec<&'a str>,
}

/// The item type of a class whose instances are async iterable.
fn stream_item(rec: &Reconciler<'_>, t: &Ty, depth: usize) -> Option<Ty> {
    if depth > 16 {
        return None;
    }
    match &t.kind {
        Kind::Intersection(of) | Kind::Union(of) => {
            of.iter().find_map(|part| stream_item(rec, part, depth + 1))
        }
        Kind::Nullable(of) => stream_item(rec, of, depth + 1),
        Kind::Ref(id) => match &rec.defs.get(id)?.body {
            Body::Class { stream, .. } => stream.clone(),
            Body::Alias(of) => stream_item(rec, of, depth + 1),
            _ => None,
        },
        _ => None,
    }
}

/// The member path at which a result shape holds the whole response body.
fn body_at<'j>(shape: &'j Json, path: &mut Vec<&'j str>) -> bool {
    match shape.get("src").and_then(Json::as_str) {
        Some("body") => shape.get("pointer").and_then(Json::as_str) == Some(""),
        Some("object") => {
            for pair in list(shape, "fields") {
                let (Some(name), Some(leaf)) =
                    (pair_name(pair), pair.as_array().and_then(|p| p.get(1)))
                else {
                    continue;
                };
                path.push(name);
                if body_at(leaf, path) {
                    return true;
                }
                path.pop();
            }
            false
        }
        _ => false,
    }
}

fn pair_name(pair: &Json) -> Option<&str> {
    pair.as_array()?.first()?.as_str()
}

/// Whether any part of a result shape was copied from the response body.
fn body_derived(leaf: &Json, depth: usize) -> bool {
    match leaf.get("src").and_then(Json::as_str) {
        Some("body") => true,
        _ if depth > 12 => false,
        Some("array") => list(leaf, "items")
            .iter()
            .any(|item| body_derived(item, depth + 1)),
        Some("object") => list(leaf, "fields")
            .iter()
            .filter_map(|pair| pair.as_array()?.get(1))
            .any(|inner| body_derived(inner, depth + 1)),
        _ => false,
    }
}

struct Pairing<'a, 'r> {
    rec: &'r mut Reconciler<'a>,
    spec_ops: &'r [SpecOp],
}

impl<'a> Pairing<'a, '_> {
    fn source(&self, op: &Operation, source: &[String]) -> Source<'a> {
        let defs = self.rec.defs;
        let param = source
            .first()
            .and_then(|index| op.params.get(js::array_index(index, op.params.len())?));
        let Some(param) = param else {
            return Source {
                ty: None,
                place: Where::op(&op.id),
                owners: Vec::new(),
            };
        };
        let Some(member) = source.get(1) else {
            return Source {
                ty: Some(Rc::clone(param)),
                place: Where::op(&op.id),
                owners: Vec::new(),
            };
        };
        let field = fields_of(defs, param)
            .and_then(|fields| fields.into_iter().find(|f| &*f.name == member.as_str()));
        let owners = owners_of(defs, param, member);
        let place = match owners.first() {
            Some(owner) => Where::def_field(owner, member),
            None => Where::op_field(&op.id, &source.join(".")),
        };
        Source {
            ty: field.map(|f| f.ty),
            place,
            owners,
        }
    }

    /// The element type of a list sent as repeated or joined values.
    fn elements(&self, t: &Ty, depth: usize) -> Ty {
        let peeled = peel(self.rec.defs, t);
        if depth > 8 {
            return Rc::clone(t);
        }
        match &peeled.core.kind {
            Kind::Array(of) => Rc::clone(of),
            Kind::Union(of) => ty(Kind::Union(
                of.iter().map(|m| self.elements(m, depth + 1)).collect(),
            )),
            _ => peeled.core,
        }
    }

    /// Names of a result type and of the types its members hold.
    fn result_names(&self, t: &Ty) -> Vec<String> {
        let defs = self.rec.defs;
        let mut out: Vec<String> = Vec::new();
        let mut add = |t: &Ty| {
            let mut members: Vec<Member<'_>> = Vec::new();
            flatten(defs, t, &mut members, &mut false, 0);
            for member in &members {
                for name in names_of(defs, member) {
                    if !out.contains(&name) {
                        out.push(name);
                    }
                }
            }
        };
        add(t);
        for field in fields_of(defs, t).unwrap_or_default() {
            add(&self.elements(&field.ty, 0));
        }
        out
    }

    /// A schema and its alternatives, as views.
    fn shapes(&self, view: &Rc<View>) -> Result<Vec<Rc<View>>, Error> {
        let mut out = vec![Rc::clone(view)];
        for pointer in self.rec.alternatives(view)? {
            out.push(self.rec.doc.view(&pointer)?);
        }
        Ok(out)
    }

    /// Names of the component schemas a schema is, or holds one level down.
    fn schema_names(&self, pointer: &str) -> Result<Vec<String>, Error> {
        let mut out: Vec<String> = Vec::new();
        let view = self.rec.doc.view(pointer)?;
        let mut facing = vec![Rc::clone(&view)];
        for shape in self.shapes(&view)? {
            for (_, at) in shape.properties.iter() {
                let inner = self.rec.doc.view(at)?;
                facing.push(match &inner.items {
                    Some(items) => self.rec.doc.view(items)?,
                    None => inner,
                });
            }
        }
        for view in facing {
            for shape in self.shapes(&view)? {
                if let Some(name) = component_of(&shape.pointer)
                    && !out.contains(&name)
                {
                    out.push(name);
                }
            }
        }
        Ok(out)
    }

    /// Records that an input feeds a declared parameter and compares the two.
    fn feed(
        &mut self,
        op: &Operation,
        join: &mut OpJoin,
        fed: &mut HashSet<String>,
        param: &SpecParam,
        source: &[String],
        compare: Compare,
    ) -> Result<(), Error> {
        fed.insert(param.pointer.clone());
        join.params.push((source.to_vec(), param.pointer.clone()));
        let from = self.source(op, source);
        self.rec
            .mark(&param.pointer, &Where::op(&op.id), Some(source));
        let Some(schema) = &param.schema else {
            return Ok(());
        };
        let view = self.rec.doc.view(schema)?;
        if !from.owners.is_empty()
            && let Some(member) = source.get(1)
        {
            self.rec.join_field(&from.owners, member, schema, &view)?;
        }
        match &from.ty {
            Some(declared) if compare != Compare::Nothing => {
                let facing = if compare == Compare::Elements && !view.has_kind("array") {
                    self.elements(declared, 0)
                } else {
                    Rc::clone(declared)
                };
                self.rec.walk(&facing, schema, &None, &from.place, false)
            }
            _ => {
                self.rec.mark_view(&view, &from.place);
                Ok(())
            }
        }
    }

    /// Relates the inputs of a request to the parameters and body the
    /// specification operation declares.
    fn relate(
        &mut self,
        op: &Operation,
        request: &Request,
        entry: &Shaped,
        join: &mut OpJoin,
    ) -> Result<(), Error> {
        let spec = &self.spec_ops[entry.op];
        let here = Where::op(&op.id);
        let mut fed: HashSet<String> = HashSet::new();
        let missing = |rec: &mut Reconciler<'a>, source: &[String], what: String| {
            let place = Where::op_field(&op.id, &source.join("."));
            rec.disagree(
                "parameter-missing-in-spec",
                &place,
                Some(&spec.pointer),
                what,
            );
        };
        let declared = |location: &str, matches: &dyn Fn(&str) -> bool| {
            spec.params
                .iter()
                .find(|p| p.location == location && matches(&p.name))
        };

        // Path inputs pair with template names by position.
        let inputs = request.path.iter().filter_map(|part| match part {
            PathPart::Input(source) => Some(source),
            PathPart::Literal(_) => None,
        });
        for (source, name) in inputs.zip(&entry.names) {
            match declared("path", &|declared| declared == name) {
                Some(param) => self.feed(op, join, &mut fed, param, source, Compare::Whole)?,
                None => {
                    let what =
                        format!("the path names {{{name}}} but declares no parameter for it");
                    missing(self.rec, source, what);
                }
            }
        }

        struct BodyKey<'r> {
            source: &'r [String],
            key: &'r str,
            via: &'r Rc<Transfer>,
            optional: bool,
        }
        let mut body_keys: Vec<BodyKey<'_>> = Vec::new();
        let mut body_roots: Vec<(&[String], &Rc<Transfer>)> = Vec::new();
        for binding in request.bindings.iter().filter(|b| b.status == "bound") {
            let source = binding.source.as_slice();
            for placement in &binding.placements {
                match placement {
                    Placement::Query { name, scalar } => {
                        let listed = format!("{name}[]");
                        match declared("query", &|declared| declared == name || declared == listed)
                        {
                            Some(param) => self.feed(
                                op,
                                join,
                                &mut fed,
                                param,
                                source,
                                Compare::listed(!scalar),
                            )?,
                            None => {
                                let what = format!(
                                    "the SDK sends query parameter {name}; the operation declares none by that name"
                                );
                                missing(self.rec, source, what);
                            }
                        }
                    }
                    Placement::Header {
                        name,
                        whole,
                        joined,
                    } => {
                        let lower = name.to_lowercase();
                        let compare = if *whole {
                            Compare::listed(*joined)
                        } else {
                            Compare::Nothing
                        };
                        match declared("header", &|declared| declared.to_lowercase() == lower) {
                            Some(param) => self.feed(op, join, &mut fed, param, source, compare)?,
                            None => {
                                let what = format!(
                                    "the SDK sends header {name}; the operation declares none by that name"
                                );
                                missing(self.rec, source, what);
                            }
                        }
                    }
                    Placement::Body { key, via } => {
                        body_keys.push(BodyKey {
                            source,
                            key,
                            via,
                            optional: binding.optional,
                        });
                    }
                    Placement::BodyRoot { via } => body_roots.push((source, via)),
                    Placement::Elsewhere => {}
                }
            }
            // An input that changes a header or query value without being
            // copied into it still feeds the parameter declared for that
            // name.
            for effect in &binding.effects {
                let Some((location, name)) = slot_of(effect) else {
                    continue;
                };
                let lower = name.to_lowercase();
                let param = if location == "header" {
                    declared("header", &|declared| declared.to_lowercase() == lower)
                } else {
                    declared("query", &|declared| declared == name)
                };
                if let Some(param) = param
                    && !fed.contains(&param.pointer)
                {
                    self.feed(op, join, &mut fed, param, source, Compare::Elements)?;
                }
            }
        }

        // Declared parameters nothing feeds.
        let baseline: HashSet<String> = request
            .base_headers
            .iter()
            .map(|name| name.to_lowercase())
            .collect();
        for param in &spec.params {
            if fed.contains(&param.pointer) {
                continue;
            }
            let constant = match param.location.as_str() {
                "header" => baseline.contains(&param.name.to_lowercase()),
                "query" => request
                    .const_query
                    .iter()
                    .any(|(name, _)| *name == param.name),
                _ => false,
            };
            if constant {
                self.rec.mark(&param.pointer, &here, None);
                if let Some(schema) = &param.schema {
                    let view = self.rec.doc.view(schema)?;
                    self.rec.mark_view(&view, &here);
                }
                continue;
            }
            let named = request
                .bindings
                .iter()
                .find(|b| b.source.last() == Some(&param.name) && b.status != "bound");
            let detail = format!(
                "{} {} parameter {} is fed by no SDK input{}",
                if param.required {
                    "required"
                } else {
                    "optional"
                },
                param.location,
                param.name,
                named.map_or_else(String::new, |binding| format!(
                    " (an input named {} exists; its probe ended {})",
                    param.name, binding.status
                ))
            );
            self.rec.disagree(
                "parameter-missing-in-sdk",
                &here,
                Some(&param.pointer),
                detail,
            );
        }

        // Body.
        let Some(body) = &spec.body else {
            if request.body_kind != "none" || !body_keys.is_empty() {
                let detail = "the SDK sends a request body; the operation declares none";
                self.rec
                    .disagree("other", &here, Some(&spec.pointer), detail.to_owned());
            }
            return Ok(());
        };
        self.rec.mark(&body.pointer, &here, None);
        let json = json_media(&body.content, |m| js::contains_ignoring_case(m, "json"))
            .map(|(_, pointer)| pointer.as_str())
            .filter(|pointer| !pointer.is_empty());
        let Some(pointer) = json.filter(|_| request.body_kind == "json") else {
            if request.body_kind == "none" && body.required {
                let detail = "the operation requires a request body; the SDK sent none with required inputs only";
                self.rec
                    .disagree("other", &here, Some(&body.pointer), detail.to_owned());
            }
            return Ok(());
        };
        let view = self.rec.doc.view(pointer)?;
        self.rec.mark_view(&view, &here);
        for (source, via) in &body_roots {
            if let Some(declared) = self.source(op, source).ty {
                self.rec
                    .walk(&declared, pointer, &Some(Rc::clone(via)), &here, false)?;
            }
        }
        if body_keys.is_empty() {
            return Ok(());
        }
        let shapes = if view.variants.is_some() {
            self.shapes(&view)?.split_off(1)
        } else {
            vec![Rc::clone(&view)]
        };
        let schema = object_schema(&shapes, &view.pointer);
        let additional = Additional::schema(schema.additional.as_ref());
        // In first-use order, as the reference keeps them.
        let mut consumed: Vec<&str> = Vec::new();
        for name in request.const_body.iter().map(String::as_str) {
            if !consumed.contains(&name) {
                consumed.push(name);
            }
        }
        for item in &body_keys {
            if !consumed.contains(&item.key) {
                consumed.push(item.key);
            }
            let from = self.source(op, item.source);
            let whole = item.source.len() == 1;
            let via: Via = Some(Rc::clone(item.via));
            let Some(pointers) = schema.properties.get(item.key) else {
                if whole {
                    match (additional, &from.ty) {
                        (Some(additional), Some(declared)) => {
                            self.rec
                                .walk(declared, additional, &via, &from.place, true)?;
                        }
                        _ => {
                            let detail = format!(
                                "argument {} is sent as body member {}, which the request schema does not declare",
                                item.source[0], item.key
                            );
                            self.rec.disagree(
                                "member-missing-in-spec",
                                &from.place,
                                Some(&schema.pointer),
                                detail,
                            );
                        }
                    }
                }
                continue;
            };
            for at in pointers {
                join.params.push((item.source.to_vec(), at.clone()));
                self.rec.mark(at, &from.place, Some(item.source));
                // A whole argument placed at one member.
                if let (true, Some(declared)) = (whole, &from.ty) {
                    self.rec.walk(declared, at, &via, &from.place, true)?;
                }
            }
            if whole {
                let required = schema.required.contains(item.key);
                if item.optional == required {
                    let side = |optional: bool| if optional { "optional" } else { "required" };
                    let detail = format!(
                        "{} is {} in the SDK and {} in the specification",
                        item.key,
                        side(item.optional),
                        side(!required)
                    );
                    self.rec
                        .disagree("optionality", &from.place, Some(&pointers[0]), detail);
                }
            }
        }
        // An argument whose members are placed in the body is walked whole,
        // under the member-to-wire mapping that was observed.
        let mut args: Vec<&str> = Vec::new();
        for item in body_keys.iter().filter(|item| item.source.len() == 2) {
            if !args.contains(&item.source[0].as_str()) {
                args.push(&item.source[0]);
            }
        }
        for arg in &args {
            let Some(param) = js::array_index(arg, op.params.len()).map(|at| &op.params[at]) else {
                continue;
            };
            let of_arg = |source: &[String]| source.len() == 2 && source[0] == *arg;
            let mut mapping = Mapping {
                rest: true,
                ..Mapping::default()
            };
            for item in body_keys.iter().filter(|item| of_arg(item.source)) {
                mapping.members.push(MemberTransfer {
                    wire: item.key.to_owned(),
                    from: item.source[1].clone(),
                    via: Rc::clone(item.via),
                });
            }
            for binding in request.bindings.iter().filter(|b| of_arg(&b.source)) {
                if mapping.members.iter().any(|m| m.from == binding.source[1]) {
                    continue;
                }
                // Bound elsewhere, or seen to change nothing: not part of
                // the body.
                if binding.status == "bound" || binding.status == "none" {
                    mapping.dropped.push(binding.source[1].clone());
                }
            }
            for name in &consumed {
                if !mapping.members.iter().any(|m| m.wire == *name) {
                    mapping.constants.push((*name).to_owned());
                }
            }
            self.rec.walk(
                param,
                pointer,
                &Some(Transfer::object(mapping)),
                &here,
                false,
            )?;
        }
        if args.is_empty() {
            for (name, pointers) in schema.properties.iter() {
                if !consumed.contains(&name) {
                    let detail = format!("request property {name} is fed by no SDK input");
                    self.rec
                        .disagree("member-missing-in-sdk", &here, Some(&pointers[0]), detail);
                }
            }
        }
        Ok(())
    }

    /// Relates what the SDK made of responses to the responses declared.
    fn relate_result(&mut self, op: &Operation, result: &Json, spec: &SpecOp) -> Result<(), Error> {
        let defs = self.rec.defs;
        let here = Where::op(&op.id);
        let found = success_of(spec);
        let rows = list(result, "rows");
        for row in rows {
            let status = row.get("status");
            let failed = matches!(status, Some(Json::Number(n)) if n.as_f64() >= 400.0);
            if !failed || row.get("outcome").and_then(Json::as_str) == Some("stalled") {
                continue;
            }
            let status = status.map(Json::to_text).unwrap_or_default();
            if let Some(declared) = spec.responses.iter().find(|r| r.status == status) {
                self.rec.mark(&declared.pointer, &here, None);
            }
        }
        let Some(success) = found.response else {
            let detail = "the operation declares no success response";
            self.rec
                .disagree("other", &here, Some(&spec.pointer), detail.to_owned());
            return Ok(());
        };
        self.rec.mark(&success.pointer, &here, None);
        let media: Vec<&str> = success
            .content
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        let pick = |test: &dyn Fn(&str) -> bool| {
            let (_, pointer) = success.content.iter().find(|(name, _)| test(name))?;
            (!pointer.is_empty()).then_some(pointer.as_str())
        };
        let json = found.json;
        let Some(wire) = result.get("wire") else {
            return Ok(());
        };
        let wire = Inventory::read_type(wire, "observations/results/wire")?;
        match result.get("kind").and_then(Json::as_str) {
            Some("json") => {
                if let Some(json) = json {
                    self.rec.walk(&wire, json, &None, &here, false)?;
                } else if !media.is_empty() {
                    let detail = format!(
                        "the SDK decodes JSON; the success response declares {}",
                        media.join(", ")
                    );
                    self.rec
                        .disagree("other", &here, Some(&success.pointer), detail);
                }
            }
            Some("stream") => {
                let item = stream_item(self.rec, &wire, 0)
                    .or_else(|| stream_item(self.rec, &op.awaited, 0));
                let lines = result
                    .get("stream")
                    .and_then(|s| s.get("framing"))
                    .and_then(Json::as_str)
                    == Some("jsonl");
                let target = if lines {
                    pick(&is_line_stream)
                } else {
                    pick(&|m| {
                        js::trim(m.split(';').next().unwrap_or_default()) == "text/event-stream"
                    })
                };
                let streams =
                    |m: &&str| js::contains_ignoring_case(m, "event-stream") || is_line_stream(m);
                if let (Some(item), Some(target)) = (&item, target) {
                    self.rec.walk(item, target, &None, &here, false)?;
                } else if !media.iter().any(streams) {
                    let declared = if media.is_empty() {
                        "no content".to_owned()
                    } else {
                        media.join(", ")
                    };
                    let detail = format!(
                        "the SDK returns a stream; the success response declares {declared}"
                    );
                    self.rec
                        .disagree("other", &here, Some(&success.pointer), detail);
                }
            }
            Some("shaped") => {
                let ok = rows
                    .iter()
                    .find(|row| row.get("case").and_then(Json::as_str) == Some("ok"));
                let (Some(shape), Some(json)) = (ok.and_then(|row| row.get("shape")), json) else {
                    return Ok(());
                };
                let mut path = Vec::new();
                if body_at(shape, &mut path) && !path.is_empty() {
                    // An envelope: the body is one member of the result.
                    let mut current = Some(Rc::clone(&wire));
                    for segment in &path {
                        current = current
                            .and_then(|t| fields_of(defs, &t))
                            .and_then(|fields| fields.into_iter().find(|f| &*f.name == *segment))
                            .map(|f| f.ty);
                    }
                    if let Some(current) = current {
                        let core = peel(defs, &current).core;
                        let unreadable = matches!(
                            core.kind,
                            Kind::Json | Kind::Unsupported { .. } | Kind::Undefined | Kind::Never
                        );
                        if !unreadable {
                            let inner = match &current.kind {
                                Kind::Nullable(of) => of,
                                _ => &current,
                            };
                            return self.rec.walk(inner, json, &None, &here, false);
                        }
                    }
                }
                if shape.get("src").and_then(Json::as_str) == Some("object")
                    && objectish(defs, &wire)
                {
                    // Members copied from the body one by one. The sample
                    // shows one alternative of the result, so members it
                    // does not show are read under their own names; the ones
                    // the SDK sets itself are left out.
                    let mut mapping = Mapping {
                        rest: true,
                        ..Mapping::default()
                    };
                    let top = self.rec.doc.view(json)?;
                    let mut declared: HashSet<String> = HashSet::new();
                    for shape in self.shapes(&top)? {
                        declared.extend(shape.properties.keys().map(str::to_owned));
                    }
                    for pair in list(shape, "fields") {
                        let (Some(name), Some(leaf)) =
                            (pair_name(pair), pair.as_array().and_then(|p| p.get(1)))
                        else {
                            continue;
                        };
                        let src = leaf.get("src").and_then(Json::as_str);
                        let direct = (src == Some("body"))
                            .then(|| leaf.get("pointer").and_then(Json::as_str))
                            .flatten()
                            .and_then(|pointer| pointer.strip_prefix('/'))
                            .filter(|segment| !segment.is_empty() && !segment.contains('/'))
                            .map(unescape_segment);
                        if let Some(direct) = direct {
                            if direct != name {
                                mapping.members.push(MemberTransfer {
                                    wire: direct,
                                    from: name.to_owned(),
                                    via: Transfer::same(),
                                });
                            }
                        } else if src == Some("body")
                            || !(matches!(src, Some("array" | "object"))
                                && (body_derived(leaf, 0) || declared.contains(name)))
                        {
                            mapping.dropped.push(name.to_owned());
                        }
                    }
                    for name in firsts(result, "extras") {
                        if !mapping.dropped.contains(&name) {
                            mapping.dropped.push(name);
                        }
                    }
                    let plain = mapping.members.is_empty() && mapping.dropped.is_empty();
                    let via = (!plain).then(|| Transfer::object(mapping));
                    self.rec.walk(&wire, json, &via, &here, false)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// A candidate specification operation with what speaks for and against it.
struct Ranked<'s> {
    candidate: &'s Shaped,
    order: usize,
    /// Headers and query names the request carries that it does not declare.
    undeclared: usize,
    /// Type names its success schema shares with the SDK result.
    shared: usize,
    /// Query pairs of its path key that the request does not send.
    unsatisfied: usize,
}

pub fn run(spec: &[u8], inventory: &Json, observations: &Json) -> Result<Json, Error> {
    let doc = SpecDoc::new(spec)?;
    let inventory = Inventory::read(inventory)?;
    let spec_ops = doc.ops();
    let root = doc.root();
    let info = root.object("info");
    let info_text = |key: &str| {
        info.and_then(|info| info.text(key))
            .unwrap_or_default()
            .to_owned()
    };
    let mut document = output::Document {
        title: info_text("title"),
        version: info_text("version"),
        openapi: root
            .text("openapi")
            .or_else(|| root.text("swagger"))
            .unwrap_or_default()
            .to_owned(),
        servers: Vec::new(),
    };

    let mut prefixes: Vec<String> = vec![String::new()];
    for server in root.array("servers").unwrap_or(&[]) {
        let Some(url) = server.as_object().and_then(|server| server.text("url")) else {
            continue;
        };
        document.servers.push(url.to_owned());
        let path = path_of(url);
        if !path.is_empty() && !prefixes.iter().any(|p| p == path) {
            prefixes.push(path.to_owned());
        }
    }

    let shaped: Vec<Shaped> = spec_ops
        .iter()
        .enumerate()
        .map(|(at, op)| shape(at, &op.path))
        .collect();
    let mut by_template: HashMap<String, Vec<usize>> = HashMap::new();
    for (at, entry) in shaped.iter().enumerate() {
        for prefix in &prefixes {
            by_template
                .entry(format!("{prefix}{}", entry.template))
                .or_default()
                .push(at);
        }
    }

    let results = observations.get("results");
    let probes = observations.get("ops");
    let mut rec = Reconciler::new(doc, &inventory.defs);

    // Members a definition holds that the SDK was seen to set itself are not
    // part of any body, in whichever result the definition appears.
    for op in &inventory.operations {
        let Some(result) = results.and_then(|results| results.get(&op.id)) else {
            continue;
        };
        for name in firsts(result, "extras") {
            for owner in owners_of(&inventory.defs, &op.awaited, &name) {
                rec.sdk_added.insert((owner.to_owned(), name.clone()));
            }
        }
    }

    let mut ops: Vec<(String, OpJoin)> = Vec::new();
    let mut matched: HashSet<&str> = HashSet::new();
    for op in &inventory.operations {
        let Some(probe) = probes.and_then(|probes| probes.get(&op.id)) else {
            continue;
        };
        let request = match probe.get("request") {
            Some(request)
                if probe.get("status").and_then(Json::as_str) == Some("wire")
                    && truthy(Some(request)) =>
            {
                Request::read(request)
            }
            _ => continue,
        };
        let mut join = OpJoin::default();
        let mut pairing = Pairing {
            rec: &mut rec,
            spec_ops: &spec_ops,
        };
        let template = request.template();
        let shapes: Vec<&Shaped> = by_template
            .get(&template)
            .map(|at| at.iter().map(|&i| &shaped[i]).collect())
            .unwrap_or_default();
        let method = request.method.to_uppercase();
        let same_method: Vec<&Shaped> = shapes
            .iter()
            .copied()
            .filter(|s| spec_ops[s.op].method == method)
            .collect();
        join.candidates = same_method
            .iter()
            .map(|s| spec_ops[s.op].id.clone())
            .collect();
        if same_method.is_empty() {
            if let Some(first) = shapes.first() {
                let mut methods: Vec<&str> = Vec::new();
                for s in &shapes {
                    let method = spec_ops[s.op].method.as_str();
                    if !methods.contains(&method) {
                        methods.push(method);
                    }
                }
                let why = format!(
                    "the specification has {template} only for {}; the SDK sent {}",
                    methods.join(", "),
                    request.method
                );
                pairing.rec.disagree(
                    "method",
                    &Where::op(&op.id),
                    Some(&spec_ops[first.op].pointer),
                    why.clone(),
                );
                join.why = Some(why);
            } else {
                join.why = Some(format!("no specification path has the shape {template}"));
            }
            ops.push((op.id.clone(), join));
            continue;
        }
        // A query suffix in a path key is satisfied by constant query pairs
        // of the request. Among candidates the one declaring more of the
        // headers and query names the request was seen to carry is
        // preferred, then the one whose success schema shares more type
        // names with the SDK result, then the one with fewer unsatisfied
        // pairs, then the one with more pairs.
        let carried = request.carried();
        let observed = results.and_then(|results| results.get(&op.id));
        let mine = if same_method.len() > 1 {
            let result = match observed.filter(|observed| truthy(Some(observed))) {
                Some(observed) => match observed.get("wire") {
                    Some(wire) => Inventory::read_type(wire, "observations/results/wire")?,
                    None => Rc::clone(&op.awaited),
                },
                None => Rc::clone(&op.awaited),
            };
            pairing.result_names(&result)
        } else {
            Vec::new()
        };
        let unsent = |candidate: &Shaped| -> Vec<String> {
            candidate
                .suffix
                .iter()
                .filter(|(name, value)| !request.sends(name, value))
                .map(|(name, value)| format!("{name}={value}"))
                .collect()
        };
        let mut ranked: Vec<Ranked<'_>> = Vec::new();
        for (order, candidate) in same_method.iter().copied().enumerate() {
            let candidate_op = &spec_ops[candidate.op];
            let theirs = match success_of(candidate_op).json.filter(|_| !mine.is_empty()) {
                Some(success) => pairing.schema_names(success)?,
                None => Vec::new(),
            };
            let mut declared: HashSet<String> = HashSet::new();
            for param in &candidate_op.params {
                match param.location.as_str() {
                    "header" => declared.insert(format!("header:{}", param.name.to_lowercase())),
                    "query" => declared.insert(format!(
                        "query:{}",
                        param.name.strip_suffix("[]").unwrap_or(&param.name)
                    )),
                    _ => false,
                };
            }
            for (name, _) in &candidate.suffix {
                declared.insert(format!("query:{name}"));
            }
            ranked.push(Ranked {
                candidate,
                order,
                undeclared: carried
                    .iter()
                    .filter(|name| !declared.contains(*name))
                    .count(),
                shared: theirs.iter().filter(|name| mine.contains(name)).count(),
                unsatisfied: unsent(candidate).len(),
            });
        }
        ranked.sort_by(|a, b| {
            a.undeclared
                .cmp(&b.undeclared)
                .then(b.shared.cmp(&a.shared))
                .then(a.unsatisfied.cmp(&b.unsatisfied))
                .then(b.candidate.suffix.len().cmp(&a.candidate.suffix.len()))
                .then(a.order.cmp(&b.order))
        });
        let chosen = &ranked[0];
        let best = chosen.candidate;
        let best_op = &spec_ops[best.op];
        // The candidate that would have been taken on query pairs alone.
        let plain = ranked.iter().filter(|r| r.unsatisfied == 0).min_by(|a, b| {
            b.candidate
                .suffix
                .len()
                .cmp(&a.candidate.suffix.len())
                .then(a.order.cmp(&b.order))
        });
        let over = |other: &Ranked<'_>| {
            let id = &spec_ops[other.candidate.op].id;
            if other.undeclared > chosen.undeclared {
                format!(
                    "{id} does not declare {} of the headers or query names the request carries",
                    other.undeclared - chosen.undeclared
                )
            } else {
                format!(
                    "its success schema shares {} type name{} with the SDK result, against {} for {id}",
                    chosen.shared,
                    if chosen.shared == 1 { "" } else { "s" },
                    other.shared
                )
            }
        };
        if chosen.unsatisfied > 0 {
            let pairs = unsent(best).join("&");
            let reason =
                plain.map_or_else(|| "no candidate has its query pairs sent".to_owned(), over);
            join.why = Some(format!(
                "paired although the request carries no {pairs}: {reason}"
            ));
            let detail = format!(
                "the specification keys the operation with ?{pairs}; the SDK sends no such query pair"
            );
            pairing
                .rec
                .disagree("other", &Where::op(&op.id), Some(&best_op.pointer), detail);
        } else if let Some(plain) = plain
            && plain.order != chosen.order
        {
            join.why = Some(format!(
                "preferred to {}: {}",
                spec_ops[plain.candidate.op].id,
                over(plain)
            ));
        }
        join.spec = Some(best_op.id.clone());
        matched.insert(&best_op.id);
        pairing.rec.mark(&best_op.pointer, &Where::op(&op.id), None);
        pairing.relate(op, &request, best, &mut join)?;
        if let Some(result) = observed.filter(|observed| truthy(Some(observed))) {
            pairing.relate_result(op, result, best_op)?;
        }
        ops.push((op.id.clone(), join));
    }

    let unmatched: Vec<&str> = spec_ops
        .iter()
        .map(|op| op.id.as_str())
        .filter(|id| !matched.contains(id))
        .collect();
    Ok(output::reconciled(
        &document, &spec_ops, ops, &unmatched, &rec,
    ))
}

/// The path of a server URL: the text after its scheme and authority,
/// without trailing slashes.
fn path_of(url: &str) -> &str {
    let scheme = url
        .char_indices()
        .take_while(|(at, c)| {
            if *at == 0 {
                c.is_ascii_alphabetic()
            } else {
                c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')
            }
        })
        .count();
    let rest = match url[scheme..].strip_prefix("://") {
        Some(authority) if scheme > 0 => {
            &authority[authority.find('/').unwrap_or(authority.len())..]
        }
        _ => url,
    };
    rest.trim_end_matches('/')
}
