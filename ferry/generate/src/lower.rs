//! Lower SDK types to Rust items with codecs. Every item keeps what it does
//! not recognise: structs carry undeclared members, enums carry unknown
//! variants. A type with no faithful Rust shape is carried as raw JSON and
//! noted.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ferry_rt::Json;

use crate::facts::{Def, DefBody, Defs, Field, Literal, Loc, TypeRef};
use crate::text::{Pattern, bare, cmp_utf16, module_of, pascal, snake, take_utf16};

/// A Rust type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum R {
    Prim(&'static str),
    /// An item, by its key.
    Item(String),
    Vec(Box<R>),
    Map(Box<R>),
    Nullable(Box<R>),
    Box(Box<R>),
}

const STRING: R = R::Prim("String");
const F64: R = R::Prim("f64");
const I64: R = R::Prim("i64");
const BOOL: R = R::Prim("bool");
pub const JSON_R: R = R::Prim("Json");
const TIMESTAMP: R = R::Prim("crate::rt::Timestamp");

/// A member of a generated struct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SField {
    pub wire: String,
    pub rust: String,
    pub ty: R,
    pub optional: bool,
    /// A required member with one declared value: emitted and checked, not stored.
    pub literal: Option<Literal>,
    /// An optional member with one declared value: stored as present or absent.
    pub flag: Option<Literal>,
    pub loc: Option<Loc>,
    /// Definition the member was declared in.
    pub def: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaggedVariant {
    pub values: Vec<String>,
    pub variant: String,
    pub ty: R,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindVariant {
    /// The JSON kind: string, number, bool, array or object.
    pub kind: &'static str,
    pub variant: &'static str,
    pub ty: R,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemBody {
    Struct {
        fields: Vec<SField>,
    },
    Strings {
        /// Wire value and variant name.
        values: Vec<(String, String)>,
        open: bool,
    },
    Tagged {
        tag: String,
        variants: Vec<TaggedVariant>,
    },
    Kinds {
        variants: Vec<KindVariant>,
    },
}

impl ItemBody {
    pub fn k(&self) -> &'static str {
        match self {
            ItemBody::Struct { .. } => "struct",
            ItemBody::Strings { .. } => "strings",
            ItemBody::Tagged { .. } => "tagged",
            ItemBody::Kinds { .. } => "kinds",
        }
    }
}

/// A generated type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub key: String,
    pub module: Vec<String>,
    pub name: String,
    pub loc: Option<Loc>,
    /// SDK definition the item stands for, when it has one.
    pub def: Option<String>,
    /// TypeScript name or position, for reports.
    pub origin: String,
    pub body: ItemBody,
}

/// Something about a type that the reader of the findings should know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeNote {
    /// opaque, widened or excluded.
    pub kind: &'static str,
    /// Where the type sits, in TypeScript terms.
    pub owner: String,
    pub def: Option<String>,
    pub field: Option<String>,
    pub op: Option<String>,
    pub why: String,
    pub loc: Option<Loc>,
}

/// Where a type being lowered sits.
#[derive(Debug, Clone, Default)]
pub struct Ctx {
    pub module: Vec<String>,
    pub hint: String,
    pub owner: String,
    pub def: Option<String>,
    pub field: Option<String>,
    pub op: Option<String>,
    pub loc: Option<Loc>,
    pub integer: bool,
    /// Lower class instances from their data members, as a decoded result.
    pub classes: bool,
    /// Key for the item this type becomes, when it is a named alias.
    pub named: Option<String>,
}

impl Ctx {
    fn unnamed(&self) -> Ctx {
        Ctx {
            named: None,
            ..self.clone()
        }
    }

    fn hinted(&self, hint: String) -> Ctx {
        Ctx {
            hint,
            ..self.clone()
        }
    }
}

/// How the specification widens a member the SDK declares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Widen {
    pub optional: bool,
    pub nullable: bool,
    pub opaque: bool,
}

/// A deliberate removal, to show that verification notices it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mutation {
    /// Definition id and member name.
    pub drop_field: Option<(String, String)>,
    /// Definition id and literal value.
    pub drop_variant: Option<(String, String)>,
}

/// Names generated code uses for runtime items; a generated type may not take them.
const RESERVED: &[&str] = &[
    "Json",
    "Map",
    "Nullable",
    "Encode",
    "Decode",
    "Cx",
    "DecodeError",
    "NoteKind",
    "Option",
    "Vec",
    "Box",
    "String",
    "Result",
    "Some",
    "None",
    "Ok",
    "Err",
    "Self",
];

/// One alternative object shape of a type.
#[derive(Debug, Clone)]
pub struct Variant {
    pub fields: Vec<Rc<Field>>,
    pub index: Option<TypeRef>,
}

const MAX_VARIANTS: usize = 48;

