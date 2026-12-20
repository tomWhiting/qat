//! The Rust text of lowered items, and the module tree items are written to.

use std::collections::BTreeMap;

use crate::facts::Literal;
use crate::lower::{Item, ItemBody, RustTypes, SField};
use crate::text::{bare, cmp_utf16, rs};

/// The Rust expression for a literal as a JSON value.
pub fn literal_json(value: &Literal) -> String {
    match value {
        Literal::Str(text) => format!("api::text({})", rs(text)),
        Literal::Bool(value) => format!("Json::Bool({value})"),
        Literal::Num(text) => format!("api::number({})", rs(text)),
    }
}

fn type_of(types: &RustTypes<'_>, field: &SField) -> String {
    if field.flag.is_some() {
        "bool".to_owned()
    } else if field.optional {
        format!("Option<{}>", types.path(&field.ty))
    } else {
        types.path(&field.ty)
    }
}

fn render_struct(types: &RustTypes<'_>, item: &Item, fields: &[SField], lines: &mut Vec<String>) {
    let name = &item.name;
    let stored: Vec<&SField> = fields.iter().filter(|f| f.literal.is_none()).collect();
    lines.push(format!("pub struct {name} {{"));
    for f in &stored {
        lines.push(format!("    pub {}: {},", f.rust, type_of(types, f)));
    }
    lines.push("    /// Members no declaration names, kept as given.".to_owned());
    lines.push("    pub extra: Map<Json>,".to_owned());
    lines.push("}".to_owned());
    lines.push(String::new());

    let required: Vec<String> = stored
        .iter()
        .filter(|f| !f.optional && f.flag.is_none())
        .map(|f| format!("{}: {}", f.rust, type_of(types, f)))
        .collect();
    lines.push(format!("impl {name} {{"));
    lines.push("    /// Required members only; the rest start absent.".to_owned());
    lines.push(format!(
        "    pub fn new({}) -> {name} {{",
        required.join(", ")
    ));
    let mut start: Vec<String> = stored
        .iter()
        .map(|f| {
            if f.flag.is_some() {
                format!("{}: false", f.rust)
            } else if f.optional {
                format!("{}: None", f.rust)
            } else {
                f.rust.clone()
            }
        })
        .collect();
    start.push("extra: Vec::new()".to_owned());
    lines.push(format!("        {name} {{ {} }}", start.join(", ")));
    lines.push("    }".to_owned());
    lines.push("}".to_owned());
    lines.push(String::new());

    lines.push(format!("impl Encode for {name} {{"));
    lines.push("    fn encode(&self) -> Json {".to_owned());
    lines.push("        let mut m: Map<Json> = Vec::new();".to_owned());
    for f in fields {
        if let Some(literal) = &f.literal {
            lines.push(format!(
                "        m.push(({}.to_owned(), {}));",
                rs(&f.wire),
                literal_json(literal)
            ));
        } else if let Some(flag) = &f.flag {
            lines.push(format!(
                "        if self.{} {{ m.push(({}.to_owned(), {})); }}",
                f.rust,
                rs(&f.wire),
                literal_json(flag)
            ));
        } else {
            lines.push(format!(
                "        api::{}(&mut m, {}, &self.{});",
                if f.optional { "put_opt" } else { "put" },
                rs(&f.wire),
                f.rust
            ));
        }
    }
    lines.push("        m.extend(self.extra.iter().cloned());".to_owned());
    lines.push("        Json::Object(m)".to_owned());
    lines.push("    }".to_owned());
    lines.push("}".to_owned());
    lines.push(String::new());

    lines.push(format!("impl Decode for {name} {{"));
    lines.push("    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {".to_owned());
    lines.push("        let members = api::object(value, cx)?;".to_owned());
    for (i, f) in fields.iter().enumerate() {
        lines.push(if f.literal.is_some() || f.flag.is_some() {
            format!("        let mut f{i} = false;")
        } else {
            format!("        let mut f{i} = None;")
        });
    }
    lines.push("        let mut extra = Vec::new();".to_owned());
    lines.push("        for (key, value) in members {".to_owned());
    lines.push("            match key.as_str() {".to_owned());
    for (i, f) in fields.iter().enumerate() {
        match f.literal.as_ref().or(f.flag.as_ref()) {
            Some(literal) => lines.push(format!(
                "                {} => {{ api::literal(cx, key, value, &{})?; f{i} = true; }}",
                rs(&f.wire),
                literal_json(literal)
            )),
            None => lines.push(format!(
                "                {} => f{i} = Some(api::member(cx, key, value)?),",
                rs(&f.wire)
            )),
        }
    }
    lines.push("                _ => api::unknown(cx, key, value, &mut extra),".to_owned());
    lines.push("            }".to_owned());
    lines.push("        }".to_owned());
    for (i, f) in fields.iter().enumerate() {
        if f.literal.is_some() {
            lines.push(format!(
                "        if !f{i} {{ return Err(cx.missing({})); }}",
                rs(&f.wire)
            ));
        }
    }
    let mut init: Vec<String> = Vec::new();
    for (i, f) in fields.iter().enumerate() {
        if f.literal.is_some() {
            continue;
        }
        init.push(if f.flag.is_some() || f.optional {
            format!("{}: f{i}", f.rust)
        } else {
            format!("{}: api::require(cx, {}, f{i})?", f.rust, rs(&f.wire))
        });
    }
    init.push("extra".to_owned());
    lines.push(format!("        Ok({name} {{ {} }})", init.join(", ")));
    lines.push("    }".to_owned());
    lines.push("}".to_owned());
}

