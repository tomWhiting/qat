//! What the extractor recorded about an SDK: its declarations and what it was
//! observed to do. Read from `facts.json`; a document of another shape is an
//! error naming the place, never a panic.

use std::collections::HashMap;
use std::rc::Rc;

use ferry_rt::Json;

use crate::error::Error;
use crate::text::{Encoding, Pattern};

/// A place in a JSON document being read.
pub struct At<'a> {
    pub json: &'a Json,
    document: &'static str,
    pointer: String,
}

impl<'a> At<'a> {
    pub fn root(json: &'a Json, document: &'static str) -> At<'a> {
        At {
            json,
            document,
            pointer: String::new(),
        }
    }

    pub fn err(&self, expected: &str) -> Error {
        Error::Shape {
            document: self.document,
            pointer: self.pointer.clone(),
            expected: expected.to_owned(),
        }
    }

    fn child(&self, json: &'a Json, segment: &str) -> At<'a> {
        let mut pointer = String::with_capacity(self.pointer.len() + segment.len() + 1);
        pointer.push_str(&self.pointer);
        pointer.push('/');
        pointer.push_str(&segment.replace('~', "~0").replace('/', "~1"));
        At {
            json,
            document: self.document,
            pointer,
        }
    }

    /// A member that may be absent.
    pub fn maybe(&self, key: &str) -> Option<At<'a>> {
        self.json.get(key).map(|json| self.child(json, key))
    }

    /// A member that may be absent or null.
    pub fn present(&self, key: &str) -> Option<At<'a>> {
        self.maybe(key).filter(|at| !at.json.is_null())
    }

    pub fn get(&self, key: &str) -> Result<At<'a>, Error> {
        if self.json.as_object().is_none() {
            return Err(self.err("an object"));
        }
        self.maybe(key)
            .ok_or_else(|| self.err(&format!("a member {key:?}")))
    }

    pub fn str(&self) -> Result<&'a str, Error> {
        self.json.as_str().ok_or_else(|| self.err("a string"))
    }

    pub fn string(&self) -> Result<String, Error> {
        self.str().map(str::to_owned)
    }

    pub fn bool(&self) -> Result<bool, Error> {
        self.json.as_bool().ok_or_else(|| self.err("a boolean"))
    }

    pub fn u64(&self) -> Result<u64, Error> {
        match self.json {
            Json::Number(number) => number.as_u64(),
            _ => None,
        }
        .ok_or_else(|| self.err("a whole number"))
    }

    pub fn array(&self) -> Result<Vec<At<'a>>, Error> {
        let items = self.json.as_array().ok_or_else(|| self.err("an array"))?;
        Ok(items
            .iter()
            .enumerate()
            .map(|(n, json)| self.child(json, &n.to_string()))
            .collect())
    }

    pub fn object(&self) -> Result<Vec<(&'a str, At<'a>)>, Error> {
        let members = self.json.as_object().ok_or_else(|| self.err("an object"))?;
        Ok(members
            .iter()
            .map(|(key, json)| (key.as_str(), self.child(json, key)))
            .collect())
    }

    pub fn strings(&self) -> Result<Vec<String>, Error> {
        self.array()?.iter().map(At::string).collect()
    }

    /// A list of two-string lists.
    pub fn pairs(&self) -> Result<Vec<(String, String)>, Error> {
        let mut out = Vec::new();
        for item in self.array()? {
            let pair = item.array()?;
            let [name, value] = pair.as_slice() else {
                return Err(item.err("a pair"));
            };
            out.push((name.string()?, value.string()?));
        }
        Ok(out)
    }
}

/// Where a declaration sits in the SDK source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loc {
    pub file: String,
    pub line: u64,
    pub col: u64,
    pub end_line: u64,
    pub end_col: u64,
}

impl Loc {
    fn read(at: &At<'_>) -> Result<Loc, Error> {
        Ok(Loc {
            file: at.get("file")?.string()?,
            line: at.get("line")?.u64()?,
            col: at.get("col")?.u64()?,
            end_line: at.get("endLine")?.u64()?,
            end_col: at.get("endCol")?.u64()?,
        })
    }

    fn read_opt(at: &At<'_>, key: &str) -> Result<Option<Loc>, Error> {
        at.maybe(key).map(|loc| Loc::read(&loc)).transpose()
    }
}

/// A literal value of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    Str(String),
    /// The number as JavaScript writes it.
    Num(String),
    Bool(bool),
}

impl Literal {
    fn read(at: &At<'_>) -> Result<Literal, Error> {
        match at.json {
            Json::String(text) => Ok(Literal::Str(text.clone())),
            Json::Number(number) => Ok(Literal::Num(number.as_str().to_owned())),
            Json::Bool(value) => Ok(Literal::Bool(*value)),
            _ => Err(at.err("a string, number or boolean")),
        }
    }

