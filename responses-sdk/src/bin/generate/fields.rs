//! Lower a field's admissible wire values to Rust. A named model stays
//! usable wherever the field references it, even through unions.
use super::*;

#[derive(Default, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Alternatives {
    values: BTreeSet<String>,
    elements: Option<Box<Self>>,
}
impl Alternatives {
    fn add(&mut self, o: &Json, schemas: &Map<'_>, named: bool, stack: &mut BTreeSet<String>) {
        if o.get("$ref").is_some() {
            let id = name(o);
            self.values
                .insert(format!("crate::Record<types::{}>", rust(id)));
            if stack.insert(id.into()) {
                self.add(schemas[id], schemas, true, stack);
                stack.remove(id);
            }
            return;
        }
        if let Some(t) = o.get("type") {
            let choices = t.as_array().unwrap_or(std::slice::from_ref(t));
            for choice in choices {
                let args: &[&str] = match choice.as_str().unwrap() {
                    "string" => &["String", "&str"],
                    "integer" => &["i32", "i64", "u32", "u64", "i128"],
                    "number" => &["i32", "i64", "u32", "u64", "i128", "crate::Number"],
                    "boolean" => &["bool"],
                    "null" => &["crate::Null"],
                    "object" if named => &[],
                    "object" => &["crate::Object"],
                    "array" => {
                        let item = self.elements.get_or_insert_with(Default::default);
                        if let Some(child) = o.get("items") {
                            item.add(child, schemas, false, stack);
                        } else {
                            item.values.insert("crate::Json".into());
                        }
                        &[]
                    }
                    unknown => panic!("unmapped type {unknown}"),
                };
                self.values.extend(args.iter().map(|v| String::from(*v)));
            }
            return;
        }
        for keyword in ["anyOf", "oneOf", "allOf"] {
            if o.get(keyword).is_some() {
                for child in array(o, keyword) {
                    self.add(child, schemas, false, stack);
                }
                return;
            }
        }
        assert!(
            obj(o).iter().all(|(k, _)| k == "description"),
            "unknown field schema {o:?}"
        );
        self.values.insert("crate::Json".into());
    }
}

#[derive(Default)]
pub(super) struct Fields {
    groups: BTreeMap<Alternatives, String>,
    pub code: String,
}
impl Fields {
    pub fn parameter(&mut self, o: &Json, schemas: &Map<'_>, label: String) -> String {
        let mut kinds = Alternatives::default();
        kinds.add(o, schemas, false, &mut BTreeSet::new());
        let key = self.group(kinds, label);
        format!("impl crate::Fits<super::fields::{key}>")
    }
    fn group(&mut self, kinds: Alternatives, label: String) -> String {
        if let Some(key) = self.groups.get(&kinds) {
            return key.clone();
        }
        assert!(!kinds.values.is_empty() || kinds.elements.is_some());
        // A shared primitive should read as such in signatures. Do not name
        // a boolean after whichever API property happened to appear first.
        let mut label = label;
        if kinds.elements.is_none() && !kinds.values.iter().any(|v| v.starts_with("crate::Record"))
        {
            let mut primitive = String::new();
            for (ty, name) in [
                ("crate::Null", "Nullable"),
                ("bool", "Boolean"),
                ("String", "Text"),
                ("crate::Number", "Decimal"),
                ("crate::Object", "Object"),
                ("crate::Json", "AnyJson"),
            ] {
                if kinds.values.contains(ty) {
                    primitive.push_str(name);
                }
            }
            if kinds.values.contains("i32") && !kinds.values.contains("crate::Number") {
                primitive.push_str("Integer");
            }
            label = primitive;
        }
        self.groups.insert(kinds.clone(), label.clone());
        writeln!(self.code, "pub enum {label} {{}}").unwrap();
        for ty in kinds.values {
            writeln!(self.code, "impl crate::Fits<{label}> for {ty} {{}}").unwrap();
        }
        if let Some(child) = kinds.elements {
            let child = self.group(*child, format!("{label}Element"));
            writeln!(
                self.code,
                "impl<T:crate::Fits<{child}>> crate::Fits<{label}> for Vec<T> {{}}"
            )
            .unwrap();
        }
        label
    }
}
