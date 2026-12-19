//! Compare emitted assertions and accepted Rust argument types with the
//! pinned inputs. This module does not call the generator.
use super::*;
use std::collections::BTreeMap;
type Set = BTreeSet<String>;

/// Inspect projected assertions including sibling keywords on references.
fn assertions(raw: &Json, rule: &Json) {
    let Some(entries) = raw.as_object() else {
        assert_eq!(raw, rule);
        return;
    };
    for (key, _) in rule.as_object().unwrap() {
        assert!(raw.get(key).is_some(), "invented constraint {key}");
    }
    for (key, expected) in entries {
        if matches!(
            key.as_str(),
            "title"
                | "description"
                | "example"
                | "examples"
                | "default"
                | "format"
                | "discriminator"
                | "readOnly"
                | "deprecated"
        ) || key.starts_with("x-")
        {
            continue;
        }
        let actual = rule
            .get(key)
            .unwrap_or_else(|| panic!("missing assertion {key}"));
        match key.as_str() {
            "properties" | "dependentSchemas" => {
                assert_eq!(
                    expected.as_object().unwrap().len(),
                    actual.as_object().unwrap().len()
                );
                for (k, v) in expected.as_object().unwrap() {
                    assertions(v, actual.get(k).unwrap());
                }
            }
            "anyOf" | "allOf" | "oneOf" => {
                let a = expected.as_array().unwrap();
                let b = actual.as_array().unwrap();
                assert_eq!(a.len(), b.len());
                for (x, y) in a.iter().zip(b) {
                    assertions(x, y);
                }
            }
            _ if expected.as_object().is_some() => assertions(expected, actual),
            _ => assert_eq!(expected, actual, "wrong value for {key}"),
        }
    }
}
pub(super) fn lookup<'a>(schema: &'a Json, all: &'a Json, k: &str) -> Option<&'a Json> {
    if let Some(field) = schema.get("properties").and_then(|p| p.get(k)) {
        return Some(field);
    }
    if let Some(branches) = schema.get("allOf") {
        for parent in branches.as_array().unwrap().iter().rev() {
            if let Some(field) = lookup(parent, all, k) {
                return Some(field);
            }
        }
    }
    let id = schema.get("$ref")?.as_str()?.rsplit('/').next()?;
    lookup(all.get(id)?, all, k)
}
type Graph<'a> = BTreeMap<&'a str, Names<'a>>;
fn rust(graph: &Graph<'_>, label: &str, prefix: &str, types: &mut Set) {
    for ty in &graph[label] {
        if let Some(group) = ty.strip_prefix("[]") {
            rust(graph, group, &format!("{prefix}[]"), types);
        } else {
            types.insert(format!("{prefix}{ty}"));
        }
    }
}
fn reference(
    o: &Json,
    all: &Json,
    named: bool,
    prefix: &str,
    names: &BTreeMap<&str, &str>,
    types: &mut Set,
) {
    if let Some(r) = o.get("$ref") {
        let id = r.as_str().unwrap().rsplit('/').next().unwrap();
        if types.insert(format!("{prefix}crate::Record<types::{}>", names[id])) {
            reference(all.get(id).unwrap(), all, true, prefix, names, types);
        }
    } else if let Some(t) = o.get("type") {
        for t in t.as_array().unwrap_or(std::slice::from_ref(t)) {
            let kinds: &[&str] = match t.as_str().unwrap() {
                "number" => &["crate::Number", "i32", "u32", "i64", "u64", "i128"],
                "integer" => &["i32", "u32", "i64", "u64", "i128"],
                "string" => &["&str", "String"],
                "boolean" => &["bool"],
                "null" => &["crate::Null"],
                "object" if named => &[],
                "object" => &["crate::Object"],
                "array" => {
                    if let Some(element) = o.get("items") {
                        reference(element, all, false, &format!("{prefix}[]"), names, types);
                    } else {
                        types.insert(format!("{prefix}[]crate::Json"));
                    }
                    &[]
                }
                _ => panic!("unknown kind"),
            };
            for kind in kinds {
                types.insert(format!("{prefix}{kind}"));
            }
        }
    } else if let Some(branches) = o.get("oneOf").or(o.get("anyOf")).or(o.get("allOf")) {
        for branch in branches.as_array().unwrap() {
            reference(branch, all, false, prefix, names, types);
        }
    } else {
        assert!(
            o.as_object().unwrap().is_empty(),
            "expected unconstrained schema {o:?}"
        );
        types.insert(format!("{prefix}crate::Json"));
    }
}
pub(super) fn verify(doc: &Json, src: &str, details: bool) {
    let rules = Json::parse(include_bytes!("../../rules.json")).unwrap();
    let all = doc.get("components").unwrap().get("schemas").unwrap();
    let mut names = BTreeMap::new();
    let mut groups = Graph::new();
    let mut arrays = BTreeMap::new();
    for line in src.lines() {
        if let Some(record) = line.strip_prefix("record!(") {
            let id = record.split('"').nth(1).unwrap();
            names.insert(id, record.split(',').next().unwrap());
        } else if let Some(decl) = line.strip_prefix("impl crate::Fits<") {
            let (group, ty) = decl
                .strip_suffix(" {}")
                .unwrap()
                .split_once("> for ")
                .unwrap();
            groups.entry(group).or_default().insert(ty);
        } else if let Some(decl) = line.strip_prefix("impl<T:crate::Fits<") {
            let (child, parent) = decl
                .strip_suffix("> for Vec<T> {}")
                .unwrap()
                .split_once(">> crate::Fits<")
                .unwrap();
            arrays.insert(parent, format!("[]{child}"));
        }
    }
    for (key, value) in &arrays {
        groups.entry(key).or_default().insert(value);
    }
    let mut expected = names.len();
    for (path, row) in doc.get("paths").unwrap().as_object().unwrap() {
        if !path.starts_with("/responses") {
            continue;
        }
        for (verb, operation) in row.as_object().unwrap() {
            let id = operation.get("operationId").unwrap().as_str().unwrap();
            for p in operation
                .get("parameters")
                .and_then(Json::as_array)
                .unwrap_or_default()
            {
                let param = p.get("name").unwrap().as_str().unwrap();
                assertions(
                    p.get("schema").unwrap(),
                    rules.get(&format!("{id}/{param}")).unwrap(),
                );
                expected += 1;
            }
            if verb == "delete" {
                let delete = if id.starts_with("beta_") {
                    "BetaDeleteResult"
                } else {
                    "DeleteResult"
                };
                let source = ["responses", "200", "content", "application/json", "schema"]
                    .iter()
                    .fold(operation, |v, k| v.get(k).unwrap());
                assertions(source, rules.get(delete).unwrap());
            }
        }
    }
    assert_eq!(expected, rules.as_object().unwrap().len());
    let mut count = 0;
    let mut raw = 0;
    for line in src.lines().filter(|s| s.starts_with("record!(")) {
        let id = line.split('"').nth(1).unwrap();
        let schema = rules.get(id).unwrap();
        if let Some(original) = all.get(id) {
            assertions(original, schema);
        }
        for field in line.split_once(']').unwrap().1.split(", ").skip(1) {
            let key = field.split('"').nth(1).unwrap();
            let rule = lookup(schema, &rules, key).unwrap();
            let label = field
                .split_once("super::fields::")
                .unwrap()
                .1
                .split('>')
                .next()
                .unwrap();
            let mut got = Set::new();
            rust(&groups, label, "", &mut got);
            let mut wanted = Set::new();
            reference(rule, &rules, false, "", &names, &mut wanted);
            assert_eq!(got, wanted, "setter {id}.{key}");
            if got.iter().any(|ty| ty.ends_with("crate::Json")) {
                raw += 1;
                if details {
                    println!("open value in source\t#/components/schemas/{id}\t{key}");
                }
            }
            count += 1;
        }
    }
    println!(
        "{expected} schema and parameter rules, {count} setter signatures, {raw} explicitly open values or list element types"
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[should_panic(expected = "missing assertion minimum")]
    fn dropping_a_nested_constraint_is_detected() {
        let a = Json::parse(br#"{"items":{"type":"integer","minimum":1}}"#).unwrap();
        let b = Json::parse(br#"{"items":{"type":"integer"}}"#).unwrap();
        assertions(&a, &b);
    }
}