    /// The literal as `JSON.stringify` writes it.
    pub fn json_text(&self) -> String {
        match self {
            Literal::Str(text) => Json::String(text.clone()).to_text(),
            Literal::Num(text) => text.clone(),
            Literal::Bool(value) => value.to_string(),
        }
    }
}

/// A declared type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeRef {
    String { open: bool },
    Number,
    Boolean,
    Null,
    Undefined,
    Never,
    Lit(Literal),
    Json,
    Array(Box<TypeRef>),
    Tuple(Vec<TypeRef>),
    Map(Box<TypeRef>),
    Union(Vec<TypeRef>),
    Intersection(Vec<TypeRef>),
    Nullable(Box<TypeRef>),
    Ref(String),
    /// A JavaScript `Date`: an instant, written as `toISOString` writes it.
    Date,
    Unsupported { what: String },
}

impl TypeRef {
    fn read(at: &At<'_>) -> Result<TypeRef, Error> {
        let of = || -> Result<Box<TypeRef>, Error> { Ok(Box::new(TypeRef::read(&at.get("of")?)?)) };
        let list = || -> Result<Vec<TypeRef>, Error> {
            at.get("of")?.array()?.iter().map(TypeRef::read).collect()
        };
        let kind = at.get("k")?;
        Ok(match kind.str()? {
            "string" => TypeRef::String {
                open: at.maybe("open").is_some_and(|open| open.json.as_bool() == Some(true)),
            },
            "number" => TypeRef::Number,
            "boolean" => TypeRef::Boolean,
            "null" => TypeRef::Null,
            "undefined" => TypeRef::Undefined,
            "never" => TypeRef::Never,
            "lit" => TypeRef::Lit(Literal::read(&at.get("v")?)?),
            "json" => TypeRef::Json,
            "array" => TypeRef::Array(of()?),
            "tuple" => TypeRef::Tuple(list()?),
            "map" => TypeRef::Map(of()?),
            "union" => TypeRef::Union(list()?),
            "intersection" => TypeRef::Intersection(list()?),
            "nullable" => TypeRef::Nullable(of()?),
            "ref" => TypeRef::Ref(at.get("id")?.string()?),
            "date" => TypeRef::Date,
            "unsupported" => TypeRef::Unsupported {
                what: at.get("what")?.string()?,
            },
            _ => return Err(kind.err("a known type kind")),
        })
    }

    /// The kind as the facts name it.
    pub fn k(&self) -> &'static str {
        match self {
            TypeRef::String { .. } => "string",
            TypeRef::Number => "number",
            TypeRef::Boolean => "boolean",
            TypeRef::Null => "null",
            TypeRef::Undefined => "undefined",
            TypeRef::Never => "never",
            TypeRef::Lit(_) => "lit",
            TypeRef::Json => "json",
            TypeRef::Array(_) => "array",
            TypeRef::Tuple(_) => "tuple",
            TypeRef::Map(_) => "map",
            TypeRef::Union(_) => "union",
            TypeRef::Intersection(_) => "intersection",
            TypeRef::Nullable(_) => "nullable",
            TypeRef::Ref(_) => "ref",
            TypeRef::Date => "date",
            TypeRef::Unsupported { .. } => "unsupported",
        }
    }

    /// A text that is the same for the same type.
    pub fn key(&self) -> String {
        let join = |of: &[TypeRef]| of.iter().map(TypeRef::key).collect::<Vec<_>>().join(",");
        match self {
            TypeRef::Lit(value) => format!("lit:{}", value.json_text()),
            TypeRef::Array(of) | TypeRef::Map(of) | TypeRef::Nullable(of) => {
                format!("{}<{}>", self.k(), of.key())
            }
            TypeRef::Tuple(of) | TypeRef::Union(of) | TypeRef::Intersection(of) => {
                format!("{}<{}>", self.k(), join(of))
            }
            TypeRef::Ref(id) => format!("ref:{id}"),
            TypeRef::Unsupported { what } => format!("unsupported:{what}"),
            TypeRef::String { open: true } => "string+".to_owned(),
            other => other.k().to_owned(),
        }
    }

    /// Whether a member of this type is never present.
    pub fn absent(&self) -> bool {
        matches!(self, TypeRef::Never | TypeRef::Undefined)
    }
}

/// A member of an object type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub optional: bool,
    pub ty: TypeRef,
    pub loc: Loc,
    /// Definition the member was inherited from.
    pub from: Option<String>,
}

impl Field {
    fn read(at: &At<'_>) -> Result<Rc<Field>, Error> {
        Ok(Rc::new(Field {
            name: at.get("name")?.string()?,
            optional: at.get("optional")?.bool()?,
            ty: TypeRef::read(&at.get("type")?)?,
            loc: Loc::read(&at.get("loc")?)?,
            from: at.maybe("from").map(|from| from.string()).transpose()?,
        }))
    }

