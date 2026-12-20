//! The SDK facts reconciliation reads: declared types, definitions and
//! operations, taken from the inventory, and the object shapes of a type.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

use ferry_rt::Json;

use crate::{Error, js};

/// A declared type. Shared, because the same type is reached many times.
pub type Ty = Rc<TypeNode>;

#[derive(Debug)]
pub struct TypeNode {
    pub kind: Kind,
    key: OnceCell<String>,
}

#[derive(Debug)]
pub enum Kind {
    String {
        open: bool,
    },
    Number,
    Boolean,
    Null,
    Undefined,
    Never,
    Lit(Lit),
    Json,
    Array(Ty),
    Tuple(Vec<Ty>),
    Map(Ty),
    Union(Vec<Ty>),
    Intersection(Vec<Ty>),
    Nullable(Ty),
    Ref(String),
    Date,
    Unsupported {
        what: String,
    },
    /// A kind this stage does not know, kept by name.
    Other(String),
}

/// A literal value of a type: the text is its JSON form.
#[derive(Debug, Clone, PartialEq)]
pub enum Lit {
    Text(String),
    Number(String),
    Bool(bool),
}

impl Lit {
    /// `JSON.stringify(value)`.
    pub fn json(&self) -> String {
        match self {
            Lit::Text(text) => js::quote(text),
            Lit::Number(text) => text.clone(),
            Lit::Bool(flag) => flag.to_string(),
        }
    }

    /// `typeof value`.
    pub fn type_of(&self) -> &'static str {
        match self {
            Lit::Text(_) => "string",
            Lit::Number(_) => "number",
            Lit::Bool(_) => "boolean",
        }
    }

    fn from_json(value: &Json, at: &str) -> Result<Lit, Error> {
        match value {
            Json::String(text) => Ok(Lit::Text(text.clone())),
            Json::Number(number) => Ok(Lit::Number(number.as_str().to_owned())),
            Json::Bool(flag) => Ok(Lit::Bool(*flag)),
            other => Err(Error::facts(at, "a string, number or boolean", other)),
        }
    }
}

pub fn ty(kind: Kind) -> Ty {
    Rc::new(TypeNode {
        kind,
        key: OnceCell::new(),
    })
}

impl TypeNode {
    /// The name of the kind, as the facts spell it.
    pub fn kind_name(&self) -> &str {
        match &self.kind {
            Kind::String { .. } => "string",
            Kind::Number => "number",
            Kind::Boolean => "boolean",
            Kind::Null => "null",
            Kind::Undefined => "undefined",
            Kind::Never => "never",
            Kind::Lit(_) => "lit",
            Kind::Json => "json",
            Kind::Array(_) => "array",
            Kind::Tuple(_) => "tuple",
            Kind::Map(_) => "map",
            Kind::Union(_) => "union",
            Kind::Intersection(_) => "intersection",
            Kind::Nullable(_) => "nullable",
            Kind::Ref(_) => "ref",
            Kind::Date => "date",
            Kind::Unsupported { .. } => "unsupported",
            Kind::Other(name) => name,
        }
    }

    /// A text that is equal for two types exactly when they are the same.
    pub fn key(&self) -> &str {
        self.key.get_or_init(|| {
            let list = |members: &[Ty]| {
                members
                    .iter()
                    .map(|m| m.key())
                    .collect::<Vec<_>>()
                    .join(",")
            };
            match &self.kind {
                Kind::Lit(value) => format!("lit:{}", value.json()),
                Kind::Array(of) | Kind::Map(of) | Kind::Nullable(of) => {
                    format!("{}<{}>", self.kind_name(), of.key())
                }
                Kind::Tuple(of) | Kind::Union(of) | Kind::Intersection(of) => {
                    format!("{}<{}>", self.kind_name(), list(of))
                }
                Kind::Ref(id) => format!("ref:{id}"),
                Kind::Unsupported { what } => format!("unsupported:{what}"),
                Kind::String { open: true } => "string+".to_owned(),
                _ => self.kind_name().to_owned(),
            }
        })
    }

    pub fn is_absent(&self) -> bool {
        matches!(self.kind, Kind::Never | Kind::Undefined)
    }
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: Rc<str>,
    pub optional: bool,
    pub ty: Ty,
}

#[derive(Debug)]
pub enum Body {
    Object {
        fields: Rc<Vec<Field>>,
        index: Option<Ty>,
        unsupported: usize,
    },
    Alias(Ty),
    Enum(Vec<Lit>),
    Class {
        fields: Rc<Vec<Field>>,
        unsupported: usize,
        stream: Option<Ty>,
    },
    Other,
}