const DECODE: &str = "    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {";

/// The declaration of an item with its codecs.
pub fn render(types: &RustTypes<'_>, item: &Item) -> String {
    let place = match &item.loc {
        Some(loc) => format!(" (`{}:{}`)", loc.file, loc.line),
        None => String::new(),
    };
    let head = format!(
        "/// `{}`{place}\n#[derive(Debug, Clone, PartialEq)]\n",
        item.origin.replace('`', "'")
    );
    let name = &item.name;
    let mut lines: Vec<String> = Vec::new();
    let push = |lines: &mut Vec<String>, fixed: &[&str]| {
        lines.extend(fixed.iter().map(|line| (*line).to_owned()));
    };
    match &item.body {
        ItemBody::Struct { fields } => {
            let mut body = Vec::new();
            render_struct(types, item, fields, &mut body);
            body[0] = format!("{head}{}", body[0]);
            lines = body;
        }
        ItemBody::Strings { values, open } => {
            lines.push(format!("{head}pub enum {name} {{"));
            for (_, variant) in values {
                lines.push(format!("    {variant},"));
            }
            lines.push(format!(
                "    /// A value the declaration does not list{}.",
                if *open { ", which it allows" } else { "" }
            ));
            push(&mut lines, &["    Unknown(String),", "}", ""]);
            lines.push(format!("impl {name} {{"));
            push(
                &mut lines,
                &["    pub fn as_str(&self) -> &str {", "        match self {"],
            );
            for (value, variant) in values {
                lines.push(format!("            Self::{variant} => {},", rs(value)));
            }
            push(
                &mut lines,
                &[
                    "            Self::Unknown(value) => value,",
                    "        }",
                    "    }",
                    "}",
                    "",
                ],
            );
            lines.push(format!("impl Encode for {name} {{"));
            push(
                &mut lines,
                &[
                    "    fn encode(&self) -> Json {",
                    "        Json::String(self.as_str().to_owned())",
                    "    }",
                    "}",
                    "",
                ],
            );
            lines.push(format!("impl Decode for {name} {{"));
            push(
                &mut lines,
                &[
                    DECODE,
                    "        let Json::String(text) = value else { return Err(cx.error(\"string\", value)); };",
                    "        Ok(match text.as_str() {",
                ],
            );
            for (value, variant) in values {
                lines.push(format!("            {} => Self::{variant},", rs(value)));
            }
            lines.push(
                if *open {
                    "            _ => Self::Unknown(text.clone()),"
                } else {
                    "            _ => { cx.note(NoteKind::UnknownVariant, text); Self::Unknown(text.clone()) }"
                }
                .to_owned(),
            );
            push(&mut lines, &["        })", "    }", "}"]);
        }
        ItemBody::Tagged { tag, variants } => {
            lines.push(format!("{head}pub enum {name} {{"));
            for v in variants {
                lines.push(format!("    {}({}),", v.variant, types.path(&v.ty)));
            }
            lines.push(format!(
                "    /// An object whose `{tag}` the declaration does not list, kept as given."
            ));
            push(&mut lines, &["    Unknown(Json),", "}", ""]);
            lines.push(format!("impl Encode for {name} {{"));
            push(
                &mut lines,
                &["    fn encode(&self) -> Json {", "        match self {"],
            );
            for v in variants {
                lines.push(format!(
                    "            Self::{}(value) => value.encode(),",
                    v.variant
                ));
            }
            push(
                &mut lines,
                &[
                    "            Self::Unknown(value) => value.clone(),",
                    "        }",
                    "    }",
                    "}",
                    "",
                ],
            );
            lines.push(format!("impl Decode for {name} {{"));
            lines.push(DECODE.to_owned());
            lines.push(format!("        match api::tag(value, {}) {{", rs(tag)));
            for v in variants {
                let arms: Vec<String> = v
                    .values
                    .iter()
                    .map(|value| format!("Some({})", rs(value)))
                    .collect();
                lines.push(format!(
                    "            {} => Ok(Self::{}(Decode::decode(value, cx)?)),",
                    arms.join(" | "),
                    v.variant
                ));
            }
            push(
                &mut lines,
                &[
                    "            other => { cx.note(NoteKind::UnknownVariant, other.unwrap_or(\"\")); Ok(Self::Unknown(value.clone())) }",
                    "        }",
                    "    }",
                    "}",
                ],
            );
        }
        ItemBody::Kinds { variants } => {
            lines.push(format!("{head}pub enum {name} {{"));
            for v in variants {
                lines.push(format!("    {}({}),", v.variant, types.path(&v.ty)));
            }
            push(
                &mut lines,
                &[
                    "    /// A JSON value of a kind the declaration does not allow, kept as given.",
                    "    Other(Json),",
                    "}",
                    "",
                ],
            );
            lines.push(format!("impl Encode for {name} {{"));
            push(
                &mut lines,
                &["    fn encode(&self) -> Json {", "        match self {"],
            );
            for v in variants {
                lines.push(format!(
                    "            Self::{}(value) => value.encode(),",
                    v.variant
                ));
            }
            push(
                &mut lines,
                &[
                    "            Self::Other(value) => value.clone(),",
                    "        }",
                    "    }",
                    "}",
                    "",
                ],
            );
            lines.push(format!("impl Decode for {name} {{"));
            push(&mut lines, &[DECODE, "        match value {"]);
            for v in variants {
                let arm = match v.kind {
                    "string" => "Json::String(_)",
                    "number" => "Json::Number(_)",
                    "bool" => "Json::Bool(_)",
                    "array" => "Json::Array(_)",
                    _ => "Json::Object(_)",
                };
                lines.push(format!(
                    "            {arm} => Ok(Self::{}(Decode::decode(value, cx)?)),",
                    v.variant
                ));
            }
            push(
                &mut lines,
                &[
                    "            other => { cx.note(NoteKind::UnknownVariant, other.kind()); Ok(Self::Other(other.clone())) }",
                    "        }",
                    "    }",
                    "}",
                ],
            );
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// A named piece of text placed in a module.
pub struct Entry {
    pub module: Vec<String>,
    pub name: String,
    pub text: String,
}

#[derive(Default)]
struct Node {
    items: Vec<(String, String)>,
    children: Vec<(String, Node)>,
}

fn write_node(
    node: &mut Node,
    path: &str,
    is_root: bool,
    header: &str,
    files: &mut BTreeMap<String, String>,
) {
    node.children.sort_by(|a, b| cmp_utf16(&a.0, &b.0));
    node.items.sort_by(|a, b| cmp_utf16(&a.0, &b.0));
    let mut parts: Vec<&str> = vec![header];
    let mods: Vec<String> = node
        .children
        .iter()
        .map(|(name, _)| format!("pub mod {name};"))
        .collect();
    parts.extend(mods.iter().map(String::as_str));
    if !node.children.is_empty() {
        parts.push("");
    }
    parts.extend(node.items.iter().map(|(_, text)| text.as_str()));
    let mut body = parts.join("\n");
    if !body.ends_with('\n') {
        body.push('\n');
    }
    let file = if !node.children.is_empty() || is_root {
        format!("{path}/mod.rs")
    } else {
        format!("{path}.rs")
    };
    files.insert(file, body);
    for (name, child) in &mut node.children {
        write_node(
            child,
            &format!("{path}/{}", bare(name)),
            false,
            header,
            files,
        );
    }
}

/// Write items grouped by module path as a tree of Rust files under `root`.
pub fn module_tree(
    root: &str,
    header: &str,
    entries: Vec<Entry>,
    files: &mut BTreeMap<String, String>,
) {
    let mut top = Node::default();
    for entry in entries {
        let mut node = &mut top;
        for part in &entry.module {
            let at = match node.children.iter().position(|(name, _)| name == part) {
                Some(at) => at,
                None => {
                    node.children.push((part.clone(), Node::default()));
                    node.children.len() - 1
                }
            };
            node = &mut node.children[at].1;
        }
        node.items.push((entry.name, entry.text));
    }
    write_node(&mut top, root, true, header, files);
}
