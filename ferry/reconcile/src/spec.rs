//! Reading an OpenAPI document: pointers resolved, operations listed, and
//! every operation, parameter, body, response, schema, property, variant,
//! literal and constraint named once, in document order.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use ferry_rt::Json;

use crate::doc::{self, Node, Object, child, element};
use crate::{Error, js};

pub const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

pub const CONSTRAINT_KEYWORDS: [&str; 15] = [
    "minLength",
    "maxLength",
    "pattern",
    "format",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "multipleOf",
    "minItems",
    "maxItems",
    "uniqueItems",
    "minProperties",
    "maxProperties",
    "default",
];

/// Schemas nested through `allOf`, `anyOf` and `oneOf` deeper than this are
/// refused rather than followed.
pub const MAX_VIEW_DEPTH: usize = 512;

/// References followed from one position before giving up.
const MAX_HOPS: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct Constraint {
    pub keyword: &'static str,
    pub value: Json,
    pub pointer: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Literal {
    pub value: Node,
    pub pointer: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Discriminator {
    pub property: String,
    /// Tag to the position of the schema it selects, in object order.
    pub mapping: Vec<(String, String)>,
}

/// An `additionalProperties` declaration.
#[derive(Debug, Clone, PartialEq)]
pub enum Additional {
    Schema(String),
    Allowed(bool),
}

impl Additional {
    pub fn schema(this: Option<&Additional>) -> Option<&str> {
        match this {
            Some(Additional::Schema(pointer)) => Some(pointer),
            _ => None,
        }
    }
}

/// Names to values in first-insertion order, as a `Map` keeps them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ordered<V>(Vec<(String, V)>);

impl<V> Ordered<V> {
    pub fn get(&self, key: &str) -> Option<&V> {
        self.0
            .iter()
            .find(|entry| entry.0 == key)
            .map(|entry| &entry.1)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut V> {
        self.0
            .iter_mut()
            .find(|entry| entry.0 == key)
            .map(|entry| &mut entry.1)
    }

    /// Replaces the value of a present key in place; appends an absent one.
    pub fn set(&mut self, key: &str, value: V) {
        match self.get_mut(key) {
            Some(slot) => *slot = value,
            None => self.0.push((key.to_owned(), value)),
        }
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &V)> {
        self.0.iter().map(|entry| (entry.0.as_str(), &entry.1))
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|entry| entry.0.as_str())
    }

    fn take(&mut self) -> Vec<(String, V)> {
        std::mem::take(&mut self.0)
    }
}

/// The structural reading of one schema position after references and
/// wrappers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct View {
    /// Where the structure itself is declared.
    pub pointer: String,
    /// Every pointer passed through to reach it, the starting position first.
    pub trail: Vec<String>,
    pub nullable: bool,
    /// JSON kinds the schema admits. Empty when unconstrained.
    pub kinds: Vec<String>,
    pub literals: Option<Vec<Rc<Literal>>>,
    /// Non-null members of `anyOf` and `oneOf`, when there is more than one.
    pub variants: Option<Rc<Vec<String>>>,
    pub discriminator: Option<Rc<Discriminator>>,
    /// Property name to the position that declares it, in declaration order.
    pub properties: Ordered<String>,
    pub required: BTreeSet<String>,
    pub additional: Option<Additional>,
    pub items: Option<String>,
    pub prefix_items: Option<Rc<Vec<String>>>,
    /// Constraints declared anywhere on the trail.
    pub constraints: Vec<Rc<Constraint>>,
    /// References leaving the document, which are not followed: the position
    /// and the reference text.
    pub external: Vec<(String, String)>,
}

impl View {
    pub fn has_kind(&self, kind: &str) -> bool {
        self.kinds.iter().any(|k| k == kind)
    }

    /// Whether the schema admits exactly this one kind.
    pub fn only_kind(&self, kind: &str) -> bool {
        self.kinds.len() == 1 && self.kinds[0] == kind
    }

    fn push_kind(&mut self, kind: &str) {
        if !self.has_kind(kind) {
            self.kinds.push(kind.to_owned());
        }
    }

    fn push_trail(&mut self, pointer: &str) {
        if !self.trail.iter().any(|p| p == pointer) {
            self.trail.push(pointer.to_owned());
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpecParam {
    pub name: String,
    pub location: String,
    pub required: bool,
    pub pointer: String,
    pub schema: Option<String>,
    pub deprecated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpecResponse {
    pub status: String,
    pub pointer: String,
    /// Media type to schema pointer, in object order. No schema is `""`.
    pub content: Vec<(String, String)>,
    pub headers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpecBody {
    pub required: bool,
    pub pointer: String,
    pub content: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpecOp {
    pub id: String,
    pub method: String,
    pub path: String,
    pub pointer: String,
    pub operation_id: Option<String>,
    pub summary: Option<String>,
    pub deprecated: bool,
    pub params: Vec<SpecParam>,
    pub body: Option<SpecBody>,
    pub responses: Vec<SpecResponse>,
}

/// What on the SDK side a specification item was matched with.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Matched {
    pub def: Option<String>,
    pub field: Option<String>,
    pub op: Option<String>,
    pub source: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpecItem {
    pub kind: &'static str,
    pub pointer: String,
    pub label: String,
    pub matched: Option<Matched>,
}

/// Where following references from a position ended.
pub struct Resolved<'a> {
    pub pointer: String,
    pub node: Option<&'a Node>,
}

pub struct SpecDoc {
    root: Node,
    /// Stands in for the root if it were ever not an object.
    empty: Object,
    views: RefCell<HashMap<String, Rc<View>>>,
    building: RefCell<HashSet<String>>,
}

/// The value of a media-type map: each media type with its schema pointer.
fn content(holder: &str, node: Option<&Node>) -> Vec<(String, String)> {
    let Some(media) = node
        .and_then(Node::as_object)
        .and_then(|n| n.object("content"))
    else {
        return Vec::new();
    };
    let entries = media
        .members()
        .iter()
        .map(|(name, entry)| {
            let has_schema = entry.as_object().is_some_and(|e| e.has("schema"));
            let pointer = if has_schema {
                child(&child(&child(holder, "content"), name), "schema")
            } else {
                String::new()
            };
            (name.clone(), pointer)
        })
        .collect();
    js::object_order(entries)
}

impl SpecDoc {
    /// Reads the document. Only JSON is accepted, as in the reference.
    pub fn new(bytes: &[u8]) -> Result<Self, Error> {
        // Bytes that are not UTF-8 are read as U+FFFD, as the reference does.
        let text = String::from_utf8_lossy(bytes);
        let parsed = Json::parse(text.as_bytes()).map_err(|error| Error::Specification {
            offset: error.offset,
            message: error.message,
        })?;
        match Node::from_json(&parsed) {
            root @ Node::Object(_) => Ok(Self {
                root,
                empty: Object::default(),
                views: RefCell::new(HashMap::new()),
                building: RefCell::new(HashSet::new()),
            }),
            _ => Err(Error::NotAnObject),
        }
    }

    pub fn root(&self) -> &Object {
        // `new` accepts nothing but an object.
        self.root.as_object().unwrap_or(&self.empty)
    }

    pub fn get(&self, pointer: &str) -> Option<&Node> {
        doc::get(&self.root, pointer)
    }

    /// The pointer a local reference names; `None` for one outside the
    /// document.
    pub fn local(reference: &str) -> Option<String> {
        let fragment = reference.strip_prefix('#')?;
        Some(js::decode_uri_component(fragment).unwrap_or_else(|| fragment.to_owned()))
    }

    /// Follows references from a position to the node that is not itself a
    /// reference. A cycle or a reference leaving the document ends the walk.
    pub fn deref(&self, pointer: &str) -> Resolved<'_> {
        let mut trail: Vec<String> = Vec::new();
        let mut current = pointer.to_owned();
        for _ in 0..MAX_HOPS {
            trail.push(current.clone());
            let node = self.get(&current);
            let Some(reference) = node.and_then(Node::as_object).and_then(|n| n.text("$ref"))
            else {
                return Resolved {
                    pointer: current,
                    node,
                };
            };
            let Some(target) = Self::local(reference) else {
                return Resolved {
                    pointer: current,
                    node,
                };
            };
            if trail.contains(&target) {
                return Resolved {
                    pointer: current,
                    node: None,
                };
            }
            current = target;
        }
        Resolved {
            pointer: current,
            node: None,
        }
    }

    fn constraints_at(pointer: &str, node: &Object, out: &mut Vec<Rc<Constraint>>) {
        for keyword in CONSTRAINT_KEYWORDS {
            if let Some(value) = node.get(keyword) {
                out.push(Rc::new(Constraint {
                    keyword,
                    value: value.to_json(),
                    pointer: child(pointer, keyword),
                }));
            }
        }
    }

    /// The view of a schema position. A position met again while it is being
    /// read gives an empty view, which is how recursion ends.
    pub fn view(&self, start: &str) -> Result<Rc<View>, Error> {
        self.view_at(start, 0)
    }

    fn view_at(&self, start: &str, depth: usize) -> Result<Rc<View>, Error> {
        if let Some(cached) = self.views.borrow().get(start) {
            return Ok(Rc::clone(cached));
        }
        let mut view = View {
            pointer: start.to_owned(),
            ..View::default()
        };
        if self.building.borrow().contains(start) {
            return Ok(Rc::new(view));
        }
        if depth > MAX_VIEW_DEPTH {
            return Err(Error::TooDeep {
                pointer: start.to_owned(),
                limit: MAX_VIEW_DEPTH,
            });
        }
        self.building.borrow_mut().insert(start.to_owned());
        let filled = self.fill(&mut view, start, depth);
        self.building.borrow_mut().remove(start);
        filled?;
        let view = Rc::new(view);
        self.views
            .borrow_mut()
            .insert(start.to_owned(), Rc::clone(&view));
        Ok(view)
    }

    fn absorb(view: &mut View, inner: &View, structure: bool) {
        for pointer in &inner.trail {
            view.push_trail(pointer);
        }
        for constraint in &inner.constraints {
            if !view
                .constraints
                .iter()
                .any(|c| c.pointer == constraint.pointer)
            {
                view.constraints.push(Rc::clone(constraint));
            }
        }
        view.external.extend(inner.external.iter().cloned());
        if inner.nullable {
            view.nullable = true;
        }
        for kind in &inner.kinds {
            view.push_kind(kind);
        }
        if let Some(literals) = &inner.literals {
            view.literals
                .get_or_insert_default()
                .extend(literals.iter().cloned());
        }
        if inner.variants.is_some() {
            view.variants.clone_from(&inner.variants);
        }
        if inner.discriminator.is_some() {
            view.discriminator.clone_from(&inner.discriminator);
        }
        for (name, pointer) in inner.properties.iter() {
            view.properties.set(name, pointer.clone());
        }
        view.required.extend(inner.required.iter().cloned());
        if inner.additional.is_some() {
            view.additional.clone_from(&inner.additional);
        }
        if inner.items.is_some() {
            view.items.clone_from(&inner.items);
        }
        if inner.prefix_items.is_some() {
            view.prefix_items.clone_from(&inner.prefix_items);
        }
        if structure {
            view.pointer.clone_from(&inner.pointer);
        }
    }

    fn fill(&self, view: &mut View, start: &str, depth: usize) -> Result<(), Error> {
        // References: collect constraints written beside each one on the way.
        let mut current = start.to_owned();
        let mut hops = 0;
        let schema = loop {
            view.push_trail(&current);
            let Some(node) = self.get(&current).and_then(Node::as_object) else {
                view.pointer = current;
                return Ok(());
            };
            Self::constraints_at(&current, node, &mut view.constraints);
            let Some(reference) = node.text("$ref") else {
                break node;
            };
            let Some(target) = Self::local(reference) else {
                view.external.push((current.clone(), reference.to_owned()));
                view.pointer = current;
                return Ok(());
            };
            if view.trail.contains(&target) || hops > MAX_HOPS {
                view.pointer = current;
                return Ok(());
            }
            current = target;
            hops += 1;
        };
        view.pointer.clone_from(&current);

        match schema.get("type") {
            Some(Node::String(kind)) => Self::admit(view, kind),
            Some(Node::Array(kinds)) => {
                for kind in kinds.iter().filter_map(Node::as_str) {
                    Self::admit(view, kind);
                }
            }
            _ => {}
        }
        if schema.is_true("nullable") {
            view.nullable = true;
        }

        if let Some(values) = schema.array("enum") {
            let mut literals = Vec::new();
            let at = child(&current, "enum");
            for (i, value) in values.iter().enumerate() {
                if matches!(value, Node::Null) {
                    view.nullable = true;
                } else {
                    literals.push(Rc::new(Literal {
                        value: value.clone(),
                        pointer: element(&at, i),
                    }));
                }
            }
            view.literals = Some(literals);
        }
        match schema.get("const") {
            Some(Node::Null) => view.nullable = true,
            Some(value) => view.literals.get_or_insert_default().push(Rc::new(Literal {
                value: value.clone(),
                pointer: child(&current, "const"),
            })),
            None => {}
        }

        if let Some(properties) = schema.object("properties") {
            let at = child(&current, "properties");
            for name in properties.keys() {
                view.properties.set(name, child(&at, name));
            }
        }
        if let Some(required) = schema.array("required") {
            view.required
                .extend(required.iter().filter_map(Node::as_str).map(str::to_owned));
        }
        match schema.get("additionalProperties") {
            Some(Node::Object(_)) => {
                view.additional = Some(Additional::Schema(child(&current, "additionalProperties")));
            }
            Some(Node::Bool(allowed)) => view.additional = Some(Additional::Allowed(*allowed)),
            _ => {}
        }
        if schema.object("items").is_some() {
            view.items = Some(child(&current, "items"));
        }
        if let Some(prefix) = schema.array("prefixItems") {
            let at = child(&current, "prefixItems");
            view.prefix_items = Some(Rc::new(
                (0..prefix.len()).map(|i| element(&at, i)).collect(),
            ));
        }

        let own = !view.properties.is_empty()
            || view.items.is_some()
            || view.literals.is_some()
            || !view.kinds.is_empty();

        let all_of = schema.array("allOf");
        if let Some(members) = all_of {
            let at = child(&current, "allOf");
            let alone = members.len() == 1 && !own;
            // Members first, so a member's declarations are overridden by the
            // schema's own.
            let mine = view.properties.take();
            for i in 0..members.len() {
                let inner = self.view_at(&element(&at, i), depth + 1)?;
                Self::absorb(view, &inner, alone);
            }
            for (name, pointer) in mine {
                view.properties.set(&name, pointer);
            }
        }

        let mut alternatives: Vec<String> = Vec::new();
        for keyword in ["anyOf", "oneOf"] {
            let Some(list) = schema.array(keyword) else {
                continue;
            };
            let at = child(&current, keyword);
            for i in 0..list.len() {
                let pointer = element(&at, i);
                let inner = self.view_at(&pointer, depth + 1)?;
                let only_null = inner.kinds.is_empty()
                    && inner.nullable
                    && inner.literals.is_none()
                    && inner.variants.is_none()
                    && inner.properties.is_empty();
                if only_null {
                    view.nullable = true;
                    for pointer in &inner.trail {
                        view.push_trail(pointer);
                    }
                } else {
                    alternatives.push(pointer);
                }
            }
        }
        if alternatives.len() == 1 && !own && all_of.is_none() {
            let inner = self.view_at(&alternatives[0], depth + 1)?;
            Self::absorb(view, &inner, true);
        } else if !alternatives.is_empty() {
            view.variants = Some(Rc::new(alternatives));
        }

        if let Some(declared) = schema.object("discriminator")
            && let Some(property) = declared.text("propertyName")
        {
            let mut mapping = Vec::new();
            if let Some(entries) = declared.object("mapping") {
                for (key, value) in entries.members() {
                    if let Some(target) = value.as_str().and_then(Self::local) {
                        mapping.push((key.clone(), self.deref(&target).pointer));
                    }
                }
            }
            view.discriminator = Some(Rc::new(Discriminator {
                property: property.to_owned(),
                mapping: js::object_order(mapping),
            }));
        }

        if view.kinds.is_empty() && view.variants.is_none() {
            if !view.properties.is_empty() || view.additional.is_some() {
                view.kinds.push("object".to_owned());
            } else if view.items.is_some() || view.prefix_items.is_some() {
                view.kinds.push("array".to_owned());
            } else if let Some(literals) = &view.literals {
                let kinds: Vec<&str> = literals
                    .iter()
                    .map(|literal| literal.value.type_of())
                    .collect();
                for kind in kinds {
                    view.push_kind(kind);
                }
            }
        }
        Ok(())
    }

    fn admit(view: &mut View, kind: &str) {
        if kind == "null" {
            view.nullable = true;
        } else {
            view.push_kind(kind);
        }
    }

    // ---- operations ------------------------------------------------------

    fn params(&self, holder: &str, list: Option<&Node>, into: &mut Vec<SpecParam>) {
        let Some(list) = list.and_then(Node::as_array) else {
            return;
        };
        let at = child(holder, "parameters");
        for i in 0..list.len() {
            let position = element(&at, i);
            let resolved = self.deref(&position);
            let Some(node) = resolved.node.and_then(Node::as_object) else {
                continue;
            };
            let (Some(name), Some(location)) = (node.text("name"), node.text("in")) else {
                continue;
            };
            let param = SpecParam {
                name: name.to_owned(),
                location: location.to_owned(),
                required: node.is_true("required"),
                pointer: position,
                schema: node
                    .has("schema")
                    .then(|| child(&resolved.pointer, "schema")),
                deprecated: node.is_true("deprecated"),
            };
            match into
                .iter_mut()
                .find(|p| p.location == param.location && p.name == param.name)
            {
                Some(slot) => *slot = param,
                None => into.push(param),
            }
        }
    }

    /// Operations under `/paths`, in document order.
    pub fn ops(&self) -> Vec<SpecOp> {
        let mut out = Vec::new();
        let base = "/paths";
        let Some(paths) = self.get(base).and_then(Node::as_object) else {
            return out;
        };
        for path in paths.keys() {
            let item = self.deref(&child(base, path));
            let Some(node) = item.node.and_then(Node::as_object) else {
                continue;
            };
            let mut shared = Vec::new();
            self.params(&item.pointer, node.get("parameters"), &mut shared);
            for (key, value) in node.members() {
                if !METHODS.contains(&key.to_lowercase().as_str()) {
                    continue;
                }
                let pointer = child(&item.pointer, key);
                let Some(operation) = value.as_object() else {
                    continue;
                };
                let method = key.to_uppercase();
                let mut op = SpecOp {
                    id: format!("{method} {path}"),
                    method,
                    path: path.to_owned(),
                    pointer: pointer.clone(),
                    operation_id: operation.text("operationId").map(str::to_owned),
                    summary: operation.text("summary").map(str::to_owned),
                    deprecated: operation.is_true("deprecated"),
                    params: shared.clone(),
                    body: None,
                    responses: Vec::new(),
                };
                self.params(&pointer, operation.get("parameters"), &mut op.params);
                if operation.has("requestBody") {
                    let position = child(&pointer, "requestBody");
                    let body = self.deref(&position);
                    op.body = Some(SpecBody {
                        required: body
                            .node
                            .and_then(Node::as_object)
                            .is_some_and(|n| n.is_true("required")),
                        content: content(&body.pointer, body.node),
                        pointer: position,
                    });
                }
                if let Some(responses) = operation.object("responses") {
                    let at = child(&pointer, "responses");
                    for status in responses.keys() {
                        let position = child(&at, status);
                        let response = self.deref(&position);
                        let headers = response
                            .node
                            .and_then(Node::as_object)
                            .and_then(|n| n.object("headers"))
                            .map(|headers| headers.keys().map(str::to_owned).collect())
                            .unwrap_or_default();
                        op.responses.push(SpecResponse {
                            status: status.to_owned(),
                            content: content(&response.pointer, response.node),
                            pointer: position,
                            headers,
                        });
                    }
                }
                out.push(op);
            }
        }
        out
    }

    /// Everything the document declares, each pointer once, in document
    /// order.
    pub fn items(&self) -> Vec<SpecItem> {
        let mut lister = Lister {
            out: Vec::new(),
            seen: HashSet::new(),
        };
        for (section, value) in self.root().members() {
            match (section.as_str(), value) {
                ("paths", _) => lister.path_items("/paths", value.as_object(), ""),
                ("webhooks", _) => lister.path_items("/webhooks", value.as_object(), "webhook "),
                ("components", Node::Object(groups)) => lister.components(groups),
                ("definitions", Node::Object(entries)) => {
                    for (name, entry) in entries.members() {
                        lister.schema(&child("/definitions", name), entry, name);
                    }
                }
                _ => {}
            }
        }
        lister.out
    }
}

/// Collects the items of a document, each pointer once.
struct Lister {
    out: Vec<SpecItem>,
    seen: HashSet<String>,
}

impl Lister {
    fn add(&mut self, kind: &'static str, pointer: &str, label: String) -> bool {
        if !self.seen.insert(pointer.to_owned()) {
            return false;
        }
        self.out.push(SpecItem {
            kind,
            pointer: pointer.to_owned(),
            label,
            matched: None,
        });
        true
    }

    fn schema(&mut self, pointer: &str, node: &Node, label: &str) {
        if self.add("schema", pointer, label.to_owned()) {
            self.schema_body(pointer, node, label);
        }
    }

    fn schema_body(&mut self, pointer: &str, node: &Node, label: &str) {
        let Some(node) = node.as_object() else { return };
        if node.text("$ref").is_some() {
            // Constraints may sit beside a reference; the target is listed
            // where it lives.
            for keyword in CONSTRAINT_KEYWORDS {
                if node.has(keyword) {
                    self.add(
                        "constraint",
                        &child(pointer, keyword),
                        format!("{label} {keyword}"),
                    );
                }
            }
            return;
        }
        for (key, value) in node.members() {
            let key = key.as_str();
            let at = child(pointer, key);
            match (key, value) {
                _ if CONSTRAINT_KEYWORDS.contains(&key) => {
                    self.add("constraint", &at, format!("{label} {key}"));
                }
                ("enum", Node::Array(members)) => {
                    for (i, member) in members.iter().enumerate() {
                        self.add(
                            "literal",
                            &element(&at, i),
                            format!("{label} = {}", member.stringify()),
                        );
                    }
                }
                ("const", _) => {
                    self.add("literal", &at, format!("{label} = {}", value.stringify()));
                }
                ("properties", Node::Object(properties)) => {
                    for (name, property) in properties.members() {
                        let position = child(&at, name);
                        let inner = format!("{label}.{name}");
                        if self.add("property", &position, inner.clone()) {
                            self.schema_body(&position, property, &inner);
                        }
                    }
                }
                ("anyOf" | "oneOf", Node::Array(members)) => {
                    for (i, member) in members.iter().enumerate() {
                        let position = element(&at, i);
                        if self.add("variant", &position, format!("{label} {key}[{i}]")) {
                            self.schema_body(&position, member, &format!("{label}|{i}"));
                        }
                    }
                }
                ("allOf" | "prefixItems", Node::Array(members)) => {
                    for (i, member) in members.iter().enumerate() {
                        self.schema(&element(&at, i), member, &format!("{label} {key}[{i}]"));
                    }
                }
                (
                    "items"
                    | "additionalProperties"
                    | "not"
                    | "if"
                    | "then"
                    | "else"
                    | "propertyNames"
                    | "contains",
                    Node::Object(_),
                ) => {
                    let inner = if key == "items" {
                        format!("{label}[]")
                    } else {
                        format!("{label} {key}")
                    };
                    self.schema(&at, value, &inner);
                }
                (
                    "patternProperties" | "$defs" | "definitions" | "dependentSchemas",
                    Node::Object(entries),
                ) => {
                    for (name, entry) in entries.members() {
                        self.schema(&child(&at, name), entry, &format!("{label} {key} {name}"));
                    }
                }
                _ => {}
            }
        }
    }

    fn content_schemas(&mut self, holder: &str, node: &Node, label: &str) {
        let Some(media) = node.as_object().and_then(|n| n.object("content")) else {
            return;
        };
        let at = child(holder, "content");
        for (name, entry) in media.members() {
            if let Some(schema) = entry.as_object().and_then(|e| e.get("schema")) {
                self.schema(
                    &child(&child(&at, name), "schema"),
                    schema,
                    &format!("{label} {name}"),
                );
            }
        }
    }

    fn header_schemas(&mut self, holder: &str, node: &Node, label: &str) {
        let Some(headers) = node.as_object().and_then(|n| n.object("headers")) else {
            return;
        };
        let at = child(holder, "headers");
        for (name, header) in headers.members() {
            if let Some(schema) = header.as_object().and_then(|h| h.get("schema")) {
                self.schema(
                    &child(&child(&at, name), "schema"),
                    schema,
                    &format!("{label} header {name}"),
                );
            }
        }
    }

    fn parameter(&mut self, pointer: &str, node: &Node, label: &str) {
        let Some(object) = node.as_object() else {
            return;
        };
        let name = match object.text("$ref") {
            Some(reference) => reference.to_owned(),
            None => format!(
                "{} {}",
                doc::string_of(object.get("in")),
                doc::string_of(object.get("name"))
            ),
        };
        let label = format!("{label} {name}");
        if !self.add("parameter", pointer, label.clone()) {
            return;
        }
        if let Some(schema) = object.get("schema") {
            self.schema(&child(pointer, "schema"), schema, &label);
        }
        self.content_schemas(pointer, node, &label);
    }

    fn parameters(&mut self, holder: &str, list: &Node, label: &str) {
        let Some(list) = list.as_array() else { return };
        let at = child(holder, "parameters");
        for (i, entry) in list.iter().enumerate() {
            self.parameter(&element(&at, i), entry, label);
        }
    }

    fn request_body(&mut self, pointer: &str, node: &Node, label: &str) {
        let label = format!("{label} body");
        if self.add("request-body", pointer, label.clone()) {
            self.content_schemas(pointer, node, &label);
        }
    }

    fn response(&mut self, pointer: &str, node: &Node, label: &str) {
        if self.add("response", pointer, label.to_owned()) {
            self.content_schemas(pointer, node, label);
            self.header_schemas(pointer, node, label);
        }
    }

    fn path_items(&mut self, base: &str, map: Option<&Object>, prefix: &str) {
        let Some(map) = map else { return };
        for (path, item) in map.members() {
            self.path_item(&child(base, path), path, item, prefix);
        }
    }

    fn path_item(&mut self, pointer: &str, path: &str, item: &Node, prefix: &str) {
        let Some(item) = item.as_object() else { return };
        for (key, value) in item.members() {
            if key == "parameters" {
                self.parameters(pointer, value, &format!("{prefix}{path}"));
            }
            if !METHODS.contains(&key.to_lowercase().as_str()) {
                continue;
            }
            let Some(op) = value.as_object() else {
                continue;
            };
            let at = child(pointer, key);
            let label = format!("{} {prefix}{path}", key.to_uppercase());
            self.add("operation", &at, label.clone());
            for (part, inner) in op.members() {
                match (part.as_str(), inner) {
                    ("parameters", _) => self.parameters(&at, inner, &label),
                    ("requestBody", _) => {
                        self.request_body(&child(&at, "requestBody"), inner, &label)
                    }
                    ("responses", Node::Object(responses)) => {
                        let holder = child(&at, "responses");
                        for (status, response) in responses.members() {
                            self.response(
                                &child(&holder, status),
                                response,
                                &format!("{label} {status}"),
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn components(&mut self, groups: &Object) {
        for (group, entries) in groups.members() {
            let Some(entries) = entries.as_object() else {
                continue;
            };
            let base = child("/components", group);
            for (name, entry) in entries.members() {
                let pointer = child(&base, name);
                match group.as_str() {
                    "schemas" => self.schema(&pointer, entry, name),
                    "parameters" => self.parameter(&pointer, entry, "components"),
                    "requestBodies" => self.request_body(&pointer, entry, name),
                    "responses" => self.response(&pointer, entry, name),
                    "headers" => {
                        if let Some(schema) = entry.as_object().and_then(|e| e.get("schema")) {
                            self.schema(
                                &child(&pointer, "schema"),
                                schema,
                                &format!("header {name}"),
                            );
                        }
                    }
                    "pathItems" => self.path_item(&pointer, name, entry, ""),
                    _ => {}
                }
            }
        }
    }
}
