//! Walking an SDK type and a schema together, recording where they agree and
//! where they differ.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use crate::ir::{self, Body, Def, Defs, Field, Kind, Lit, Ty, ty};
use crate::spec::{Additional, Constraint, Literal, Matched, Ordered, SpecDoc, SpecItem, View};
use crate::transfer::{Transfer, via_key};
use crate::{Error, MAX_WALK_DEPTH, js};

/// A transfer, or none when nothing is known about how the value travels.
pub type Via = Option<Rc<Transfer>>;

/// The SDK side of a finding: a definition and member, or an operation.
///
/// The reference writes these members in the order they were set, which is
/// either the member name first or last.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Where {
    pub def: Option<String>,
    pub field: Option<String>,
    pub op: Option<String>,
    pub field_first: bool,
}

impl Where {
    pub fn def(id: &str) -> Self {
        Self {
            def: Some(id.to_owned()),
            ..Self::default()
        }
    }

    pub fn op(id: &str) -> Self {
        Self {
            op: Some(id.to_owned()),
            ..Self::default()
        }
    }

    pub fn def_field(id: &str, field: &str) -> Self {
        Self {
            def: Some(id.to_owned()),
            field: Some(field.to_owned()),
            ..Self::default()
        }
    }

    pub fn op_field(id: &str, field: &str) -> Self {
        Self {
            op: Some(id.to_owned()),
            field: Some(field.to_owned()),
            ..Self::default()
        }
    }

    fn is_empty(&self) -> bool {
        self.def.is_none() && self.field.is_none() && self.op.is_none()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Disagreement {
    pub kind: &'static str,
    pub sdk: Option<Where>,
    pub spec: Option<String>,
    pub detail: String,
}

#[derive(Debug, Default)]
pub struct FieldJoin {
    /// Schema property pointers the member was matched with.
    pub spec: Vec<String>,
    /// Whether every matched schema types the member as an integer.
    pub integer: bool,
    pub constraints: Vec<Rc<Constraint>>,
    seen: usize,
    integers: usize,
}

#[derive(Debug, Default)]
pub struct DefJoin {
    pub schemas: Vec<String>,
    pub fields: Ordered<FieldJoin>,
    pub constraints: Vec<Rc<Constraint>>,
}

/// A member of an SDK type facing a schema.
#[derive(Debug, Clone)]
pub struct Member<'a> {
    /// The member as written, before aliases are followed.
    pub ty: Ty,
    /// The member with aliases and null removed.
    pub core: Ty,
    /// Name of the definition the member refers to, when it is a reference.
    pub name: Option<&'a str>,
}

/// A type with its aliases followed and null removed.
pub struct Peeled<'a> {
    pub core: Ty,
    pub nullable: bool,
    pub aliases: Vec<&'a str>,
    pub name: Option<&'a str>,
}

/// One or several object schemas read as one: each property with every
/// position declaring it.
pub struct ObjectSchema {
    pub pointer: String,
    pub properties: Ordered<Vec<String>>,
    pub required: BTreeSet<String>,
    pub additional: Option<Additional>,
}

/// Aliases followed from one type before the walk stops following them.
const MAX_ALIASES: usize = 48;
/// Nested unions expanded when listing the members of a type.
const MAX_UNION_DEPTH: usize = 24;
/// Compositions followed when looking for the definitions a type is made of.
const MAX_PART_DEPTH: usize = 40;
/// Nested alternatives or containers followed in a schema.
const MAX_SCHEMA_DEPTH: usize = 8;

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

/// A name reduced to its letters and digits in lower case, so that the two
/// sides' spellings of one name compare equal.
pub fn normal(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// A definition name without its type arguments.
fn without_arguments(name: &str) -> &str {
    // The first `<` after which the line does not end before the text does.
    let mut from = 0;
    while let Some(at) = name[from..].find('<').map(|at| at + from) {
        if !name[at..].contains(js::is_line_terminator) {
            return &name[..at];
        }
        from = at + 1;
    }
    name
}

/// Normalised name of the component schema a pointer names, when it names
/// one.
pub fn component_of(pointer: &str) -> Option<String> {
    let segments: Vec<&str> = pointer.split('/').collect();
    match segments.as_slice() {
        [_, "components", "schemas", name] => Some(normal(name)),
        _ => None,
    }
}

pub fn peel<'a>(defs: &'a Defs, t: &Ty) -> Peeled<'a> {
    let mut core = Rc::clone(t);
    let mut nullable = false;
    let mut aliases: Vec<&'a str> = Vec::new();
    let mut name: Option<&'a str> = None;
    for _ in 0..MAX_ALIASES {
        let next = match &core.kind {
            Kind::Nullable(of) => {
                nullable = true;
                Rc::clone(of)
            }
            Kind::Null => {
                nullable = true;
                core = ty(Kind::Never);
                break;
            }
            Kind::Ref(id) => {
                let Some(def) = defs.get(id) else { break };
                name.get_or_insert(&def.name);
                match &def.body {
                    Body::Alias(of) if !aliases.contains(&def.id.as_str()) => {
                        aliases.push(&def.id);
                        Rc::clone(of)
                    }
                    Body::Enum(values) => {
                        // An enum reads as its literal values.
                        aliases.push(&def.id);
                        let mut members: Vec<Ty> =
                            values.iter().map(|v| ty(Kind::Lit(v.clone()))).collect();
                        core = if members.len() == 1 {
                            members.swap_remove(0)
                        } else {
                            ty(Kind::Union(members))
                        };
                        break;
                    }
                    _ => break,
                }
            }
            _ => break,
        };
        core = next;
    }
    Peeled {
        core,
        nullable,
        aliases,
        name,
    }
}