impl Body {
    /// The members of an object or class definition.
    pub fn fields(&self) -> Option<&Rc<Vec<Field>>> {
        match self {
            Body::Object { fields, .. } | Body::Class { fields, .. } => Some(fields),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct Def {
    pub id: String,
    pub name: String,
    pub body: Body,
}

impl Def {
    /// Whether the definition is an object or a class.
    pub fn is_shape(&self) -> bool {
        self.body.fields().is_some()
    }
}

#[derive(Debug)]
pub struct Operation {
    pub id: String,
    pub params: Vec<Ty>,
    pub awaited: Ty,
}

pub type Defs = HashMap<String, Def>;

pub struct Inventory {
    pub defs: Defs,
    pub operations: Vec<Operation>,
}

/// Reads facts, naming the position of anything that is not as expected.
struct Reader {
    /// Segments from the facts to the value being read.
    path: Vec<String>,
}

impl Reader {
    fn at(&self) -> String {
        self.path.concat()
    }

    fn member<'a>(
        &self,
        value: &'a Json,
        key: &str,
        expected: &'static str,
    ) -> Result<&'a Json, Error> {
        value.get(key).ok_or_else(|| Error::Facts {
            pointer: format!("{}/{key}", self.at()),
            expected,
            found: "nothing".to_owned(),
        })
    }

    fn text<'a>(&self, value: &'a Json, key: &str) -> Result<&'a str, Error> {
        let member = self.member(value, key, "a string")?;
        member
            .as_str()
            .ok_or_else(|| Error::facts(&format!("{}/{key}", self.at()), "a string", member))
    }

    fn list<'a>(&self, value: &'a Json, key: &str) -> Result<&'a [Json], Error> {
        let member = self.member(value, key, "an array")?;
        member
            .as_array()
            .ok_or_else(|| Error::facts(&format!("{}/{key}", self.at()), "an array", member))
    }

    fn within<T>(
        &mut self,
        segment: String,
        read: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.path.push(segment);
        let out = read(self);
        self.path.pop();
        out
    }

    fn ty(&mut self, value: &Json) -> Result<Ty, Error> {
        if self.path.len() > crate::MAX_TYPE_DEPTH {
            return Err(Error::TooDeep {
                pointer: self.at(),
                limit: crate::MAX_TYPE_DEPTH,
            });
        }
        let name = self.text(value, "k")?;
        let kind = match name {
            "string" => Kind::String {
                open: truthy(value.get("open")),
            },
            "number" => Kind::Number,
            "boolean" => Kind::Boolean,
            "null" => Kind::Null,
            "undefined" => Kind::Undefined,
            "never" => Kind::Never,
            "json" => Kind::Json,
            "date" => Kind::Date,
            "lit" => Kind::Lit(Lit::from_json(
                self.member(value, "v", "a literal")?,
                &format!("{}/v", self.at()),
            )?),
            "array" | "map" | "nullable" => {
                let of = self.member(value, "of", "a type")?;
                let of = self.within("/of".to_owned(), |reader| reader.ty(of))?;
                match name {
                    "array" => Kind::Array(of),
                    "map" => Kind::Map(of),
                    _ => Kind::Nullable(of),
                }
            }
            "tuple" | "union" | "intersection" => {
                let list = self.list(value, "of")?;
                let mut of = Vec::with_capacity(list.len());
                for (i, member) in list.iter().enumerate() {
                    of.push(self.within(format!("/of/{i}"), |reader| reader.ty(member))?);
                }
                match name {
                    "tuple" => Kind::Tuple(of),
                    "union" => Kind::Union(of),
                    _ => Kind::Intersection(of),
                }
            }
            "ref" => Kind::Ref(self.text(value, "id")?.to_owned()),
            "unsupported" => Kind::Unsupported {
                what: self.text(value, "what")?.to_owned(),
            },
            other => Kind::Other(other.to_owned()),
        };
        Ok(ty(kind))
    }

    fn fields(&mut self, value: &Json) -> Result<Rc<Vec<Field>>, Error> {
        let list = self.list(value, "fields")?;
        let mut out = Vec::with_capacity(list.len());
        for (i, field) in list.iter().enumerate() {
            out.push(self.within(format!("/fields/{i}"), |reader| {
                let declared = reader.member(field, "type", "a type")?;
                Ok(Field {
                    name: Rc::from(reader.text(field, "name")?),
                    optional: truthy(field.get("optional")),
                    ty: reader.within("/type".to_owned(), |reader| reader.ty(declared))?,
                })
            })?);
        }
        Ok(Rc::new(out))
    }

    fn optional_ty(&mut self, value: &Json, key: &str) -> Result<Option<Ty>, Error> {
        match value.get(key) {
            None | Some(Json::Null) => Ok(None),
            Some(declared) => self
                .within(format!("/{key}"), |reader| reader.ty(declared))
                .map(Some),
        }
    }

    fn body(&mut self, value: &Json) -> Result<Body, Error> {
        let unsupported = |value: &Json| {
            value
                .get("unsupported")
                .and_then(Json::as_array)
                .map_or(0, <[Json]>::len)
        };
        Ok(match self.text(value, "k")? {
            "object" => Body::Object {
                fields: self.fields(value)?,
                index: self.optional_ty(value, "index")?,
                unsupported: unsupported(value),
            },
            "class" => Body::Class {
                fields: self.fields(value)?,
                unsupported: unsupported(value),
                stream: self.optional_ty(value, "stream")?,
            },
            "alias" => {
                let of = self.member(value, "of", "a type")?;
                Body::Alias(self.within("/of".to_owned(), |reader| reader.ty(of))?)
            }
            "enum" => {
                let mut values = Vec::new();
                for (i, member) in self.list(value, "members")?.iter().enumerate() {
                    let at = format!("{}/members/{i}/value", self.at());
                    let value = member.get("value").ok_or_else(|| Error::Facts {
                        pointer: at.clone(),
                        expected: "a literal",
                        found: "nothing".to_owned(),
                    })?;
                    values.push(Lit::from_json(value, &at)?);
                }
                Body::Enum(values)
            }
            _ => Body::Other,
        })
    }
}