fn merge_fields(into: &[Rc<Field>], from: &[Rc<Field>]) -> Vec<Rc<Field>> {
    let mut out = into.to_vec();
    for field in from {
        match out.iter().position(|held| held.name == field.name) {
            None => out.push(Rc::clone(field)),
            Some(at) => {
                if out[at].ty.absent() || !field.ty.absent() {
                    let keep = field.optional && !out[at].optional && !out[at].ty.absent();
                    if !keep {
                        out[at] = Rc::clone(field);
                    }
                }
            }
        }
    }
    out
}

/// The alternative object shapes of a type, or nothing when it is not made of objects.
pub fn variants_of(t: &TypeRef, defs: &Defs, guard: usize) -> Option<Vec<Variant>> {
    if guard > 40 {
        return None;
    }
    match t {
        TypeRef::Ref(id) => match &defs.get(id)?.body {
            DefBody::Object { fields, index } => Some(vec![Variant {
                fields: fields.clone(),
                index: index.clone(),
            }]),
            DefBody::Class { fields, .. } => Some(vec![Variant {
                fields: fields.clone(),
                index: None,
            }]),
            DefBody::Alias(of) => variants_of(of, defs, guard + 1),
            DefBody::Enum { .. } => None,
        },
        TypeRef::Union(of) => {
            let mut out = Vec::new();
            for member in of {
                out.extend(variants_of(member, defs, guard + 1)?);
                if out.len() > MAX_VARIANTS {
                    return Some(vec![Variant {
                        fields: merged_fields(&out),
                        index: None,
                    }]);
                }
            }
            Some(out)
        }
        TypeRef::Intersection(of) => {
            let mut out = vec![Variant {
                fields: Vec::new(),
                index: None,
            }];
            for member in of {
                let inner = variants_of(member, defs, guard + 1)?;
                let mut next = Vec::new();
                for a in &out {
                    for b in &inner {
                        next.push(Variant {
                            fields: merge_fields(&a.fields, &b.fields),
                            index: b.index.clone().or_else(|| a.index.clone()),
                        });
                    }
                }
                out = if next.len() > MAX_VARIANTS {
                    vec![Variant {
                        fields: merged_fields(&next),
                        index: None,
                    }]
                } else {
                    next
                };
            }
            Some(out)
        }
        _ => None,
    }
}

/// One member list covering every variant. A member is optional unless every
/// variant requires it, and its type is the union of the types it has.
pub fn merged_fields(variants: &[Variant]) -> Vec<Rc<Field>> {
    struct Entry {
        field: Rc<Field>,
        types: Vec<TypeRef>,
        keys: Vec<String>,
        required: usize,
    }
    let mut order: Vec<String> = Vec::new();
    let mut seen: HashMap<String, Entry> = HashMap::new();
    for variant in variants {
        for field in &variant.fields {
            let entry = seen.entry(field.name.clone()).or_insert_with(|| {
                order.push(field.name.clone());
                Entry {
                    field: Rc::clone(field),
                    types: Vec::new(),
                    keys: Vec::new(),
                    required: 0,
                }
            });
            if field.ty.absent() {
                continue;
            }
            if entry.field.ty.absent() {
                entry.field = Rc::clone(field);
            }
            if !field.optional {
                entry.required += 1;
            }
            let key = field.ty.key();
            if !entry.keys.contains(&key) {
                entry.keys.push(key);
                entry.types.push(field.ty.clone());
            }
        }
    }
    let mut out = Vec::new();
    for name in &order {
        let Some(entry) = seen.get(name) else {
            continue;
        };
        if entry.types.is_empty() {
            continue;
        }
        out.push(Rc::new(Field {
            optional: entry.required < variants.len(),
            ty: if entry.types.len() == 1 {
                entry.types[0].clone()
            } else {
                join_types(&entry.types)
            },
            ..(*entry.field).clone()
        }));
    }
    out
}

/// A union that keeps null apart, as the lowering does.
pub fn join_types(types: &[TypeRef]) -> TypeRef {
    fn push(t: &TypeRef, flat: &mut Vec<TypeRef>, keys: &mut Vec<String>, nullable: &mut bool) {
        match t {
            TypeRef::Union(of) => {
                for member in of {
                    push(member, flat, keys, nullable);
                }
            }
            TypeRef::Nullable(of) => {
                *nullable = true;
                push(of, flat, keys, nullable);
            }
            TypeRef::Null => *nullable = true,
            other => {
                let key = other.key();
                if !keys.contains(&key) {
                    keys.push(key);
                    flat.push(other.clone());
                }
            }
        }
    }
    let mut flat = Vec::new();
    let mut keys = Vec::new();
    let mut nullable = false;
    for t in types {
        push(t, &mut flat, &mut keys, &mut nullable);
    }
    let core = match flat.len() {
        0 => TypeRef::Null,
        1 => flat.remove(0),
        _ => TypeRef::Union(flat),
    };
    if nullable && core != TypeRef::Null {
        TypeRef::Nullable(Box::new(core))
    } else {
        core
    }
}