    fn list(at: &At<'_>) -> Result<Vec<Rc<Field>>, Error> {
        at.array()?.iter().map(Field::read).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefBody {
    Object {
        fields: Vec<Rc<Field>>,
        index: Option<TypeRef>,
    },
    Alias(TypeRef),
    Enum {
        /// Member values, in declaration order.
        members: Vec<Literal>,
    },
    Class {
        fields: Vec<Rc<Field>>,
        /// Item type when instances are async iterable.
        stream: Option<TypeRef>,
        /// Names of the class and its ancestors, nearest first.
        lineage: Vec<String>,
    },
}

impl DefBody {
    pub fn k(&self) -> &'static str {
        match self {
            DefBody::Object { .. } => "object",
            DefBody::Alias(_) => "alias",
            DefBody::Enum { .. } => "enum",
            DefBody::Class { .. } => "class",
        }
    }
}

/// A named declaration of the SDK.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Def {
    pub id: String,
    /// Qualified TypeScript name, with type arguments when instantiated.
    pub name: String,
    pub loc: Loc,
    pub body: DefBody,
}

impl Def {
    fn read(at: &At<'_>) -> Result<Def, Error> {
        let body = at.get("body")?;
        let kind = body.get("k")?;
        let opt_type = |key: &str| -> Result<Option<TypeRef>, Error> {
            body.maybe(key).map(|ty| TypeRef::read(&ty)).transpose()
        };
        let body = match kind.str()? {
            "object" => DefBody::Object {
                fields: Field::list(&body.get("fields")?)?,
                index: opt_type("index")?,
            },
            "alias" => DefBody::Alias(TypeRef::read(&body.get("of")?)?),
            "enum" => DefBody::Enum {
                members: body
                    .get("members")?
                    .array()?
                    .iter()
                    .map(|member| Literal::read(&member.get("value")?))
                    .collect::<Result<_, _>>()?,
            },
            "class" => DefBody::Class {
                fields: Field::list(&body.get("fields")?)?,
                stream: opt_type("stream")?,
                lineage: body.get("lineage")?.strings()?,
            },
            _ => return Err(kind.err("a known definition kind")),
        };
        Ok(Def {
            id: at.get("id")?.string()?,
            name: at.get("name")?.string()?,
            loc: Loc::read(&at.get("loc")?)?,
            body,
        })
    }
}

/// Every definition, by id and in the order the facts list them.
#[derive(Debug, Default)]
pub struct Defs {
    list: Vec<Def>,
    index: HashMap<String, usize>,
}

impl Defs {
    pub fn get(&self, id: &str) -> Option<&Def> {
        self.index.get(id).map(|at| &self.list[*at])
    }

    pub fn values(&self) -> &[Def] {
        &self.list
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub optional: bool,
    pub rest: bool,
    pub ty: TypeRef,
    pub loc: Loc,
}

impl Param {
    fn list(at: &At<'_>) -> Result<Vec<Param>, Error> {
        at.array()?
            .iter()
            .map(|param| {
                Ok(Param {
                    name: param.get("name")?.string()?,
                    optional: param.get("optional")?.bool()?,
                    rest: param.get("rest")?.bool()?,
                    ty: TypeRef::read(&param.get("type")?)?,
                    loc: Loc::read(&param.get("loc")?)?,
                })
            })
            .collect()
    }
}

/// A call in a method body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallFact {
    /// Text of the callee expression.
    pub callee: String,
    /// Where the callee is declared, when the checker resolves it.
    pub target: Option<Loc>,
    pub target_name: Option<String>,
}

/// A public method of the SDK, one per overload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    /// Accessor chain from the client plus an overload index.
    pub id: String,
    pub path: Vec<String>,
    pub owner: String,
    pub method: String,
    pub overload: u64,
    pub overloads: u64,
    pub loc: Loc,
    pub params: Vec<Param>,
    pub deprecated: bool,
    /// Other accessor chains that reach the same method.
    pub aliases: Vec<Vec<String>>,
    /// The base the method is inherited from, when it is.
    pub inherited: Option<String>,
    pub calls: Vec<CallFact>,
    /// Texts of the string literals in the method body.
    pub literals: Vec<String>,
}