pub fn objectish(defs: &Defs, t: &Ty) -> bool {
    ir::variants_of(t, defs).is_some()
}

/// Members of a union with nested and aliased unions expanded.
pub fn flatten<'a>(
    defs: &'a Defs,
    t: &Ty,
    into: &mut Vec<Member<'a>>,
    nullable: &mut bool,
    depth: usize,
) {
    let peeled = peel(defs, t);
    if peeled.nullable {
        *nullable = true;
    }
    match &peeled.core.kind {
        Kind::Never => {}
        Kind::Union(of) if depth < MAX_UNION_DEPTH => {
            for member in of {
                flatten(defs, member, into, nullable, depth + 1);
            }
        }
        _ => into.push(Member {
            ty: Rc::clone(t),
            core: peeled.core,
            name: peeled.name,
        }),
    }
}

/// The JSON kind a peeled SDK type has on the wire.
pub fn kind_of(defs: &Defs, core: &Ty) -> &'static str {
    match &core.kind {
        // A Date crosses the wire as the text toISOString writes.
        Kind::String { .. } | Kind::Date => "string",
        Kind::Number => "number",
        Kind::Boolean => "boolean",
        Kind::Lit(value) => value.type_of(),
        Kind::Array(_) | Kind::Tuple(_) => "array",
        Kind::Map(_) => "object",
        Kind::Json => "any",
        Kind::Unsupported { .. } => "unsupported",
        _ if objectish(defs, core) => "object",
        _ => "other",
    }
}

fn admits(view: &View, kind: &str) -> bool {
    match kind {
        "any" | "unsupported" | "other" => true,
        _ if view.kinds.is_empty() => true,
        "number" => view.has_kind("number") || view.has_kind("integer"),
        _ => view.has_kind(kind),
    }
}

/// Definitions reached from an object-like type through unions,
/// intersections and aliases, each visited once.
fn visit_defs<'a>(
    defs: &'a Defs,
    t: &Ty,
    seen: &mut HashSet<String>,
    depth: usize,
    found: &mut dyn FnMut(&'a Def),
) {
    if depth > MAX_PART_DEPTH {
        return;
    }
    match &t.kind {
        Kind::Nullable(of) => visit_defs(defs, of, seen, depth + 1, found),
        Kind::Union(of) | Kind::Intersection(of) => {
            for member in of {
                visit_defs(defs, member, seen, depth + 1, found);
            }
        }
        Kind::Ref(id) => {
            if !seen.insert(id.clone()) {
                return;
            }
            let Some(def) = defs.get(id) else { return };
            match &def.body {
                Body::Alias(of) => visit_defs(defs, of, seen, depth + 1, found),
                _ => found(def),
            }
        }
        _ => {}
    }
}

/// Definitions that declare a member of an object-like type directly.
pub fn owners_of<'a>(defs: &'a Defs, t: &Ty, field: &str) -> Vec<&'a str> {
    let mut out: Vec<&'a str> = Vec::new();
    visit_defs(defs, t, &mut HashSet::new(), 0, &mut |def| {
        let declares = def
            .body
            .fields()
            .is_some_and(|fields| fields.iter().any(|f| &*f.name == field));
        if declares && !out.contains(&def.id.as_str()) {
            out.push(&def.id);
        }
    });
    out
}

/// Object and class definitions an object-like type is made of.
pub fn parts_of<'a>(defs: &'a Defs, t: &Ty) -> Vec<&'a Def> {
    let mut out: Vec<&'a Def> = Vec::new();
    visit_defs(defs, t, &mut HashSet::new(), 0, &mut |def| {
        if def.is_shape() {
            out.push(def);
        }
    });
    out
}

fn inner_of(t: &Ty) -> &Ty {
    match &t.kind {
        Kind::Nullable(of) => of,
        _ => t,
    }
}

pub fn fields_of(defs: &Defs, t: &Ty) -> Option<Vec<Field>> {
    ir::variants_of(inner_of(t), defs).map(|variants| ir::merged_fields(&variants))
}

fn index_of(defs: &Defs, t: &Ty) -> Option<Ty> {
    ir::variants_of(inner_of(t), defs)?
        .into_iter()
        .find_map(|variant| variant.index)
}

/// Normalised names an SDK member goes by: its own and those of the
/// definitions it is made of.
pub fn names_of(defs: &Defs, member: &Member<'_>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        let last = without_arguments(name)
            .rsplit('.')
            .next()
            .unwrap_or_default();
        let base = normal(last);
        if !base.is_empty() && !out.contains(&base) {
            out.push(base);
        }
    };
    if let Some(name) = member.name {
        add(name);
    }
    for def in parts_of(defs, &member.ty) {
        add(&def.name);
    }
    out
}

/// A short name for an SDK type in a finding.
fn show(defs: &Defs, t: &Ty) -> String {
    if let Some(name) = peel(defs, t).name {
        return name.to_owned();
    }
    match &t.kind {
        Kind::Lit(value) => value.json(),
        Kind::Array(of) => format!("Array<{}>", show(defs, of)),
        _ => {
            let parts: Vec<&str> = parts_of(defs, t)
                .into_iter()
                .map(|def| def.name.as_str())
                .filter(|name| !name.starts_with('~'))
                .collect();
            if parts.is_empty() {
                t.kind_name().to_owned()
            } else {
                parts.join(if matches!(t.kind, Kind::Union(_)) {
                    " | "
                } else {
                    " & "
                })
            }
        }
    }
}