/// Whether a member is present and would count as true in a condition.
pub fn truthy(value: Option<&Json>) -> bool {
    match value {
        None | Some(Json::Null | Json::Bool(false)) => false,
        Some(Json::String(text)) => !text.is_empty(),
        Some(Json::Number(number)) => {
            let value = number.as_f64();
            value != 0.0 && !value.is_nan()
        }
        Some(_) => true,
    }
}

impl Inventory {
    /// Reads one type that stands outside the inventory, such as the type
    /// of an observed result. `at` names where it stands.
    pub fn read_type(value: &Json, at: &str) -> Result<Ty, Error> {
        Reader {
            path: vec![at.to_owned()],
        }
        .ty(value)
    }

    pub fn read(inventory: &Json) -> Result<Self, Error> {
        let mut reader = Reader {
            path: vec!["inventory".to_owned()],
        };
        let declared = reader.member(inventory, "defs", "an object")?;
        let members = declared
            .as_object()
            .ok_or_else(|| Error::facts("inventory/defs", "an object", declared))?;
        let mut defs = Defs::with_capacity(members.len());
        for (key, def) in members {
            let read = reader.within(format!("/defs/{key}"), |reader| {
                let body = reader.member(def, "body", "a definition body")?;
                Ok(Def {
                    id: reader.text(def, "id")?.to_owned(),
                    name: reader.text(def, "name")?.to_owned(),
                    body: reader.within("/body".to_owned(), |reader| reader.body(body))?,
                })
            })?;
            // A key written twice keeps its last value, as an object does.
            defs.insert(key.clone(), read);
        }
        let mut operations = Vec::new();
        for (i, op) in reader.list(inventory, "operations")?.iter().enumerate() {
            operations.push(reader.within(format!("/operations/{i}"), |reader| {
                let mut params = Vec::new();
                for (n, param) in reader.list(op, "params")?.iter().enumerate() {
                    let declared = reader.within(format!("/params/{n}"), |reader| {
                        reader.member(param, "type", "a type")
                    })?;
                    params.push(
                        reader.within(format!("/params/{n}/type"), |reader| reader.ty(declared))?,
                    );
                }
                let awaited = reader.member(op, "awaited", "a type")?;
                Ok(Operation {
                    id: reader.text(op, "id")?.to_owned(),
                    params,
                    awaited: reader.within("/awaited".to_owned(), |reader| reader.ty(awaited))?,
                })
            })?);
        }
        Ok(Self { defs, operations })
    }
}

// ---- object shapes -------------------------------------------------------

/// One alternative member set of an object-like type.
#[derive(Debug, Clone)]
pub struct Variant {
    pub fields: Rc<Vec<Field>>,
    pub index: Option<Ty>,
}

const MAX_VARIANTS: usize = 48;

/// References and compositions followed before a type is taken not to be
/// made of objects.
const MAX_SHAPE_DEPTH: usize = 40;

fn merge_fields(into: &[Field], from: &[Field]) -> Vec<Field> {
    let mut out = into.to_vec();
    for field in from {
        match out.iter().position(|f| f.name == field.name) {
            None => out.push(field.clone()),
            Some(at) => {
                let mine = &out[at];
                if mine.ty.is_absent() || !field.ty.is_absent() {
                    let keep = field.optional && !mine.optional && !mine.ty.is_absent();
                    if !keep {
                        out[at] = field.clone();
                    }
                }
            }
        }
    }
    out
}

