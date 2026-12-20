//! Checks the assertion keywords found in this pinned set of schemas.
//! Validation is explicit for incoming data so new server fields survive.
use crate::{Json, Number};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};
mod patterns;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// JSON Pointer in the supplied value. No request values are copied into errors.
    pub pointer: String,
    pub rule: &'static str,
}
type Check = Result<(), Violation>;
fn bad(rule: &'static str) -> Check {
    Err(Violation {
        pointer: String::new(),
        rule,
    })
}
fn at(result: Check, key: &str) -> Check {
    result.map_err(|mut e| {
        e.pointer
            .insert_str(0, &key.replace('~', "~0").replace('/', "~1"));
        e.pointer.insert(0, '/');
        e
    })
}
static SCHEMAS: LazyLock<BTreeMap<String, Json>> = LazyLock::new(|| {
    let Json::Object(entries) = Json::parse(include_bytes!("rules.json")).expect("generated JSON")
    else {
        unreachable!()
    };
    entries.into_iter().collect()
});

pub(crate) fn validate(schema: &str, value: &Json) -> Check {
    structure(value, 0)?;
    check(&SCHEMAS[schema], value)
}
fn structure(v: &Json, depth: usize) -> Check {
    if depth > crate::rt::MAX_DEPTH {
        return bad("nesting limit");
    }
    match v {
        Json::Object(entries) => {
            let mut seen = BTreeSet::new();
            for (key, value) in entries {
                if !seen.insert(key) {
                    return at(bad("duplicate key"), key);
                }
                at(structure(value, depth + 1), key)?;
            }
        }
        Json::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                if let Err(e) = structure(item, depth + 1) {
                    return at(Err(e), &i.to_string());
                }
            }
        }
        _ => {}
    }
    Ok(())
}
fn items<'a>(s: &'a Json, key: &str) -> &'a [Json] {
    s.get(key).and_then(Json::as_array).unwrap_or_default()
}
fn bound(s: &Json, key: &str) -> Option<u64> {
    s.get(key).map(|v| {
        let Json::Number(n) = v else { unreachable!() };
        n.as_u64().expect("nonnegative integer bound")
    })
}
fn count(s: &Json, n: usize, min: &'static str, max: &'static str) -> Check {
    if bound(s, min).is_some_and(|m| (n as u64) < m) {
        return bad(min);
    }
    if bound(s, max).is_some_and(|m| n as u64 > m) {
        return bad(max);
    }
    Ok(())
}
// Bounds in these schemas are small nonnegative integers. Compare decimal
// digits directly so e.g. 2.00000000000000000001 is greater than two.
struct Decimal {
    negative: bool,
    digits: String,
    point: i64,
}
impl Decimal {
    fn new(n: &Number) -> Self {
        let text = n.as_str();
        let mantissa = text.trim_start_matches('-');
        let (mantissa, exp) = mantissa
            .split_once(['e', 'E'])
            .map_or((mantissa, 0i64), |(m, e)| {
                (
                    m,
                    e.parse().unwrap_or(if e.starts_with('-') {
                        i64::MIN
                    } else {
                        i64::MAX
                    }),
                )
            });
        let raw = mantissa.replace('.', "");
        let trimmed = raw.trim_start_matches('0');
        let point = (mantissa.find('.').unwrap_or(mantissa.len()) as i64
            - (raw.len() - trimmed.len()) as i64)
            .saturating_add(exp);
        Self {
            negative: text.starts_with('-'),
            digits: trimmed.trim_end_matches('0').to_owned(),
            point,
        }
    }
    fn compare(&self, bound: u64) -> Ordering {
        if self.digits.is_empty() {
            return 0.cmp(&bound);
        }
        if self.negative {
            return Ordering::Less;
        }
        if bound == 0 {
            return Ordering::Greater;
        }
        let right = bound.to_string();
        self.point
            .cmp(&(right.len() as i64))
            .then_with(|| self.digits.as_str().cmp(right.trim_end_matches('0')))
    }
}
fn matches_type(ty: &str, v: &Json) -> bool {
    match (ty, v) {
        ("integer", Json::Number(n)) => {
            let d = Decimal::new(n);
            d.digits.is_empty() || d.point >= d.digits.len() as i64
        }
        _ => ty == v.kind(),
    }
}
fn check(s: &Json, v: &Json) -> Check {
    if s.as_bool() == Some(false) {
        return bad("false schema");
    }
    if let Some(r) = s.get("$ref") {
        let id = r
            .as_str()
            .unwrap()
            .strip_prefix("#/components/schemas/")
            .unwrap();
        check(&SCHEMAS[id], v)?;
    }
    if let Some(t) = s.get("type") {
        let variants = t.as_array().unwrap_or(std::slice::from_ref(t));
        if !variants
            .iter()
            .any(|k| matches_type(k.as_str().unwrap(), v))
        {
            return bad("type");
        }
    }
    if s.get("const").is_some_and(|c| c != v) {
        return bad("const");
    }
    if s.get("enum").is_some() && !items(s, "enum").contains(v) {
        return bad("enum");
    }
    for branch in items(s, "allOf") {
        check(branch, v)?;
    }
    for key in ["anyOf", "oneOf"] {
        if s.get(key).is_none() {
            continue;
        }
        let mut matched = false;
        let mut best = None;
        for branch in items(s, key) {
            match check(branch, v) {
                Ok(()) if matched => return bad("oneOf"),
                Ok(()) => {
                    matched = true;
                    if key == "anyOf" {
                        break;
                    }
                }
                Err(e) => {
                    if best
                        .as_ref()
                        .is_none_or(|b: &Violation| e.pointer.len() > b.pointer.len())
                    {
                        best = Some(e);
                    }
                }
            }
        }
        if !matched {
            if let Some(e) = best
                && !e.pointer.is_empty()
            {
                return Err(e);
            }
            return bad(key);
        }
    }
    if let Some(neg) = s.get("not")
        && check(neg, v).is_ok()
    {
        return bad("not");
    }
    if let Some(condition) = s.get("if") {
        let key = if check(condition, v).is_ok() {
            "then"
        } else {
            "else"
        };
        if let Some(branch) = s.get(key) {
            check(branch, v)?;
        }
    }
    match v {
        Json::Object(entries) => {
            if bound(s, "maxProperties").is_some_and(|m| entries.len() as u64 > m) {
                return bad("maxProperties");
            }
            for k in items(s, "required") {
                let k = k.as_str().unwrap();
                if v.get(k).is_none() {
                    return at(bad("required"), k);
                }
            }
            for (k, child) in entries {
                if let Some(d) = s.get("dependentSchemas").and_then(|p| p.get(k)) {
                    check(d, v)?;
                }
                if let Some(p) = s.get("propertyNames") {
                    at(check(p, &Json::String(k.clone())), k)?;
                }
                if let Some(p) = s.get("properties").and_then(|p| p.get(k)) {
                    at(check(p, child), k)?;
                } else if let Some(extra) = s.get("additionalProperties") {
                    if extra.as_bool() == Some(false) {
                        return at(bad("additionalProperties"), k);
                    }
                    at(check(extra, child), k)?;
                }
            }
        }
        Json::Array(values) => {
            count(s, values.len(), "minItems", "maxItems")?;
            if let Some(p) = s.get("items") {
                for (i, item) in values.iter().enumerate() {
                    if let Err(e) = check(p, item) {
                        return at(Err(e), &i.to_string());
                    }
                }
            }
            if let Some(p) = s.get("contains")
                && !values.iter().any(|item| check(p, item).is_ok())
            {
                return bad("contains");
            }
            // The only unique arrays in this snapshot are string enums with maxItems=2.
            if s.get("uniqueItems").and_then(Json::as_bool) == Some(true)
                && values
                    .iter()
                    .enumerate()
                    .any(|(i, x)| values[..i].contains(x))
            {
                return bad("uniqueItems");
            }
        }
        Json::String(text) => {
            if s.get("minLength").is_some() || s.get("maxLength").is_some() {
                count(s, text.chars().count(), "minLength", "maxLength")?;
            }
            if let Some(p) = s.get("pattern")
                && !patterns::matches(p.as_str().unwrap(), text)
            {
                return bad("pattern");
            }
        }
        Json::Number(n) => {
            if let Some(min) = bound(s, "minimum")
                && Decimal::new(n).compare(min).is_lt()
            {
                return bad("minimum");
            }
            if let Some(max) = bound(s, "maximum")
                && Decimal::new(n).compare(max).is_gt()
            {
                return bad("maximum");
            }
            if let Some(min) = bound(s, "exclusiveMinimum")
                && !Decimal::new(n).compare(min).is_gt()
            {
                return bad("exclusiveMinimum");
            }
        }
        _ => {}
    }
    Ok(())
}