fn lit_of<'m>(member: &'m Member<'_>) -> Option<&'m Lit> {
    match &member.core.kind {
        Kind::Lit(value) => Some(value),
        _ => None,
    }
}

fn same_json(literal: &Literal, value: &Lit) -> bool {
    literal.value.stringify() == value.json()
}

pub fn object_schema(views: &[Rc<View>], pointer: &str) -> ObjectSchema {
    let mut out = ObjectSchema {
        pointer: pointer.to_owned(),
        properties: Ordered::default(),
        required: BTreeSet::new(),
        additional: None,
    };
    for (i, view) in views.iter().enumerate() {
        for (name, at) in view.properties.iter() {
            match out.properties.get_mut(name) {
                Some(list) => {
                    if !list.contains(at) {
                        list.push(at.clone());
                    }
                }
                None => out.properties.set(name, vec![at.clone()]),
            }
        }
        if i == 0 {
            out.required.extend(view.required.iter().cloned());
        } else {
            out.required.retain(|name| view.required.contains(name));
        }
        if out.additional.is_none() {
            out.additional.clone_from(&view.additional);
        }
    }
    out
}

/// A schema alternative while members are being paired with it.
struct Facing {
    pointer: String,
    view: Rc<View>,
    paired: bool,
}

impl Facing {
    /// Whether the alternative reads as an object.
    fn is_object(&self) -> bool {
        self.view.has_kind("object") || !self.view.properties.is_empty()
    }

    /// Whether the alternative constrains nothing.
    fn is_open(&self) -> bool {
        self.view.kinds.is_empty()
            && self.view.properties.is_empty()
            && self.view.literals.is_none()
    }
}

pub struct Reconciler<'a> {
    pub doc: SpecDoc,
    pub defs: &'a Defs,
    pub items: Vec<SpecItem>,
    item_at: HashMap<String, usize>,
    pub joins: HashMap<String, DefJoin>,
    pub disagreements: Vec<Disagreement>,
    disagreement_keys: HashSet<String>,
    walked: HashSet<String>,
    /// Members a definition holds that the SDK was seen to set itself, as
    /// definition id and member name.
    pub sdk_added: HashSet<(String, String)>,
    depth: usize,
}

impl<'a> Reconciler<'a> {
    pub fn new(doc: SpecDoc, defs: &'a Defs) -> Self {
        let items = doc.items();
        let mut item_at = HashMap::with_capacity(items.len());
        for (at, item) in items.iter().enumerate() {
            item_at.insert(item.pointer.clone(), at);
        }
        Self {
            doc,
            defs,
            items,
            item_at,
            joins: HashMap::new(),
            disagreements: Vec::new(),
            disagreement_keys: HashSet::new(),
            walked: HashSet::new(),
            sdk_added: HashSet::new(),
            depth: 0,
        }
    }

    // ---- bookkeeping -----------------------------------------------------

    /// Records what a specification item was matched with, the first time.
    pub fn mark(&mut self, pointer: &str, place: &Where, source: Option<&[String]>) {
        let Some(&at) = self.item_at.get(pointer) else {
            return;
        };
        let item = &mut self.items[at];
        if item.matched.is_none() {
            item.matched = Some(Matched {
                def: place.def.clone(),
                field: place.field.clone(),
                op: place.op.clone(),
                source: source.map(<[String]>::to_vec),
            });
        }
    }

    pub fn disagree(
        &mut self,
        kind: &'static str,
        place: &Where,
        pointer: Option<&str>,
        detail: String,
    ) {
        let part = |value: &Option<String>| value.clone().unwrap_or_default();
        let key = format!(
            "{kind}|{}|{}|{}|{}",
            part(&place.def),
            part(&place.field),
            part(&place.op),
            pointer.unwrap_or_default()
        );
        if !self.disagreement_keys.insert(key) {
            return;
        }
        self.disagreements.push(Disagreement {
            kind,
            sdk: (!place.is_empty()).then(|| place.clone()),
            spec: pointer.map(str::to_owned),
            detail,
        });
    }

    pub fn mark_view(&mut self, view: &View, place: &Where) {
        for pointer in &view.trail {
            self.mark(pointer, place, None);
        }
        for constraint in &view.constraints {
            self.mark(&constraint.pointer, place, None);
        }
        for (pointer, reference) in &view.external {
            let detail = format!("reference {reference} leaves the document and was not followed");
            self.disagree("other", place, Some(pointer), detail);
        }
    }

    fn join_def(&mut self, id: &str, view: &View) {
        let join = self.joins.entry(id.to_owned()).or_default();
        if !join.schemas.contains(&view.pointer) {
            join.schemas.push(view.pointer.clone());
        }
        for constraint in &view.constraints {
            if !join
                .constraints
                .iter()
                .any(|c| c.pointer == constraint.pointer)
            {
                join.constraints.push(Rc::clone(constraint));
            }
        }
    }