fn merged_variant(variants: &[Variant]) -> Vec<Variant> {
    vec![Variant {
        fields: Rc::new(merged_fields(variants)),
        index: None,
    }]
}

/// The alternative object shapes of a type, or `None` when it is not made
/// of objects.
pub fn variants_of(t: &Ty, defs: &Defs) -> Option<Vec<Variant>> {
    variants_at(t, defs, 0)
}

fn variants_at(t: &Ty, defs: &Defs, guard: usize) -> Option<Vec<Variant>> {
    if guard > MAX_SHAPE_DEPTH {
        return None;
    }
    match &t.kind {
        Kind::Ref(id) => match &defs.get(id)?.body {
            Body::Object { fields, index, .. } => Some(vec![Variant {
                fields: Rc::clone(fields),
                index: index.clone(),
            }]),
            Body::Class { fields, .. } => Some(vec![Variant {
                fields: Rc::clone(fields),
                index: None,
            }]),
            Body::Alias(of) => variants_at(of, defs, guard + 1),
            _ => None,
        },
        Kind::Union(of) => {
            let mut out = Vec::new();
            for member in of {
                out.extend(variants_at(member, defs, guard + 1)?);
                if out.len() > MAX_VARIANTS {
                    return Some(merged_variant(&out));
                }
            }
            Some(out)
        }
        Kind::Intersection(of) => {
            let mut out = vec![Variant {
                fields: Rc::new(Vec::new()),
                index: None,
            }];
            for member in of {
                let inner = variants_at(member, defs, guard + 1)?;
                let mut next = Vec::with_capacity(out.len() * inner.len());
                for a in &out {
                    for b in &inner {
                        next.push(Variant {
                            fields: Rc::new(merge_fields(&a.fields, &b.fields)),
                            index: b.index.clone().or_else(|| a.index.clone()),
                        });
                    }
                }
                out = if next.len() > MAX_VARIANTS {
                    merged_variant(&next)
                } else {
                    next
                };
            }
            Some(out)
        }
        _ => None,
    }
}

/// One member list covering every variant. A member is optional unless
/// every variant requires it, and its type is the union of the types it has.
pub fn merged_fields(variants: &[Variant]) -> Vec<Field> {
    struct Entry {
        field: Field,
        types: Vec<Ty>,
        required: usize,
    }
    let mut order: Vec<Entry> = Vec::new();
    let mut seen: HashMap<Rc<str>, usize> = HashMap::new();
    for variant in variants {
        for field in variant.fields.iter() {
            let at = *seen.entry(Rc::clone(&field.name)).or_insert_with(|| {
                order.push(Entry {
                    field: field.clone(),
                    types: Vec::new(),
                    required: 0,
                });
                order.len() - 1
            });
            if field.ty.is_absent() {
                continue;
            }
            let entry = &mut order[at];
            if entry.field.ty.is_absent() {
                entry.field = field.clone();
            }
            if !field.optional {
                entry.required += 1;
            }
            if !entry.types.iter().any(|x| x.key() == field.ty.key()) {
                entry.types.push(Rc::clone(&field.ty));
            }
        }
    }
    order
        .into_iter()
        .filter(|entry| !entry.types.is_empty())
        .map(|entry| Field {
            name: entry.field.name,
            optional: entry.required < variants.len(),
            ty: if entry.types.len() == 1 {
                Rc::clone(&entry.types[0])
            } else {
                join_types(&entry.types)
            },
        })
        .collect()
}

/// A union that keeps null apart, as the lowering does.
pub fn join_types(types: &[Ty]) -> Ty {
    fn push(t: &Ty, flat: &mut Vec<Ty>, nullable: &mut bool) {
        match &t.kind {
            Kind::Union(of) => of.iter().for_each(|member| push(member, flat, nullable)),
            Kind::Nullable(of) => {
                *nullable = true;
                push(of, flat, nullable);
            }
            Kind::Null => *nullable = true,
            _ => {
                if !flat.iter().any(|x| x.key() == t.key()) {
                    flat.push(Rc::clone(t));
                }
            }
        }
    }
    let mut flat = Vec::new();
    let mut nullable = false;
    for t in types {
        push(t, &mut flat, &mut nullable);
    }
    let core = match flat.len() {
        0 => return ty(Kind::Null),
        1 => flat.swap_remove(0),
        _ => ty(Kind::Union(flat)),
    };
    if nullable {
        ty(Kind::Nullable(core))
    } else {
        core
    }
}