/// The members of a union, sorted by the JSON kind of their values.
#[derive(Default)]
struct Groups {
    strings: Vec<TypeRef>,
    numbers: Vec<TypeRef>,
    bools: Vec<TypeRef>,
    arrays: Vec<TypeRef>,
    objects: Vec<TypeRef>,
}

pub struct RustTypes<'a> {
    items: Vec<Item>,
    index: HashMap<String, usize>,
    pub notes: Vec<TypeNote>,
    noted: HashSet<(&'static str, String, String, Option<String>, Option<String>)>,
    defs: &'a Defs,
    /// The reconciled joins, by definition id.
    joins: Option<&'a Json>,
    widen: HashMap<String, Widen>,
    internal: Option<Pattern>,
    mutation: Mutation,
    names: HashMap<String, HashSet<String>>,
    anon: HashMap<String, String>,
    building: HashSet<String>,
    /// Definitions some lowered type referred to.
    pub reached: HashSet<String>,
}

impl<'a> RustTypes<'a> {
    pub fn new(
        defs: &'a Defs,
        joins: Option<&'a Json>,
        widen: HashMap<String, Widen>,
        internal: Option<Pattern>,
        mutation: Mutation,
    ) -> RustTypes<'a> {
        RustTypes {
            items: Vec::new(),
            index: HashMap::new(),
            notes: Vec::new(),
            noted: HashSet::new(),
            defs,
            joins,
            widen,
            internal,
            mutation,
            names: HashMap::new(),
            anon: HashMap::new(),
            building: HashSet::new(),
            reached: HashSet::new(),
        }
    }

    /// Every item, in the order it was first met.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn has(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub fn item(&self, key: &str) -> Option<&Item> {
        self.index.get(key).map(|at| &self.items[*at])
    }

    fn insert(&mut self, item: Item) -> usize {
        let at = self.items.len();
        self.index.insert(item.key.clone(), at);
        self.items.push(item);
        at
    }

    fn alloc(&mut self, module: &[String], want: &str) -> String {
        let used = self
            .names
            .entry(module.join("/"))
            .or_insert_with(|| RESERVED.iter().map(|name| (*name).to_owned()).collect());
        let mut name = want.to_owned();
        let mut n = 2;
        while used.contains(&name) {
            name = format!("{want}{n}");
            n += 1;
        }
        used.insert(name.clone());
        name
    }

    /// The key for an item with no definition of its own: stable for the same
    /// type at the same place.
    fn anon_key(&mut self, ctx: &Ctx, ty: &str) -> String {
        let mut n = 1;
        loop {
            let key = if n == 1 {
                format!("{}#{}", ctx.module.join("/"), ctx.hint)
            } else {
                format!("{}#{}~{n}", ctx.module.join("/"), ctx.hint)
            };
            match self.anon.get(&key) {
                None => {
                    self.anon.insert(key.clone(), ty.to_owned());
                    return key;
                }
                Some(held) if held == ty => return key,
                Some(_) => n += 1,
            }
        }
    }

    fn note(&mut self, kind: &'static str, ctx: &Ctx, why: &str) {
        let def = ctx.def.clone().filter(|def| !def.is_empty());
        let field = ctx.field.clone().filter(|field| !field.is_empty());
        let seen = (
            kind,
            ctx.owner.clone(),
            why.to_owned(),
            def.clone(),
            field.clone(),
        );
        if !self.noted.insert(seen) {
            return;
        }
        self.notes.push(TypeNote {
            kind,
            owner: ctx.owner.clone(),
            def,
            field,
            op: ctx.op.clone().filter(|op| !op.is_empty()),
            why: why.to_owned(),
            loc: ctx.loc.clone(),
        });
    }

    fn opaque(&mut self, ctx: &Ctx, why: &str) -> R {
        self.note("opaque", ctx, why);
        JSON_R
    }

    pub fn lower(&mut self, t: &TypeRef, ctx: &Ctx) -> R {
        let inner = || Ctx {
            integer: false,
            named: None,
            ..ctx.clone()
        };
        match t {
            TypeRef::String { .. } => STRING,
            TypeRef::Number => {
                if ctx.integer {
                    I64
                } else {
                    F64
                }
            }
            TypeRef::Boolean => BOOL,
            TypeRef::Json => JSON_R,
            TypeRef::Date => TIMESTAMP,
            TypeRef::Array(of) => {
                let below = inner().hinted(format!("{}Item", ctx.hint));
                R::Vec(Box::new(self.lower(of, &below)))
            }
            TypeRef::Map(of) => {
                let below = inner().hinted(format!("{}Value", ctx.hint));
                R::Map(Box::new(self.lower(of, &below)))
            }
            TypeRef::Nullable(of) => match self.lower(of, ctx) {
                of @ R::Nullable(_) => of,
                of => R::Nullable(Box::new(of)),
            },
            TypeRef::Lit(_) => self.union(std::slice::from_ref(t), ctx),
            TypeRef::Union(of) => self.union(of, ctx),
            TypeRef::Intersection(_) => self.shapes(t, ctx),
            TypeRef::Ref(id) => self.reference(id, ctx),
            TypeRef::Tuple(_) => self.opaque(ctx, "tuple type"),
            TypeRef::Unsupported { what } => self.opaque(ctx, &format!("unsupported type {what}")),
            TypeRef::Null | TypeRef::Undefined | TypeRef::Never => {
                self.opaque(ctx, &format!("type {} has no value", t.k()))
            }
        }
    }

    fn reference(&mut self, id: &str, ctx: &Ctx) -> R {
        let defs = self.defs;
        let Some(def) = defs.get(id) else {
            return self.opaque(ctx, &format!("unresolved reference {id}"));
        };
        self.reached.insert(id.to_owned());
        if self.has(id) {
            return R::Item(id.to_owned());
        }
        let module = module_of(&def.loc.file);
        match &def.body {
            DefBody::Object {
                fields,
                index: Some(index),
            } if fields.is_empty() => {
                let below = Ctx {
                    hint: format!("{}Value", pascal(&def.name)),
                    module,
                    integer: false,
                    ..ctx.clone()
                };
                R::Map(Box::new(self.lower(index, &below)))
            }
            DefBody::Object { fields, index } => self.structure(
                id,
                &module,
                &pascal(&def.name),
                &def.name,
                fields,
                Some(def),
                index.is_some(),
            ),
            DefBody::Class { fields, .. } => {
                if !ctx.classes {
                    return self.opaque(ctx, &format!("class instance {}", def.name));
                }
                self.structure(
                    id,
                    &module,
                    &pascal(&def.name),
                    &def.name,
                    fields,
                    Some(def),
                    false,
                )
            }
            DefBody::Enum { members } => {
                if !members.iter().all(|value| matches!(value, Literal::Str(_))) {
                    return self.opaque(ctx, &format!("enum {} has numeric members", def.name));
                }
                let lits: Vec<TypeRef> = members.iter().cloned().map(TypeRef::Lit).collect();
                let named = Ctx {
                    module,
                    hint: pascal(&def.name),
                    owner: def.name.clone(),
                    def: Some(id.to_owned()),
                    named: Some(id.to_owned()),
                    loc: Some(def.loc.clone()),
                    ..Ctx::default()
                };
                self.union(&lits, &named)
            }
            DefBody::Alias(of) => {
                if self.building.contains(id) {
                    return self.opaque(ctx, &format!("alias {} refers to itself", def.name));
                }
                self.building.insert(id.to_owned());
                let next = Ctx {
                    module,
                    hint: pascal(&def.name),
                    owner: def.name.clone(),
                    def: Some(id.to_owned()),
                    named: Some(id.to_owned()),
                    loc: Some(def.loc.clone()),
                    classes: ctx.classes,
                    integer: ctx.integer,
                    ..Ctx::default()
                };
                let lowered = self.lower(of, &next);
                self.building.remove(id);
                lowered
            }
        }
    }

    fn join_integer(&self, def: &str, field: &str) -> Option<bool> {
        let join = self.joins?.get(def)?.get("fields")?.get(field)?;
        Some(join.get("integer").and_then(Json::as_bool) == Some(true))
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one call site per kind of struct; the arguments are the item's identity"
    )]
    fn structure(
        &mut self,
        key: &str,
        module: &[String],
        want: &str,
        origin: &str,
        fields: &[Rc<Field>],
        def: Option<&Def>,
        indexed: bool,
    ) -> R {
        if self.has(key) {
            return R::Item(key.to_owned());
        }
        let name = self.alloc(module, want);
        let at = self.insert(Item {
            key: key.to_owned(),
            module: module.to_vec(),
            name: name.clone(),
            loc: def.map(|def| def.loc.clone()),
            def: def.map(|def| def.id.clone()),
            origin: origin.to_owned(),
            body: ItemBody::Struct { fields: Vec::new() },
        });
        if indexed {
            let ctx = Ctx {
                module: module.to_vec(),
                hint: want.to_owned(),
                owner: origin.to_owned(),
                def: def.map(|def| def.id.clone()),
                loc: def.map(|def| def.loc.clone()),
                ..Ctx::default()
            };
            self.note(
                "widened",
                &ctx,
                "index signature: members beyond the declared ones are kept untyped",
            );
        }
        let mut used: HashSet<String> = HashSet::from(["extra".to_owned()]);
        let mut lowered: Vec<SField> = Vec::new();
        for field in fields {
            let source: Option<&str> = field
                .from
                .as_deref()
                .or(def.map(|def| def.id.as_str()))
                .filter(|source| !source.is_empty());
            let mut ctx = Ctx {
                module: module.to_vec(),
                hint: format!("{name}{}", pascal(&field.name)),
                owner: format!("{origin}.{}", field.name),
                field: Some(field.name.clone()),
                loc: Some(field.loc.clone()),
                def: source.map(str::to_owned),
                ..Ctx::default()
            };
            if self
                .internal
                .as_ref()
                .is_some_and(|rule| rule.test(&field.name))
            {
                self.note("excluded", &ctx, "internal by the naming rule in the settings");
                continue;
            }
            if field.ty.absent() {
                self.note("excluded", &ctx, "declared as never present");
                continue;
            }
            if let (Some(def), Some((drop_def, drop_field))) = (def, &self.mutation.drop_field)
                && *drop_def == def.id
                && *drop_field == field.name
            {
                continue;
            }
            let lookup = |id: &str| self.widen.get(&format!("{id}#{}", field.name)).copied();
            let widen = source
                .and_then(lookup)
                .or_else(|| def.and_then(|def| lookup(&def.id)))
                .unwrap_or_default();
            let integer = source
                .and_then(|source| self.join_integer(source, &field.name))
                .or_else(|| def.and_then(|def| self.join_integer(&def.id, &field.name)))
                .unwrap_or(false);
            let bare_type = match &field.ty {
                TypeRef::Nullable(of) => of.as_ref(),
                other => other,
            };
            if integer && *bare_type == TypeRef::Number {
                ctx.integer = true;
            }
            let wanted = snake(&field.name);
            let mut rust = wanted.clone();
            let mut n = 2;
            while used.contains(&rust) {
                rust = format!("{}_{n}", bare(&wanted));
                n += 1;
            }
            used.insert(rust.clone());
            let literal = match &field.ty {
                TypeRef::Lit(value) => Some(value),
                _ => None,
            };
            // A member the SDK fixes to one value stays required even where the
            // specification makes it optional: the value is what selects this
            // shape, as with an overload.
            let mut out = SField {
                wire: field.name.clone(),
                rust,
                ty: BOOL,
                optional: field.optional || (widen.optional && literal.is_none()),
                literal: None,
                flag: None,
                loc: Some(field.loc.clone()),
                def: source.map(str::to_owned),
            };
            if widen.opaque {
                out.ty = self.opaque(
                    &ctx,
                    "the SDK and the specification declare different types",
                );
            } else if let (Some(value), false) = (literal, widen.nullable) {
                if out.optional {
                    out.flag = Some(value.clone());
                } else {
                    out.literal = Some(value.clone());
                }
            } else {
                out.ty = self.lower(&field.ty, &ctx);
                if widen.nullable && !matches!(out.ty, R::Nullable(_)) {
                    out.ty = R::Nullable(Box::new(out.ty));
                }
            }
            lowered.push(out);
        }
        if let ItemBody::Struct { fields } = &mut self.items[at].body {
            *fields = lowered;
        }
        R::Item(key.to_owned())
    }

    /// An intersection, or a union of objects with nothing to tell them
    /// apart: one struct of all members.
    fn shapes(&mut self, t: &TypeRef, ctx: &Ctx) -> R {
        let defs = self.defs;
        let variants = match variants_of(t, defs, 0) {
            Some(variants) if !variants.is_empty() => variants,
            _ => return self.opaque(ctx, &format!("{} of types that are not all objects", t.k())),
        };
        let key = match &ctx.named {
            Some(named) => named.clone(),
            None => self.anon_key(ctx, &t.key()),
        };
        if self.has(&key) {
            return R::Item(key);
        }
        if variants.len() > 1 {
            self.note(
                "widened",
                ctx,
                &format!(
                    "{} alternative shapes are one struct with members optional unless every shape requires them; combinations are not checked",
                    variants.len()
                ),
            );
        }
        let def = ctx.named.as_deref().and_then(|named| defs.get(named));
        let fields = if variants.len() == 1 {
            variants[0].fields.clone()
        } else {
            merged_fields(&variants)
        };
        let indexed = variants.iter().any(|variant| variant.index.is_some());
        self.structure(&key, &ctx.module, &ctx.hint, &ctx.owner, &fields, def, indexed)
    }

    fn literals(&self, t: &TypeRef, depth: usize) -> Option<Vec<String>> {
        match t {
            TypeRef::Lit(Literal::Str(value)) => Some(vec![value.clone()]),
            TypeRef::Lit(_) => None,
            TypeRef::Union(of) => {
                let mut out = Vec::new();
                for member in of {
                    out.extend(self.literals(member, depth + 1)?);
                }
                Some(out)
            }
            TypeRef::Ref(id) if depth < 12 => match &self.defs.get(id)?.body {
                DefBody::Alias(of) => self.literals(of, depth + 1),
                _ => None,
            },
            _ => None,
        }
    }

    /// Flattens union members, looking through aliases of simple types.
    fn flatten(
        &self,
        m: &TypeRef,
        depth: usize,
        flat: &mut Vec<TypeRef>,
        seen: &mut HashSet<String>,
        nullable: &mut bool,
    ) {
        match m {
            TypeRef::Union(of) => {
                for member in of {
                    self.flatten(member, depth + 1, flat, seen, nullable);
                }
                return;
            }
            TypeRef::Nullable(of) => {
                *nullable = true;
                self.flatten(of, depth + 1, flat, seen, nullable);
                return;
            }
            TypeRef::Null => {
                *nullable = true;
                return;
            }
            TypeRef::Ref(id) if depth < 12 => {
                if let Some(DefBody::Alias(of)) = self.defs.get(id).map(|def| &def.body)
                    && matches!(
                        of.k(),
                        "union" | "lit" | "ref" | "string" | "number" | "boolean" | "nullable"
                    )
                {
                    self.flatten(of, depth + 1, flat, seen, nullable);
                    return;
                }
            }
            _ => {}
        }
        if seen.insert(m.key()) {
            flat.push(m.clone());
        }
    }

    fn strings_item(&mut self, strings: &[TypeRef], c: &Ctx) -> R {
        let lits: Vec<&str> = strings
            .iter()
            .filter_map(|m| match m {
                TypeRef::Lit(Literal::Str(value)) => Some(value.as_str()),
                _ => None,
            })
            .collect();
        let open = strings.iter().any(|m| matches!(m, TypeRef::String { .. }));
        if lits.is_empty() {
            return STRING;
        }
        let key = match &c.named {
            Some(named) => named.clone(),
            None => self.anon_key(c, &format!("strings:{}:{open}", lits.join("|"))),
        };
        if self.has(&key) {
            return R::Item(key);
        }
        let mut used: HashSet<String> = HashSet::from(["Unknown".to_owned()]);
        let mut values = Vec::new();
        for value in lits {
            if let (Some(named), Some((drop_def, drop_value))) =
                (&c.named, &self.mutation.drop_variant)
                && drop_def == named
                && drop_value == value
            {
                continue;
            }
            let wanted = pascal(value);
            let mut variant = wanted.clone();
            let mut n = 2;
            while used.contains(&variant) {
                variant = format!("{wanted}{n}");
                n += 1;
            }
            used.insert(variant.clone());
            values.push((value.to_owned(), variant));
        }
        let name = self.alloc(&c.module, &c.hint);
        self.insert(Item {
            key: key.clone(),
            module: c.module.clone(),
            name,
            loc: c.loc.clone(),
            def: c.named.clone(),
            origin: c.owner.clone(),
            body: ItemBody::Strings { values, open },
        });
        R::Item(key)
    }

    fn object_union(&mut self, objects: &[TypeRef], c: &Ctx) -> R {
        if let [only] = objects {
            return self.lower(only, c);
        }
        if objects.iter().any(|m| matches!(m, TypeRef::Map(_))) {
            return self.opaque(c, "union of a map with other objects");
        }
        let union = TypeRef::Union(objects.to_vec());
        let Some((tag, tag_values)) = self.discriminate(objects) else {
            return self.shapes(&union, c);
        };
        let key = match &c.named {
            Some(named) => named.clone(),
            None => self.anon_key(c, &union.key()),
        };
        if self.has(&key) {
            return R::Item(key);
        }
        let name = self.alloc(&c.module, &c.hint);
        let at = self.insert(Item {
            key: key.clone(),
            module: c.module.clone(),
            name: name.clone(),
            loc: c.loc.clone(),
            def: c.named.clone(),
            origin: c.owner.clone(),
            body: ItemBody::Tagged {
                tag,
                variants: Vec::new(),
            },
        });
        let mut used: HashSet<String> = HashSet::from(["Unknown".to_owned()]);
        let below = c.unnamed();
        let mut lowered = Vec::new();
        for (member, values) in objects.iter().zip(tag_values) {
            if let (Some(named), Some((drop_def, drop_value))) =
                (&c.named, &self.mutation.drop_variant)
                && drop_def == named
                && values.contains(drop_value)
            {
                continue;
            }
            let wanted = pascal(&values[0]);
            let mut variant = wanted.clone();
            let mut n = 2;
            while used.contains(&variant) {
                variant = format!("{wanted}{n}");
                n += 1;
            }
            used.insert(variant.clone());
            let ty = self.lower(member, &below.hinted(format!("{name}{variant}")));
            lowered.push(TaggedVariant {
                values,
                variant,
                ty,
            });
        }
        if let ItemBody::Tagged { variants, .. } = &mut self.items[at].body {
            *variants = lowered;
        }
        R::Item(key)
    }

    fn union(&mut self, members: &[TypeRef], ctx: &Ctx) -> R {
        let defs = self.defs;
        let mut flat = Vec::new();
        let mut seen = HashSet::new();
        let mut nullable = false;
        for member in members {
            self.flatten(member, 0, &mut flat, &mut seen, &mut nullable);
        }
        let wrap = |r: R| -> R {
            if nullable && !matches!(r, R::Nullable(_)) {
                R::Nullable(Box::new(r))
            } else {
                r
            }
        };
        if flat.is_empty() {
            return self.opaque(ctx, "union with no members");
        }

        let mut groups = Groups::default();
        for m in &flat {
            match m {
                TypeRef::String { .. } | TypeRef::Lit(Literal::Str(_)) => {
                    groups.strings.push(m.clone());
                }
                TypeRef::Number | TypeRef::Lit(Literal::Num(_)) => groups.numbers.push(m.clone()),
                TypeRef::Boolean | TypeRef::Lit(Literal::Bool(_)) => groups.bools.push(m.clone()),
                TypeRef::Array(_) => groups.arrays.push(m.clone()),
                TypeRef::Map(_) => groups.objects.push(m.clone()),
                TypeRef::Ref(_) | TypeRef::Intersection(_)
                    if variants_of(m, defs, 0).is_some() =>
                {
                    groups.objects.push(m.clone());
                }
                _ => {
                    let key = m.key();
                    let why = format!(
                        "union member {} has no single JSON shape",
                        take_utf16(&key, 80)
                    );
                    return wrap(self.opaque(ctx, &why));
                }
            }
        }
        let Groups {
            strings,
            numbers,
            bools,
            arrays,
            objects,
        } = groups;
        let kinds = [&strings, &numbers, &bools, &arrays, &objects]
            .iter()
            .filter(|group| !group.is_empty())
            .count();
        let inner = ctx.unnamed();

        if kinds == 1 {
            if !strings.is_empty() {
                return wrap(self.strings_item(&strings, ctx));
            }
            if !numbers.is_empty() {
                if numbers.iter().any(|m| matches!(m, TypeRef::Lit(_))) {
                    self.note(
                        "widened",
                        ctx,
                        "numeric literals are carried as a number, not enumerated",
                    );
                }
                return wrap(if ctx.integer { I64 } else { F64 });
            }
            if !bools.is_empty() {
                if let [TypeRef::Lit(_)] = bools.as_slice() {
                    self.note("widened", ctx, "a boolean literal is carried as a boolean");
                }
                return wrap(BOOL);
            }
            if let [only] = arrays.as_slice() {
                return wrap(self.lower(only, &inner));
            }
            if arrays.len() > 1 {
                return wrap(self.opaque(ctx, "union of several array types"));
            }
            return wrap(self.object_union(&objects, ctx));
        }
        if arrays.len() > 1 {
            return wrap(self.opaque(ctx, "union of several array types"));
        }
        let key = match &ctx.named {
            Some(named) => named.clone(),
            None => self.anon_key(ctx, &TypeRef::Union(flat.clone()).key()),
        };
        if self.has(&key) {
            return wrap(R::Item(key));
        }
        let name = self.alloc(&ctx.module, &ctx.hint);
        let at = self.insert(Item {
            key: key.clone(),
            module: ctx.module.clone(),
            name: name.clone(),
            loc: ctx.loc.clone(),
            def: ctx.named.clone(),
            origin: ctx.owner.clone(),
            body: ItemBody::Kinds {
                variants: Vec::new(),
            },
        });
        let mut lowered = Vec::new();
        if !strings.is_empty() {
            let ty = self.strings_item(&strings, &inner.hinted(format!("{name}Text")));
            lowered.push(KindVariant {
                kind: "string",
                variant: "Text",
                ty,
            });
        }
        if !numbers.is_empty() {
            lowered.push(KindVariant {
                kind: "number",
                variant: "Number",
                ty: F64,
            });
        }
        if !bools.is_empty() {
            lowered.push(KindVariant {
                kind: "bool",
                variant: "Bool",
                ty: BOOL,
            });
        }
        if let Some(first) = arrays.first() {
            let ty = self.lower(first, &inner.hinted(format!("{name}Items")));
            lowered.push(KindVariant {
                kind: "array",
                variant: "Items",
                ty,
            });
        }
        if !objects.is_empty() {
            let ty = self.object_union(&objects, &inner.hinted(format!("{name}Object")));
            lowered.push(KindVariant {
                kind: "object",
                variant: "Object",
                ty,
            });
        }
        if let ItemBody::Kinds { variants } = &mut self.items[at].body {
            *variants = lowered;
        }
        wrap(R::Item(key))
    }

    /// A member every object alternative declares with distinct string literals.
    fn discriminate(&self, objects: &[TypeRef]) -> Option<(String, Vec<Vec<String>>)> {
        let shapes: Vec<Vec<Variant>> = objects
            .iter()
            .map(|m| variants_of(m, self.defs, 0).unwrap_or_default())
            .collect();
        if shapes.iter().any(Vec::is_empty) {
            return None;
        }
        let names: Vec<&str> = shapes[0][0]
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect();
        let order = names
            .iter()
            .filter(|name| **name == "type")
            .chain(names.iter().filter(|name| **name != "type"));
        'tags: for tag in order {
            let mut values: Vec<Vec<String>> = Vec::new();
            let mut all: HashSet<String> = HashSet::new();
            for variants in &shapes {
                let mut mine: Vec<String> = Vec::new();
                for variant in variants {
                    let field = variant.fields.iter().find(|field| field.name == *tag);
                    let lits = field
                        .filter(|field| !field.optional)
                        .and_then(|field| self.literals(&field.ty, 0))
                        .filter(|lits| !lits.is_empty());
                    let Some(lits) = lits else {
                        continue 'tags;
                    };
                    for value in lits {
                        if !mine.contains(&value) {
                            mine.push(value);
                        }
                    }
                }
                if mine.iter().any(|value| all.contains(value)) {
                    continue 'tags;
                }
                all.extend(mine.iter().cloned());
                values.push(mine);
            }
            return Some(((*tag).to_owned(), values));
        }
        None
    }

    /// Box the references that would make an item contain itself.
    pub fn finish(&mut self) {
        let mut keys: Vec<String> = self.items.iter().map(|item| item.key.clone()).collect();
        keys.sort_by(|a, b| cmp_utf16(a, b));
        let mut state: HashMap<String, u8> = HashMap::new();
        for key in keys {
            if !state.contains_key(&key) {
                self.visit(&key, &mut state);
            }
        }
    }

    fn visit(&mut self, key: &str, state: &mut HashMap<String, u8>) {
        let Some(at) = self.index.get(key).copied() else {
            return;
        };
        state.insert(key.to_owned(), 1);
        let count = match &self.items[at].body {
            ItemBody::Struct { fields } => fields.len(),
            ItemBody::Tagged { variants, .. } => variants.len(),
            ItemBody::Kinds { variants } => variants.len(),
            ItemBody::Strings { .. } => 0,
        };
        for n in 0..count {
            let ty = match &self.items[at].body {
                ItemBody::Struct { fields } => fields[n].ty.clone(),
                ItemBody::Tagged { variants, .. } => variants[n].ty.clone(),
                ItemBody::Kinds { variants } => variants[n].ty.clone(),
                ItemBody::Strings { .. } => continue,
            };
            let fixed = self.fix(ty, state);
            match &mut self.items[at].body {
                ItemBody::Struct { fields } => fields[n].ty = fixed,
                ItemBody::Tagged { variants, .. } => variants[n].ty = fixed,
                ItemBody::Kinds { variants } => variants[n].ty = fixed,
                ItemBody::Strings { .. } => {}
            }
        }
        state.insert(key.to_owned(), 2);
    }

    fn through(&mut self, r: &R, state: &mut HashMap<String, u8>) {
        match r {
            R::Item(key) => {
                if !state.contains_key(key) {
                    self.visit(key, state);
                }
            }
            R::Prim(_) => {}
            R::Vec(of) | R::Map(of) | R::Nullable(of) | R::Box(of) => self.through(of, state),
        }
    }

    fn fix(&mut self, r: R, state: &mut HashMap<String, u8>) -> R {
        match r {
            R::Nullable(of) => R::Nullable(Box::new(self.fix(*of, state))),
            R::Item(key) => match state.get(&key) {
                Some(1) => R::Box(Box::new(R::Item(key))),
                Some(_) => R::Item(key),
                None => {
                    self.visit(&key, state);
                    R::Item(key)
                }
            },
            R::Vec(of) => {
                self.through(&of, state);
                R::Vec(of)
            }
            R::Map(of) => {
                self.through(&of, state);
                R::Map(of)
            }
            other => other,
        }
    }

    /// The Rust path of a type.
    pub fn path(&self, r: &R) -> String {
        match r {
            R::Prim(rust) => (*rust).to_owned(),
            R::Item(key) => match self.item(key) {
                Some(item) => {
                    let mut parts = item.module.clone();
                    parts.push(item.name.clone());
                    format!("crate::types::{}", parts.join("::"))
                }
                None => "Json".to_owned(),
            },
            R::Vec(of) => format!("Vec<{}>", self.path(of)),
            R::Map(of) => format!("Map<{}>", self.path(of)),
            R::Nullable(of) => format!("Nullable<{}>", self.path(of)),
            R::Box(of) => format!("Box<{}>", self.path(of)),
        }
    }

    /// The key of the struct an input type lowers to, looking through null
    /// and boxing.
    pub fn struct_of(&self, r: &R) -> Option<&Item> {
        match r {
            R::Nullable(of) | R::Box(of) => self.struct_of(of),
            R::Item(key) => self
                .item(key)
                .filter(|item| matches!(item.body, ItemBody::Struct { .. })),
            _ => None,
        }
    }

    /// Keeps only the members of a struct that pass the test.
    pub fn retain_fields(&mut self, key: &str, keep: impl Fn(&SField) -> bool) {
        if let Some(at) = self.index.get(key).copied()
            && let ItemBody::Struct { fields } = &mut self.items[at].body
        {
            fields.retain(|field| keep(field));
        }
    }
}