impl Operation {
    fn read(at: &At<'_>) -> Result<Operation, Error> {
        let mut calls = Vec::new();
        for call in at.get("calls")?.array()? {
            calls.push(CallFact {
                callee: call.get("callee")?.string()?,
                target: Loc::read_opt(&call, "target")?,
                target_name: call
                    .maybe("targetName")
                    .map(|name| name.string())
                    .transpose()?,
            });
        }
        let mut literals = Vec::new();
        for literal in at.get("literals")?.array()? {
            literals.push(literal.get("text")?.string()?);
        }
        Ok(Operation {
            id: at.get("id")?.string()?,
            path: at.get("path")?.strings()?,
            owner: at.get("owner")?.string()?,
            method: at.get("method")?.string()?,
            overload: at.get("overload")?.u64()?,
            overloads: at.get("overloads")?.u64()?,
            loc: Loc::read(&at.get("loc")?)?,
            params: Param::list(&at.get("params")?)?,
            deprecated: at.maybe("deprecated").is_some(),
            aliases: at
                .get("aliases")?
                .array()?
                .iter()
                .map(At::strings)
                .collect::<Result<_, _>>()?,
            inherited: at
                .maybe("inherited")
                .map(|base| base.string())
                .transpose()?
                .filter(|base| !base.is_empty()),
            calls,
            literals,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportFact {
    pub name: String,
    pub kind: String,
    pub loc: Loc,
    /// Definition id for type-like exports.
    pub def: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub path: Vec<String>,
    pub note: Option<String>,
    pub loc: Loc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientFact {
    pub name: String,
    pub loc: Loc,
    pub constructor_params: Vec<Param>,
    /// Non-method public members of the client and its resources.
    pub properties: Vec<Property>,
}

#[derive(Debug)]
pub struct Inventory {
    pub client: ClientFact,
    pub operations: Vec<Operation>,
    pub defs: Defs,
    pub exports: Vec<ExportFact>,
    /// Compiler diagnostics that touch the public surface, as recorded.
    pub diagnostics: Json,
}

impl Inventory {
    fn read(at: &At<'_>) -> Result<Inventory, Error> {
        let client = at.get("client")?;
        let mut properties = Vec::new();
        for property in client.get("properties")?.array()? {
            properties.push(Property {
                path: property.get("path")?.strings()?,
                note: property
                    .maybe("note")
                    .map(|note| note.string())
                    .transpose()?,
                loc: Loc::read(&property.get("loc")?)?,
            });
        }
        let mut defs = Defs::default();
        for (id, def) in at.get("defs")?.object()? {
            let def = Def::read(&def)?;
            defs.index.insert(id.to_owned(), defs.list.len());
            defs.list.push(def);
        }
        let mut exports = Vec::new();
        for export in at.get("exports")?.array()? {
            exports.push(ExportFact {
                name: export.get("name")?.string()?,
                kind: export.get("kind")?.string()?,
                loc: Loc::read(&export.get("loc")?)?,
                def: export.maybe("def").map(|def| def.string()).transpose()?,
            });
        }
        Ok(Inventory {
            client: ClientFact {
                name: client.get("name")?.string()?,
                loc: Loc::read(&client.get("loc")?)?,
                constructor_params: Param::list(&client.get("constructorParams")?)?,
                properties,
            },
            operations: at
                .get("operations")?
                .array()?
                .iter()
                .map(Operation::read)
                .collect::<Result<_, _>>()?,
            defs,
            exports,
            diagnostics: at.get("diagnostics")?.json.clone(),
        })
    }
}

/// How the SDK rewrites a value on its way into the body.
#[derive(Debug, Clone, PartialEq)]
pub enum Transfer {
    Same,
    Object {
        /// Wire member, input member and the rewrite between them.
        members: Vec<(String, String, Transfer)>,
        dropped: Vec<String>,
        /// Whether the SDK adds members of its own.
        constants: bool,
        rest: bool,
    },
    Array(Box<Transfer>),
    Unknown,
}

impl Transfer {
    fn read(at: &At<'_>) -> Result<Transfer, Error> {
        let kind = at.get("k")?;
        Ok(match kind.str()? {
            "same" => Transfer::Same,
            "array" => Transfer::Array(Box::new(Transfer::read(&at.get("of")?)?)),
            "object" => {
                let mut members = Vec::new();
                for member in at.get("members")?.array()? {
                    members.push((
                        member.get("wire")?.string()?,
                        member.get("from")?.string()?,
                        Transfer::read(&member.get("via")?)?,
                    ));
                }
                Transfer::Object {
                    members,
                    dropped: at.get("dropped")?.strings()?,
                    constants: !at.get("constants")?.array()?.is_empty(),
                    rest: at.get("rest")?.bool()?,
                }
            }
            "unknown" => Transfer::Unknown,
            _ => return Err(kind.err("a known transfer kind")),
        })
    }
}

/// Where an input reaches the request.
#[derive(Debug, Clone, PartialEq)]
pub enum Placement {
    Body { key: String, via: Transfer },
    BodyRoot { via: Transfer },
    Path,
    Query { name: String, style: String },
    QueryEntries,
    Header {
        name: String,
        prefix: String,
        suffix: String,
        join: Option<String>,
    },
    HeaderEntries,
    Origin,
}

impl Placement {
    fn read(at: &At<'_>) -> Result<Placement, Error> {
        let kind = at.get("at")?;
        Ok(match kind.str()? {
            "body" => Placement::Body {
                key: at.get("key")?.string()?,
                via: Transfer::read(&at.get("via")?)?,
            },
            "body-root" => Placement::BodyRoot {
                via: Transfer::read(&at.get("via")?)?,
            },
            "path" => Placement::Path,
            "query" => Placement::Query {
                name: at.get("name")?.string()?,
                style: at.get("style")?.string()?,
            },
            "query-entries" => Placement::QueryEntries,
            "header" => Placement::Header {
                name: at.get("name")?.string()?,
                prefix: at.get("prefix")?.string()?,
                suffix: at.get("suffix")?.string()?,
                join: at.maybe("join").map(|join| join.string()).transpose()?,
            },
            "header-entries" => Placement::HeaderEntries,
            "origin" => Placement::Origin,
            _ => return Err(kind.err("a known placement")),
        })
    }

    /// The placement in words, for reports.
    pub fn text(&self) -> String {
        match self {
            Placement::Body { key, .. } => format!("body member {key}"),
            Placement::BodyRoot { .. } => "whole body".to_owned(),
            Placement::Path => "path".to_owned(),
            Placement::Query { name, style } => format!("query {name} ({style})"),
            Placement::Header { name, .. } => format!("header {name}"),
            Placement::QueryEntries => "query entries".to_owned(),
            Placement::HeaderEntries => "header entries".to_owned(),
            Placement::Origin => "origin".to_owned(),
        }
    }
}

/// What one input was observed to do.
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    /// Argument index, then member names.
    pub source: Vec<String>,
    pub optional: bool,
    pub status: String,
    /// What a null value for a nullable input became.
    pub null_sent: Option<String>,
    pub placements: Vec<Placement>,
    /// The request slots the input changed in a way that was not generalised.
    pub effects: Vec<String>,
    pub why: Option<String>,
}

impl Binding {
    fn list(at: &At<'_>) -> Result<Vec<Binding>, Error> {
        let mut out = Vec::new();
        for binding in at.array()? {
            let mut effects = Vec::new();
            for effect in binding.get("effects")?.array()? {
                effects.push(effect.get("slot")?.string()?);
            }
            out.push(Binding {
                source: binding.get("source")?.strings()?,
                optional: binding.get("optional")?.bool()?,
                status: binding.get("status")?.string()?,
                null_sent: binding
                    .maybe("nullSent")
                    .map(|sent| sent.string())
                    .transpose()?,
                placements: binding
                    .get("placements")?
                    .array()?
                    .iter()
                    .map(Placement::read)
                    .collect::<Result<_, _>>()?,
                effects,
                why: binding.maybe("why").map(|why| why.string()).transpose()?,
            });
        }
        Ok(out)
    }

    /// The source as one text, for comparing sources.
    pub fn source_key(&self) -> String {
        self.source.join("/")
    }
}

fn read_encoding(at: &At<'_>) -> Result<Encoding, Error> {
    Ok(Encoding {
        safe: at.get("safe")?.string()?,
        rejected: at.get("rejected")?.string()?,
        space_as_plus: at.get("spaceAsPlus")?.bool()?,
        raw: at.maybe("raw").is_some_and(|raw| raw.json.as_bool() == Some(true)),
        unknown: at
            .maybe("unknown")
            .map(|why| why.string())
            .transpose()?
            .filter(|why| !why.is_empty()),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum PathPart {
    Lit(String),
    Input {
        source: Vec<String>,
        encoding: Encoding,
    },
}

/// How a method builds its request.
#[derive(Debug, Clone, PartialEq)]
pub struct RequestModel {
    pub method: String,
    pub origin: String,
    pub path: Vec<PathPart>,
    /// Query entries present with only required inputs and not attributed to any.
    pub const_query: Vec<(String, String)>,
    /// How query values are percent-encoded, when a text input reaches the query.
    pub query_encoding: Option<Encoding>,
    /// Query names as sent, keyed by their decoded form, in the order sent.
    pub query_names: Vec<(String, String)>,
    /// Headers of the baseline not attributed to an input of the method.
    pub const_headers: Vec<(String, String)>,
    pub body_kind: String,
    /// Body members present with only required inputs and not attributed to any.
    pub const_body: Vec<(String, Json)>,
    /// Wire member order with every bound input present.
    pub body_order: Vec<String>,
    /// Arguments whose undeclared members are transmitted, and where.
    pub rest: Vec<(u64, String)>,
    pub bindings: Vec<Binding>,
    pub notes: Vec<String>,
}

impl RequestModel {
    fn read(at: &At<'_>) -> Result<RequestModel, Error> {
        let mut path = Vec::new();
        for part in at.get("path")?.array()? {
            path.push(match part.maybe("lit") {
                Some(lit) => PathPart::Lit(lit.string()?),
                None => PathPart::Input {
                    source: part.get("source")?.strings()?,
                    encoding: read_encoding(&part.get("encoding")?)?,
                },
            });
        }
        let mut query_names = Vec::new();
        for (name, sent) in at.get("queryNames")?.object()? {
            query_names.push((name.to_owned(), sent.string()?));
        }
        let mut const_body = Vec::new();
        for entry in at.get("constBody")?.array()? {
            let pair = entry.array()?;
            let [key, value] = pair.as_slice() else {
                return Err(entry.err("a pair"));
            };
            const_body.push((key.string()?, value.json.clone()));
        }
        let mut rest = Vec::new();
        for entry in at.get("rest")?.array()? {
            rest.push((entry.get("arg")?.u64()?, entry.get("to")?.string()?));
        }
        Ok(RequestModel {
            method: at.get("method")?.string()?,
            origin: at.get("origin")?.string()?,
            path,
            const_query: at.get("constQuery")?.pairs()?,
            query_encoding: at
                .maybe("queryEncoding")
                .map(|encoding| read_encoding(&encoding))
                .transpose()?,
            query_names,
            const_headers: at.get("constHeaders")?.pairs()?,
            body_kind: at.get("bodyKind")?.string()?,
            const_body,
            body_order: at.get("bodyOrder")?.strings()?,
            rest,
            bindings: Binding::list(&at.get("bindings")?)?,
            notes: at.get("notes")?.strings()?,
        })
    }

    /// The query name as sent for a decoded name, when one was observed.
    pub fn query_name(&self, name: &str) -> Option<&str> {
        self.query_names
            .iter()
            .find(|(decoded, _)| decoded == name)
            .map(|(_, sent)| sent.as_str())
    }
}

/// A request the SDK tried to send, where its body is text or absent.
#[derive(Debug, Clone, PartialEq)]
pub struct Captured {
    pub method: String,
    pub url: String,
    /// The header list as recorded.
    pub headers: Json,
    pub body_kind: String,
    pub body_text: Option<String>,
}

/// Arguments and the request they produced.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub args: Json,
    pub request: Captured,
}

impl Sample {
    fn read(at: &At<'_>) -> Result<Sample, Error> {
        let request = at.get("request")?;
        let body = request.get("body")?;
        let args = at.get("args")?;
        args.array()?;
        Ok(Sample {
            args: args.json.clone(),
            request: Captured {
                method: request.get("method")?.string()?,
                url: request.get("url")?.string()?,
                headers: request.get("headers")?.json.clone(),
                body_kind: body.get("kind")?.string()?,
                body_text: body.maybe("text").map(|text| text.string()).transpose()?,
            },
        })
    }
}

/// A frame of the stack at the moment a request was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub function: String,
    pub file: String,
    pub line: u64,
}

/// What probing one operation's request found.
#[derive(Debug, Clone, PartialEq)]
pub struct OpProbe {
    pub status: String,
    pub why: Option<String>,
    pub request: Option<RequestModel>,
    pub stack: Vec<Frame>,
    /// Baseline arguments and capture.
    pub sample: Option<Sample>,
    /// Arguments with every composable optional input present.
    pub full: Option<Sample>,
}

impl OpProbe {
    fn read(at: &At<'_>) -> Result<OpProbe, Error> {
        let mut stack = Vec::new();
        for frame in at.get("stack")?.array()? {
            stack.push(Frame {
                function: frame
                    .maybe("fn")
                    .map(|name| name.string())
                    .transpose()?
                    .unwrap_or_default(),
                file: frame.get("file")?.string()?,
                line: frame.get("line")?.u64()?,
            });
        }
        let sample = |key: &str| -> Result<Option<Sample>, Error> {
            at.maybe(key).map(|sample| Sample::read(&sample)).transpose()
        };
        Ok(OpProbe {
            status: at.get("status")?.string()?,
            why: at.maybe("why").map(|why| why.string()).transpose()?,
            request: at
                .maybe("request")
                .map(|request| RequestModel::read(&request))
                .transpose()?,
            stack,
            sample: sample("sample")?,
            full: sample("full")?,
        })
    }
}

/// Where a part of a result came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    pub src: String,
    /// Pointer into the body, for a part taken from it.
    pub pointer: Option<String>,
    /// Header name, for a part taken from one header.
    pub name: Option<String>,
    /// Members, for an object.
    pub fields: Vec<(String, Leaf)>,
    /// What an opaque part is.
    pub what: Option<String>,
}

impl Leaf {
    fn read(at: &At<'_>) -> Result<Leaf, Error> {
        let mut fields = Vec::new();
        if let Some(list) = at.maybe("fields") {
            fields = Leaf::fields(&list)?;
        }
        let text = |key: &str| -> Result<Option<String>, Error> {
            at.maybe(key).map(|value| value.string()).transpose()
        };
        Ok(Leaf {
            src: at.get("src")?.string()?,
            pointer: text("pointer")?,
            name: text("name")?,
            fields,
            what: text("what")?,
        })
    }

    fn fields(at: &At<'_>) -> Result<Vec<(String, Leaf)>, Error> {
        let mut out = Vec::new();
        for entry in at.array()? {
            let pair = entry.array()?;
            let [name, leaf] = pair.as_slice() else {
                return Err(entry.err("a pair"));
            };
            out.push((name.string()?, Leaf::read(leaf)?));
        }
        Ok(out)
    }

    /// Whether this part is the whole response body.
    pub fn whole_body(&self) -> bool {
        self.src == "body" && self.pointer.as_deref() == Some("")
    }

    /// The member of an object result that is the whole body, when one is.
    pub fn envelope_member(&self) -> Option<&str> {
        if self.src != "object" {
            return None;
        }
        self.fields
            .iter()
            .find(|(_, leaf)| leaf.whole_body())
            .map(|(name, _)| name.as_str())
    }
}

/// What a method did with one canned response.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub case: String,
    pub status: u64,
    pub outcome: String,
    pub shape: Leaf,
    /// The shape as recorded, for comparing shapes exactly.
    pub shape_json: Json,
    /// Constructor names from the thrown value up to Error.
    pub lineage: Vec<String>,
    pub requests: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamRule {
    /// Event name, or none for an event with no name.
    pub event: Option<String>,
    pub data: String,
    pub outcome: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamModel {
    pub framing: String,
    /// Whether yielded items equal the JSON sent.
    pub passthrough: bool,
    pub rules: Vec<StreamRule>,
}

/// How a method interprets responses.
#[derive(Debug, Clone, PartialEq)]
pub struct ResultModel {
    pub kind: String,
    /// The declared result without the members the SDK adds after decoding.
    pub wire: TypeRef,
    /// Members the SDK adds to the result, and where their values come from.
    pub extras: Vec<(String, Leaf)>,
    pub rows: Vec<Row>,
    /// The declared type of the body, when the result wraps it in one member.
    pub body_type: Option<TypeRef>,
    /// The success body sent and what the method returned for it.
    pub sample: Option<(String, Option<Json>)>,
    pub stream: Option<StreamModel>,
    pub why: Option<String>,
}

impl ResultModel {
    fn read(at: &At<'_>) -> Result<ResultModel, Error> {
        let mut rows = Vec::new();
        for row in at.get("rows")?.array()? {
            let shape = row.get("shape")?;
            rows.push(Row {
                case: row.get("case")?.string()?,
                status: row.get("status")?.u64()?,
                outcome: row.get("outcome")?.string()?,
                shape: Leaf::read(&shape)?,
                shape_json: shape.json.clone(),
                lineage: row
                    .maybe("lineage")
                    .map(|lineage| lineage.strings())
                    .transpose()?
                    .unwrap_or_default(),
                requests: row.get("requests")?.u64()?,
            });
        }
        let stream = match at.maybe("stream") {
            None => None,
            Some(stream) => {
                let mut rules = Vec::new();
                for rule in stream.get("rules")?.array()? {
                    rules.push(StreamRule {
                        event: rule
                            .present("event")
                            .map(|event| event.string())
                            .transpose()?,
                        data: rule.get("data")?.string()?,
                        outcome: rule.get("outcome")?.string()?,
                    });
                }
                Some(StreamModel {
                    framing: stream.get("framing")?.string()?,
                    passthrough: stream.get("passthrough")?.bool()?,
                    rules,
                })
            }
        };
        let sample = match at.maybe("sample") {
            None => None,
            Some(sample) => Some((
                sample.get("body")?.string()?,
                sample.maybe("value").map(|value| value.json.clone()),
            )),
        };
        Ok(ResultModel {
            kind: at.get("kind")?.string()?,
            wire: TypeRef::read(&at.get("wire")?)?,
            extras: Leaf::fields(&at.get("extras")?)?,
            rows,
            body_type: at
                .maybe("bodyType")
                .map(|ty| TypeRef::read(&ty))
                .transpose()?,
            sample,
            stream,
            why: at.maybe("why").map(|why| why.string()).transpose()?,
        })
    }
}

/// What the reference operation did with one further status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenStatus {
    pub status: u64,
    pub outcome: String,
    pub lineage: Vec<String>,
    pub requests: u64,
    pub nulls: Vec<String>,
}

/// Behaviour of the client as a whole.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiFacts {
    /// The operation whose request shows client-wide behaviour.
    pub reference: String,
    /// Origin of requests when the client is built from the settings alone.
    pub origin: String,
    /// Where each client constructor input reaches the request.
    pub config: Vec<Binding>,
    /// Constructor inputs present in the settings, by source, with the value used.
    pub baseline: Vec<(Vec<String>, Json)>,
    /// Headers whose value depends on the host platform or runtime.
    pub environment_headers: Vec<String>,
    /// Headers whose value differs between attempts at one request.
    pub attempt_headers: Vec<String>,
    /// Environment variables the SDK read.
    pub environment_variables: Vec<String>,
    pub statuses: Vec<SeenStatus>,
}

impl ApiFacts {
    fn read(at: &At<'_>) -> Result<ApiFacts, Error> {
        let mut baseline = Vec::new();
        for entry in at.get("baseline")?.array()? {
            baseline.push((
                entry.get("source")?.strings()?,
                entry.get("value")?.json.clone(),
            ));
        }
        let mut statuses = Vec::new();
        for seen in at.get("statuses")?.array()? {
            let list = |key: &str| -> Result<Vec<String>, Error> {
                Ok(seen
                    .maybe(key)
                    .map(|list| list.strings())
                    .transpose()?
                    .unwrap_or_default())
            };
            statuses.push(SeenStatus {
                status: seen.get("status")?.u64()?,
                outcome: seen.get("outcome")?.string()?,
                lineage: list("lineage")?,
                requests: seen.get("requests")?.u64()?,
                nulls: list("nulls")?,
            });
        }
        Ok(ApiFacts {
            reference: at.get("reference")?.string()?,
            origin: at.get("origin")?.string()?,
            config: Binding::list(&at.get("config")?)?,
            baseline,
            environment_headers: at.get("environmentHeaders")?.strings()?,
            attempt_headers: at.get("attemptHeaders")?.strings()?,
            environment_variables: at.get("environmentVariables")?.strings()?,
            statuses,
        })
    }
}

#[derive(Debug, Default)]
pub struct Observations {
    pub api: Option<ApiFacts>,
    pub ops: HashMap<String, OpProbe>,
    pub results: HashMap<String, ResultModel>,
}

/// Settings that shape what is emitted.
#[derive(Debug, Clone)]
pub struct Settings {
    /// Members whose names match are internal to the SDK.
    pub internal: Option<Pattern>,
    /// Header name patterns left out of generated requests, with the reason.
    pub exclude_headers: Vec<(Pattern, String)>,
}

/// The canned responses the extractor answered probes with.
#[derive(Debug, Clone)]
pub struct Canned {
    pub response_headers: Json,
    pub error_statuses: Vec<u64>,
    pub error_bodies: Vec<(u64, Json)>,
}

#[derive(Debug)]
pub struct Facts {
    pub api: String,
    /// The overlay applied to the pinned inputs, when one was.
    pub overlay: Option<String>,
    pub provenance: Vec<String>,
    pub settings: Settings,
    pub canned: Canned,
    pub inventory: Inventory,
    pub observations: Observations,
}

impl Facts {
    pub fn read(json: &Json) -> Result<Facts, Error> {
        let at = At::root(json, "facts.json");
        let settings = at.get("settings")?;
        let mut exclude_headers = Vec::new();
        if let Some(rules) = settings.maybe("excludeHeaders") {
            for rule in rules.array()? {
                exclude_headers.push((
                    Pattern::parse(rule.get("pattern")?.str()?)?,
                    rule.get("why")?.string()?,
                ));
            }
        }
        let internal = settings
            .maybe("internal")
            .map(|pattern| pattern.str().and_then(Pattern::parse))
            .transpose()?;
        let canned = at.get("canned")?;
        let mut error_statuses = Vec::new();
        for status in canned.get("errorStatuses")?.array()? {
            error_statuses.push(status.u64()?);
        }
        let mut error_bodies = Vec::new();
        for entry in canned.get("errorBodies")?.array()? {
            let pair = entry.array()?;
            let [status, body] = pair.as_slice() else {
                return Err(entry.err("a pair"));
            };
            error_bodies.push((status.u64()?, body.json.clone()));
        }
        let observed = at.get("observations")?;
        let mut observations = Observations {
            api: observed
                .maybe("api")
                .map(|api| ApiFacts::read(&api))
                .transpose()?,
            ..Observations::default()
        };
        for (id, probe) in observed.get("ops")?.object()? {
            observations.ops.insert(id.to_owned(), OpProbe::read(&probe)?);
        }
        for (id, result) in observed.get("results")?.object()? {
            observations
                .results
                .insert(id.to_owned(), ResultModel::read(&result)?);
        }
        Ok(Facts {
            api: at.get("api")?.string()?,
            overlay: at
                .present("overlay")
                .map(|overlay| overlay.string())
                .transpose()?,
            provenance: at.get("provenance")?.strings()?,
            settings: Settings {
                internal,
                exclude_headers,
            },
            canned: Canned {
                response_headers: canned.get("responseHeaders")?.json.clone(),
                error_statuses,
                error_bodies,
            },
            inventory: Inventory::read(&at.get("inventory")?)?,
            observations,
        })
    }
}