    /// Whether the numbers a schema admits are all integers, through arrays,
    /// maps and alternatives.
    fn integer_leaf(&self, view: &View, depth: usize) -> Result<bool, Error> {
        if depth > MAX_SCHEMA_DEPTH {
            return Ok(false);
        }
        if let Some(variants) = &view.variants {
            for pointer in variants.iter() {
                if !self.integer_leaf(&*self.doc.view(pointer)?, depth + 1)? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        if view.only_kind("integer") {
            return Ok(true);
        }
        if view.only_kind("array")
            && let Some(items) = &view.items
        {
            return self.integer_leaf(&*self.doc.view(items)?, depth + 1);
        }
        if view.only_kind("object")
            && view.properties.is_empty()
            && let Some(Additional::Schema(pointer)) = &view.additional
        {
            return self.integer_leaf(&*self.doc.view(pointer)?, depth + 1);
        }
        Ok(false)
    }

    pub fn join_field(
        &mut self,
        owners: &[&str],
        field: &str,
        pointer: &str,
        view: &View,
    ) -> Result<(), Error> {
        let integer = self.integer_leaf(view, 0)?;
        for owner in owners {
            let join = self.joins.entry((*owner).to_owned()).or_default();
            if join.fields.get(field).is_none() {
                join.fields.set(field, FieldJoin::default());
            }
            let Some(entry) = join.fields.get_mut(field) else {
                continue;
            };
            if entry.spec.iter().any(|p| p == pointer) {
                continue;
            }
            entry.spec.push(pointer.to_owned());
            for constraint in &view.constraints {
                if !entry
                    .constraints
                    .iter()
                    .any(|c| c.pointer == constraint.pointer)
                {
                    entry.constraints.push(Rc::clone(constraint));
                }
            }
            entry.seen += 1;
            entry.integers += usize::from(integer);
            entry.integer = entry.integers == entry.seen;
        }
        Ok(())
    }

    /// Alternatives of a schema with nested alternatives expanded.
    pub fn alternatives(&self, view: &View) -> Result<Vec<String>, Error> {
        self.alternatives_at(view, 0)
    }

    fn alternatives_at(&self, view: &View, depth: usize) -> Result<Vec<String>, Error> {
        let mut out: Vec<String> = Vec::new();
        let Some(variants) = &view.variants else {
            return Ok(out);
        };
        for pointer in variants.iter() {
            let inner = self.doc.view(pointer)?;
            if inner.variants.is_some() && inner.properties.is_empty() && depth < MAX_SCHEMA_DEPTH {
                for nested in self.alternatives_at(&inner, depth + 1)? {
                    if !out.contains(&nested) {
                        out.push(nested);
                    }
                }
            } else if !out.contains(pointer) {
                out.push(pointer.clone());
            }
        }
        Ok(out)
    }

    /// Of several SDK object shapes facing one schema, those that carry the
    /// schema's name, by position.
    fn named(&self, members: &[Member<'a>], view: &View) -> Vec<usize> {
        let Some(name) = component_of(&view.pointer) else {
            return Vec::new();
        };
        (0..members.len())
            .filter(|&i| names_of(self.defs, &members[i]).contains(&name))
            .collect()
    }

    // ---- the walk --------------------------------------------------------

    fn walk_object(
        &mut self,
        t: &Ty,
        schema: &ObjectSchema,
        via: &Via,
        place: &Where,
    ) -> Result<(), Error> {
        let defs = self.defs;
        let firsts: Vec<&str> = schema
            .properties
            .iter()
            .map(|(_, pointers)| pointers[0].as_str())
            .collect();
        let key = format!(
            "object|{}|{}|{}|{}",
            t.key(),
            schema.pointer,
            firsts.join(","),
            via_key(via.as_ref())
        );
        if !self.walked.insert(key) {
            return Ok(());
        }
        let fields = fields_of(defs, t).unwrap_or_default();
        let parts = parts_of(defs, t);
        let here = parts
            .first()
            .map_or_else(|| place.clone(), |def| Where::def(&def.id));
        let mapping = via.as_ref().and_then(|transfer| transfer.mapping());
        let mut consumed: HashSet<&str> = HashSet::new();
        if let Some(mapping) = mapping {
            consumed.extend(mapping.constants.iter().map(String::as_str));
        }
        let additional = Additional::schema(schema.additional.as_ref());
        let free_form = schema.properties.is_empty()
            && additional.is_none()
            && schema.additional != Some(Additional::Allowed(false));
        if free_form {
            if !fields.is_empty() {
                let detail = format!(
                    "the specification leaves the object free-form; the SDK declares {} member{}",
                    fields.len(),
                    plural(fields.len())
                );
                self.disagree("other", &here, Some(&schema.pointer), detail);
            }
            return Ok(());
        }
        if fields.is_empty() && index_of(defs, t).is_none() && !schema.properties.is_empty() {
            let count = schema.properties.len();
            let detail = format!(
                "the SDK type has no readable members here; {count} specification propert{} not compared",
                if count == 1 { "y was" } else { "ies were" }
            );
            self.disagree("other", &here, Some(&schema.pointer), detail);
            return Ok(());
        }
        // A part with no members at all is a type the inventory could not
        // read.
        let blank = parts.iter().find(|def| match &def.body {
            Body::Object {
                fields,
                index,
                unsupported,
            } => fields.is_empty() && *unsupported == 0 && index.is_none(),
            Body::Class {
                fields,
                unsupported,
                ..
            } => fields.is_empty() && *unsupported == 0,
            _ => false,
        });
        for field in &fields {
            let name: &str = &field.name;
            let mut wire = name;
            let mut inner: Via = None;
            if let Some(mapping) = mapping {
                match mapping.members.iter().find(|m| m.from == name) {
                    // Observed as not transmitted under any name: nothing to
                    // compare.
                    None if mapping.dropped.iter().any(|d| d == name) || !mapping.rest => continue,
                    None => {}
                    Some(member) => {
                        wire = &member.wire;
                        inner = Some(Rc::clone(&member.via));
                    }
                }
            }
            let owners = owners_of(defs, t, name);
            let added = |owner: &&str| {
                self.sdk_added
                    .contains(&((*owner).to_owned(), name.to_owned()))
            };
            if !owners.is_empty() && owners.iter().all(added) {
                continue;
            }
            let owner = owners
                .first()
                .copied()
                .or(here.def.as_deref())
                .or(place.def.as_deref());
            let mut field_place = Where {
                field: Some(name.to_owned()),
                field_first: true,
                ..Where::default()
            };
            match owner {
                Some(owner) => field_place.def = Some(owner.to_owned()),
                None => field_place.op.clone_from(&place.op),
            }
            let Some(pointers) = schema.properties.get(wire) else {
                if let Some(additional) = additional {
                    self.walk(&field.ty, additional, &inner, &field_place, true)?;
                    continue;
                }
                let sent = if wire == name {
                    String::new()
                } else {
                    format!(" (sent as {wire})")
                };
                let detail = format!("SDK member {name}{sent} is not a property of the schema");
                self.disagree(
                    "member-missing-in-spec",
                    &field_place,
                    Some(&schema.pointer),
                    detail,
                );
                continue;
            };
            consumed.insert(wire);
            let required = schema.required.contains(wire);
            if field.optional == required {
                let side = |optional: bool| if optional { "optional" } else { "required" };
                let detail = format!(
                    "{name} is {} in the SDK and {} in the specification",
                    side(field.optional),
                    side(!required)
                );
                self.disagree("optionality", &field_place, Some(&pointers[0]), detail);
            }
            for pointer in pointers {
                let view = self.doc.view(pointer)?;
                if !owners.is_empty() {
                    self.join_field(&owners, name, pointer, &view)?;
                }
                self.walk(&field.ty, pointer, &inner, &field_place, true)?;
            }
        }
        for (name, pointers) in schema.properties.iter() {
            if consumed.contains(name) {
                continue;
            }
            if let Some(blank) = blank {
                let detail = format!(
                    "part of the SDK type has no readable members ({}); specification properties without a member elsewhere in the type were not compared",
                    blank.name
                );
                self.disagree("other", &here, Some(&schema.pointer), detail);
                break;
            }
            let held = mapping.is_some_and(|mapping| mapping.dropped.iter().any(|d| d == name));
            let detail = if held {
                format!(
                    "property {name} has no counterpart: the SDK member named {name} was observed not to carry it"
                )
            } else {
                let owner = parts
                    .first()
                    .map_or("the SDK type", |def| def.name.as_str());
                format!("property {name} has no member in {owner}")
            };
            self.disagree("member-missing-in-sdk", &here, Some(&pointers[0]), detail);
        }
        if let (Some(index), Some(additional)) = (index_of(defs, t), additional) {
            self.walk(&index, additional, &None, &here, true)?;
        }
        Ok(())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one comparison with its two sides, their openness and where to report"
    )]
    fn compare_literals(
        &mut self,
        literals: &[&Member<'a>],
        open: bool,
        view: Option<&View>,
        pool: Option<&[Rc<Literal>]>,
        spec_open: bool,
        place: &Where,
        pointer: &str,
    ) {
        let Some(pool) = pool else {
            if let Some(view) = view
                && !open
                && !literals.is_empty()
                && !view.kinds.is_empty()
            {
                let detail = format!(
                    "the SDK restricts the value to {} literal{}; the specification admits any {}",
                    literals.len(),
                    plural(literals.len()),
                    view.kinds.join(" or ")
                );
                self.disagree("other", place, Some(pointer), detail);
            }
            return;
        };
        let values: Vec<&Lit> = literals
            .iter()
            .filter_map(|member| lit_of(member))
            .collect();
        for value in &values {
            match pool.iter().find(|literal| same_json(literal, value)) {
                Some(found) => self.mark(&found.pointer, place, None),
                None if !spec_open => {
                    let detail = format!(
                        "SDK literal {} is not among the specification's values",
                        value.json()
                    );
                    self.disagree("literal-missing-in-spec", place, Some(pointer), detail);
                }
                None => {}
            }
        }
        for literal in pool {
            if values.iter().any(|value| same_json(literal, value)) {
                continue;
            }
            let detail = format!(
                "specification value {} is not among the SDK's literals{}",
                literal.value.stringify(),
                if open {
                    " (the SDK type is open and accepts it)"
                } else {
                    ""
                }
            );
            self.disagree(
                "literal-missing-in-sdk",
                place,
                Some(&literal.pointer),
                detail,
            );
        }
    }

    /// Compares members of an SDK type with one schema that has no
    /// alternatives.
    fn single(
        &mut self,
        members: &[Member<'a>],
        view: &Rc<View>,
        via: &Via,
        place: &Where,
    ) -> Result<(), Error> {
        let defs = self.defs;
        let is_plain = |m: &Member<'_>| {
            matches!(
                m.core.kind,
                Kind::String { .. } | Kind::Number | Kind::Boolean
            )
        };
        let literals: Vec<&Member<'a>> = members.iter().filter(|m| lit_of(m).is_some()).collect();
        let plain: Vec<&Member<'a>> = members.iter().filter(|m| is_plain(m)).collect();
        if members.iter().any(|m| matches!(m.core.kind, Kind::Json)) {
            return Ok(());
        }
        let wrong = |total: usize, mine: usize| {
            if total > mine {
                "variant-missing-in-spec"
            } else {
                "type"
            }
        };
        let kinds = view.kinds.join(" or ");
        for kind in ["string", "number", "boolean"] {
            let mine: Vec<&Member<'a>> = literals
                .iter()
                .copied()
                .filter(|m| kind_of(defs, &m.core) == kind)
                .collect();
            if mine.is_empty() {
                continue;
            }
            let open = plain.iter().any(|m| kind_of(defs, &m.core) == kind);
            if admits(view, kind) {
                let pool: Option<Vec<Rc<Literal>>> = view.literals.as_ref().map(|all| {
                    all.iter()
                        .filter(|l| l.value.type_of() == kind)
                        .cloned()
                        .collect()
                });
                self.compare_literals(
                    &mine,
                    open,
                    Some(view),
                    pool.as_deref(),
                    false,
                    place,
                    &view.pointer,
                );
            } else {
                let values: Vec<String> = mine
                    .iter()
                    .filter_map(|m| lit_of(m))
                    .map(Lit::json)
                    .collect();
                let detail = format!(
                    "the SDK has {kind} {}; the specification has {kinds}",
                    values.join(", ")
                );
                self.disagree(
                    wrong(members.len(), mine.len()),
                    place,
                    Some(&view.pointer),
                    detail,
                );
            }
        }
        for member in &plain {
            let kind = kind_of(defs, &member.core);
            if !admits(view, kind) {
                let detail = format!("the SDK has {kind}; the specification has {kinds}");
                self.disagree(wrong(members.len(), 1), place, Some(&view.pointer), detail);
            } else if let Some(pool) = &view.literals
                && literals.is_empty()
                && pool.iter().any(|l| l.value.type_of() == kind)
            {
                let detail = format!(
                    "the specification restricts the value to {} literal{}; the SDK accepts any {kind}",
                    pool.len(),
                    plural(pool.len())
                );
                self.disagree("other", place, Some(&view.pointer), detail);
            }
        }
        for member in members
            .iter()
            .filter(|m| lit_of(m).is_none() && !is_plain(m))
        {
            let kind = kind_of(defs, &member.core);
            if matches!(kind, "unsupported" | "other" | "any") {
                continue;
            }
            if !admits(view, kind) {
                let detail = format!(
                    "the SDK has {} ({kind}); the specification has {kinds}",
                    show(defs, &member.ty)
                );
                self.disagree(wrong(members.len(), 1), place, Some(&view.pointer), detail);
                continue;
            }
            self.descend(member, view, via, place)?;
        }
        Ok(())
    }

    /// Walks into the structure of one SDK member against a schema of the
    /// same kind.
    fn descend(
        &mut self,
        member: &Member<'a>,
        view: &Rc<View>,
        via: &Via,
        place: &Where,
    ) -> Result<(), Error> {
        let defs = self.defs;
        match &member.core.kind {
            Kind::Array(of) => {
                if let Some(items) = &view.items {
                    let inner = via.as_ref().and_then(|transfer| transfer.element());
                    self.walk(of, items, &inner, place, true)?;
                }
            }
            Kind::Tuple(of) => {
                for (i, item) in of.iter().enumerate() {
                    let prefix = view.prefix_items.as_ref().and_then(|list| list.get(i));
                    if let Some(at) = prefix.or(view.items.as_ref()) {
                        self.walk(item, at, &None, place, true)?;
                    }
                }
            }
            Kind::Map(of) => {
                if let Some(Additional::Schema(pointer)) = &view.additional {
                    self.walk(of, pointer, &None, place, true)?;
                } else if !view.properties.is_empty() {
                    let detail =
                        "the SDK types a free-form map; the specification declares properties";
                    self.disagree("other", place, Some(&view.pointer), detail.to_owned());
                }
            }
            _ if objectish(defs, &member.core) => {
                for def in parts_of(defs, &member.ty) {
                    self.join_def(&def.id, view);
                }
                let schema = object_schema(std::slice::from_ref(view), &view.pointer);
                self.walk_object(&member.ty, &schema, via, place)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Literal values a schema alternative carries for a discriminating
    /// property.
    fn spec_tags(
        &self,
        view: &View,
        variant: &View,
        property: Option<&str>,
    ) -> Result<Vec<String>, Error> {
        let mut out: Vec<String> = Vec::new();
        if let Some(discriminator) = &view.discriminator {
            for (key, target) in &discriminator.mapping {
                if *target == variant.pointer {
                    out.push(key.clone());
                }
            }
        }
        if let Some(at) = property.and_then(|property| variant.properties.get(property)) {
            for literal in self.doc.view(at)?.literals.iter().flatten() {
                if let Some(text) = literal.value.as_str()
                    && !out.iter().any(|tag| tag == text)
                {
                    out.push(text.to_owned());
                }
            }
        }
        Ok(out)
    }

    fn sdk_tags(&self, member: &Member<'a>, property: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for variant in ir::variants_of(&member.ty, self.defs).unwrap_or_default() {
            let Some(field) = variant.fields.iter().find(|f| &*f.name == property) else {
                continue;
            };
            let mut list = Vec::new();
            flatten(self.defs, &field.ty, &mut list, &mut false, 0);
            for m in &list {
                if let Some(Lit::Text(text)) = lit_of(m)
                    && !out.contains(text)
                {
                    out.push(text.clone());
                }
            }
        }
        out
    }

    /// Pairs members of an SDK type with the alternatives of a schema.
    fn pair(
        &mut self,
        members: &[Member<'a>],
        view: &Rc<View>,
        via: &Via,
        place: &Where,
    ) -> Result<(), Error> {
        let defs = self.defs;
        let mut specs: Vec<Facing> = Vec::new();
        for pointer in self.alternatives(view)? {
            let view = self.doc.view(&pointer)?;
            specs.push(Facing {
                pointer,
                view,
                paired: false,
            });
        }
        let kinds: Vec<&'static str> = members.iter().map(|m| kind_of(defs, &m.core)).collect();
        let mut paired = vec![false; members.len()];

        // By discriminating literal.
        let objects: Vec<usize> = (0..specs.len()).filter(|&s| specs[s].is_object()).collect();
        let mut property: Option<String> = view.discriminator.as_ref().map(|d| d.property.clone());
        if property.is_none() && objects.len() > 1 {
            let first = Rc::clone(&specs[objects[0]].view);
            for name in std::iter::once("type").chain(first.properties.keys()) {
                let mut every = true;
                for &s in &objects {
                    let literals = match specs[s].view.properties.get(name) {
                        Some(at) => self.doc.view(at)?.literals.as_ref().map_or(0, Vec::len),
                        None => 0,
                    };
                    if literals == 0 {
                        every = false;
                        break;
                    }
                }
                if every {
                    property = Some(name.to_owned());
                    break;
                }
            }
        }
        if property.is_some() || view.discriminator.is_some() {
            let mut tagged: Vec<(usize, Vec<String>)> = Vec::new();
            for &s in &objects {
                tagged.push((
                    s,
                    self.spec_tags(view, &specs[s].view, property.as_deref())?,
                ));
            }
            for m in 0..members.len() {
                if kinds[m] != "object" {
                    continue;
                }
                let tags = self.sdk_tags(&members[m], property.as_deref().unwrap_or("type"));
                if tags.is_empty() {
                    continue;
                }
                for (s, theirs) in &tagged {
                    if theirs.iter().any(|tag| tags.contains(tag)) {
                        paired[m] = true;
                        specs[*s].paired = true;
                        self.walk(
                            &members[m].ty,
                            &specs[*s].pointer.clone(),
                            via,
                            place,
                            false,
                        )?;
                    }
                }
            }
        }
        // By name.
        for m in 0..members.len() {
            if paired[m] {
                continue;
            }
            let mine = names_of(defs, &members[m]);
            if mine.is_empty() {
                continue;
            }
            let facing = specs.iter().position(|spec| {
                !spec.paired
                    && component_of(&spec.view.pointer).is_some_and(|name| mine.contains(&name))
            });
            if let Some(s) = facing {
                paired[m] = true;
                specs[s].paired = true;
                self.walk(&members[m].ty, &specs[s].pointer.clone(), via, place, false)?;
            }
        }
        // Literals and plain scalars.
        for kind in ["string", "number", "boolean"] {
            let of_kind = |m: &usize| kinds[*m] == kind;
            let mine: Vec<usize> = (0..members.len())
                .filter(of_kind)
                .filter(|&m| lit_of(&members[m]).is_some())
                .collect();
            let plain: Vec<usize> = (0..members.len())
                .filter(of_kind)
                .filter(|&m| lit_of(&members[m]).is_none())
                .collect();
            let scalar = |k: &String| {
                if kind == "number" {
                    k == "number" || k == "integer"
                } else {
                    k == kind
                }
            };
            let theirs: Vec<usize> = (0..specs.len())
                .filter(|&s| {
                    let view = &specs[s].view;
                    !specs[s].paired
                        && view.properties.is_empty()
                        && !view.kinds.is_empty()
                        && view.kinds.iter().all(scalar)
                })
                .collect();
            if (mine.is_empty() && plain.is_empty()) || theirs.is_empty() {
                continue;
            }
            let pool: Vec<Rc<Literal>> = theirs
                .iter()
                .flat_map(|&s| specs[s].view.literals.iter().flatten().cloned())
                .collect();
            let spec_open = theirs.iter().any(|&s| specs[s].view.literals.is_none());
            for &s in &theirs {
                specs[s].paired = true;
                let view = Rc::clone(&specs[s].view);
                self.mark_view(&view, place);
            }
            for &m in mine.iter().chain(&plain) {
                paired[m] = true;
            }
            if !mine.is_empty() {
                let literals: Vec<&Member<'a>> = mine.iter().map(|&m| &members[m]).collect();
                let facing: Option<&[Rc<Literal>]> = if pool.is_empty() && spec_open {
                    None
                } else {
                    Some(&pool)
                };
                self.compare_literals(
                    &literals,
                    !plain.is_empty(),
                    None,
                    facing,
                    spec_open,
                    place,
                    &view.pointer,
                );
            } else if !pool.is_empty() && !spec_open {
                let detail = format!(
                    "the specification restricts the value to {} literal{}; the SDK accepts any {kind}",
                    pool.len(),
                    plural(pool.len())
                );
                self.disagree("other", place, Some(&view.pointer), detail);
            }
        }
        // By kind, where that is unambiguous.
        for kind in ["array", "object"] {
            let mine: Vec<usize> = (0..members.len())
                .filter(|&m| !paired[m] && kinds[m] == kind)
                .collect();
            let theirs: Vec<usize> = (0..specs.len())
                .filter(|&s| {
                    let view = &specs[s].view;
                    !specs[s].paired
                        && (view.has_kind(kind)
                            || (kind == "object" && !view.properties.is_empty()))
                })
                .collect();
            match (mine.as_slice(), theirs.as_slice()) {
                ([], _) | (_, []) => {}
                (&[m], &[s]) => {
                    paired[m] = true;
                    specs[s].paired = true;
                    self.walk(&members[m].ty, &specs[s].pointer.clone(), via, place, false)?;
                }
                (&[m], _) if kind == "object" => {
                    // One SDK object for several alternatives: read the
                    // alternatives as one object.
                    paired[m] = true;
                    let mut views = Vec::with_capacity(theirs.len());
                    for &s in &theirs {
                        specs[s].paired = true;
                        let view = Rc::clone(&specs[s].view);
                        self.mark_view(&view, place);
                        for def in parts_of(defs, &members[m].ty) {
                            self.join_def(&def.id, &view);
                        }
                        views.push(view);
                    }
                    let schema = object_schema(&views, &view.pointer);
                    self.walk_object(&members[m].ty, &schema, via, place)?;
                }
                (_, &[s]) if kind == "object" => {
                    specs[s].paired = true;
                    let facing = Rc::clone(&specs[s].view);
                    self.mark_view(&facing, place);
                    let merged = ty(Kind::Union(
                        mine.iter().map(|&m| Rc::clone(&members[m].ty)).collect(),
                    ));
                    for &m in &mine {
                        paired[m] = true;
                        for def in parts_of(defs, &members[m].ty) {
                            self.join_def(&def.id, &facing);
                        }
                    }
                    let schema = object_schema(std::slice::from_ref(&facing), &facing.pointer);
                    self.walk_object(&merged, &schema, via, place)?;
                }
                _ => {}
            }
        }
        let sdk_any = kinds.contains(&"any");
        let spec_any = specs.iter().any(Facing::is_open);
        for m in 0..members.len() {
            if paired[m] || matches!(kinds[m], "any" | "unsupported" | "other") || spec_any {
                continue;
            }
            let detail = format!(
                "SDK alternative {} has no counterpart among the specification's alternatives",
                show(defs, &members[m].ty)
            );
            self.disagree(
                "variant-missing-in-spec",
                place,
                Some(&view.pointer),
                detail,
            );
        }
        for s in &specs {
            if s.paired || sdk_any || s.is_open() {
                continue;
            }
            let name = if component_of(&s.view.pointer).is_some() {
                s.view
                    .pointer
                    .split('/')
                    .nth(3)
                    .unwrap_or_default()
                    .to_owned()
            } else if s.view.kinds.is_empty() {
                "schema".to_owned()
            } else {
                s.view.kinds.join(" or ")
            };
            let detail =
                format!("specification alternative {name} has no counterpart in the SDK type");
            self.disagree("variant-missing-in-sdk", place, Some(&s.pointer), detail);
        }
        Ok(())
    }

    /// Compares an SDK type with the schema at a pointer. Each pairing of a
    /// type, a position and a transfer is compared once.
    pub fn walk(
        &mut self,
        t: &Ty,
        pointer: &str,
        via: &Via,
        place: &Where,
        check_null: bool,
    ) -> Result<(), Error> {
        let key = format!("{}|{pointer}|{}", t.key(), via_key(via.as_ref()));
        if !self.walked.insert(key) {
            return Ok(());
        }
        if self.depth >= MAX_WALK_DEPTH {
            return Err(Error::TooDeep {
                pointer: pointer.to_owned(),
                limit: MAX_WALK_DEPTH,
            });
        }
        self.depth += 1;
        let walked = self.walk_inner(t, pointer, via, place, check_null);
        self.depth -= 1;
        walked
    }

    fn walk_inner(
        &mut self,
        t: &Ty,
        pointer: &str,
        via: &Via,
        place: &Where,
        check_null: bool,
    ) -> Result<(), Error> {
        let defs = self.defs;
        let view = self.doc.view(pointer)?;
        self.mark_view(&view, place);
        let peeled = peel(defs, t);
        for id in &peeled.aliases {
            self.join_def(id, &view);
        }
        if matches!(
            peeled.core.kind,
            Kind::Json | Kind::Unsupported { .. } | Kind::Undefined
        ) {
            return Ok(());
        }
        let mut members: Vec<Member<'a>> = Vec::new();
        let mut nullable = peeled.nullable;
        flatten(defs, t, &mut members, &mut nullable, 0);
        if check_null && nullable != view.nullable {
            let detail = if nullable {
                "the SDK admits null and the specification does not"
            } else {
                "the specification admits null and the SDK does not"
            };
            self.disagree("nullability", place, Some(pointer), detail.to_owned());
        }
        if members.is_empty() {
            return Ok(());
        }
        if view.variants.is_some() {
            return self.pair(&members, &view, via, place);
        }
        if members.len() > 1 && members.iter().all(|m| objectish(defs, &m.core)) {
            // Several SDK object shapes against one schema: read the shapes
            // as one object.
            if !admits(&view, "object") {
                let detail = format!(
                    "the SDK has an object; the specification has {}",
                    view.kinds.join(" or ")
                );
                self.disagree("type", place, Some(&view.pointer), detail);
                return Ok(());
            }
            let same = self.named(&members, &view);
            if !same.is_empty() {
                // The shapes carrying the schema's name are the schema; the
                // others have no counterpart.
                for (i, member) in members.iter().enumerate() {
                    if same.contains(&i) {
                        self.walk(&member.ty, pointer, via, place, false)?;
                    } else {
                        let detail = format!(
                            "SDK alternative {} has no counterpart: the specification declares one schema here",
                            show(defs, &member.ty)
                        );
                        self.disagree(
                            "variant-missing-in-spec",
                            place,
                            Some(&view.pointer),
                            detail,
                        );
                    }
                }
                return Ok(());
            }
            for def in parts_of(defs, t) {
                self.join_def(&def.id, &view);
            }
            let schema = object_schema(std::slice::from_ref(&view), &view.pointer);
            return self.walk_object(t, &schema, via, place);
        }
        self.single(&members, &view, via, place)
    }
}
