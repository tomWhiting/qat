//! Providers own discovery. A view receives labels only, never skill paths.
use crate::json::Json;
use harness_wire::Value;
use std::fmt::Write as _;

pub const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

#[derive(Clone, Copy)]
pub enum Kind {
    Skill,
    Model,
}

#[expect(clippy::disallowed_types, reason = "one provider listing per request")]
pub type Listing = std::sync::mpsc::SyncSender<Result<Choices, String>>;

#[derive(Clone)]
#[expect(
    clippy::disallowed_types,
    reason = "128-byte ID, 4 KiB provider path and short description"
)]
pub struct Choice {
    pub id: String,
    pub path: String,
    description: String,
    efforts: String,
    pub default_effort: String,
}

#[derive(Default, Clone)]
#[expect(
    clippy::disallowed_types,
    reason = "up to 256 skills or 128 models plus 256 informational rows within 128 KiB"
)]
pub struct Choices {
    rows: Vec<Choice>,
    policies: Vec<(String, String)>,
    // Informational rows are never returned by find() or permits().
    notes: Vec<(&'static str, String, String)>,
    bytes: usize,
}

#[expect(
    clippy::disallowed_types,
    reason = "one bounded listing and its wire representation"
)]
impl Choices {
    pub fn skills(raw: &str) -> Result<Self, String> {
        let data = harness_wire::object(raw)?;
        let rows = data
            .get("commands")
            .or_else(|| data.get("skills"))
            .filter(|v| v.raw().starts_with(b"["))
            .ok_or("missing provider commands")?;
        let mut out = Self::default();
        // A restriction wins over a duplicate enabled name. Do not let an
        // oversized label or exhausted display budget turn a refusal into a grant.
        let blocked = restrictions(rows, |item| item.text("name"))?;
        for item in rows.children().take(512).map(|r| r.value) {
            let id = if item.raw().starts_with(b"\"") {
                crate::json::decode(item)
            } else {
                item.text("name")
            };
            if choice_id(&id) && !blocked.contains_key(&id) {
                out.push(
                    Kind::Skill,
                    id,
                    String::new(),
                    &detail(item, &item.text("description")),
                );
            }
        }
        for (name, why) in blocked {
            out.note("unavailable-skill", name, &why);
        }
        for (key, tag, field) in [
            ("agents", "agent", "description"),
            ("servers", "server", "status"),
            ("plugins", "plugin", "description"),
        ] {
            let Some(list) = data.get(key).filter(|v| v.raw().starts_with(b"[")) else {
                continue;
            };
            for item in list.children().take(128).map(|r| r.value) {
                let name = item.text("name");
                if tag == "agent"
                    && let Some(why) = restriction(item)
                {
                    out.note("unavailable-agent", name, &detail(item, &why));
                } else {
                    out.note(tag, name, &detail(item, &item.text(field)));
                }
            }
        }
        Ok(out)
    }

    fn note(&mut self, tag: &'static str, id: String, about: &str) {
        if self.notes.len() >= 256
            || id.is_empty()
            || id.len() > 128
            || id.chars().any(char::is_control)
            || self.notes.iter().any(|(t, n, _)| *t == tag && *n == id)
        {
            return;
        }
        let about = label(about);
        let size = id.len() + about.len();
        if self.bytes + size <= 128 * 1024 {
            self.bytes += size;
            self.notes.push((tag, id, about));
        }
    }

    pub fn models(raw: &str) -> Result<Self, String> {
        let data = harness_wire::object(raw)?;
        let rows = data
            .get("models")
            .filter(|v| v.raw().starts_with(b"["))
            .ok_or("missing provider model list")?;
        let mut out = Self::default();
        let model_id = |item: Value<'_>| {
            if item.get("value").is_some() {
                item.text("value")
            } else {
                item.text("id")
            }
        };
        let blocked = restrictions(rows, model_id)?;
        for row in rows.children().take(128) {
            let item = row.value;
            let id = model_id(item);
            if !choice_id(&id) || blocked.contains_key(&id) {
                continue;
            }
            let mut about = item.text("displayName");
            let detail = item.text("description");
            if !detail.is_empty() {
                if !about.is_empty() {
                    about.push_str(" · ");
                }
                about.push_str(&detail);
            }
            let levels = item
                .get("supportedEffortLevels")
                .filter(|v| v.raw().starts_with(b"["));
            out.model(
                id,
                &about,
                levels
                    .into_iter()
                    .flat_map(|list| list.children())
                    .take(16)
                    .map(|x| crate::json::decode(x.value)),
                item.text("defaultEffortLevel"),
            );
        }
        if let Some(denied) = data
            .get("unavailable")
            .filter(|v| v.raw().starts_with(b"["))
        {
            for (i, child) in denied.children().enumerate() {
                if i >= 512 {
                    return Err("too many provider restrictions".into());
                }
                let row = child.value;
                let id = row.text("id");
                if row.text("setting") == "permission" && identifier(&id) {
                    out.refuse(&id, &row.text("reason"))?;
                }
            }
        }
        if let Some(policies) = data
            .get("permissions")
            .filter(|v| v.raw().starts_with(b"["))
        {
            for (i, child) in policies.children().enumerate() {
                if i >= 32 {
                    return Err("too many provider permissions".into());
                }
                let item = child.value;
                if item.raw().starts_with(b"\"") {
                    out.permission(&crate::json::decode(item), "");
                } else if let Some(why) = restriction(item) {
                    out.refuse(&item.text("id"), &why)?;
                } else {
                    out.permission(&item.text("id"), &item.text("description"));
                }
            }
        }
        for (id, why) in blocked {
            out.note("unavailable-model", id, &why);
        }
        if out.rows.is_empty() && out.policies.is_empty() && out.notes.is_empty() {
            return Err("provider returned no selectable models".into());
        }
        Ok(out)
    }
    pub fn model(
        &mut self,
        id: String,
        description: &str,
        levels: impl Iterator<Item = String>,
        default: String,
    ) {
        let index = self.rows.len();
        self.push(Kind::Model, id, String::new(), description);
        let Some(model) = self.rows.get_mut(index) else {
            return;
        };
        for level in levels.take(16) {
            if !identifier(&level) || level == "default" || model.supports(&level) {
                continue;
            }
            let additional = level.len() + usize::from(!model.efforts.is_empty());
            if model.efforts.len() + additional > 512 || self.bytes + additional > 128 * 1024 {
                break;
            }
            self.bytes += additional;
            if !model.efforts.is_empty() {
                model.efforts.push(',');
            }
            model.efforts.push_str(&level);
        }
        if model.supports(&default) && self.bytes + default.len() <= 128 * 1024 {
            self.bytes += default.len();
            model.default_effort = default;
        }
    }

    fn denied(&self, id: &str) -> bool {
        self.notes
            .iter()
            .any(|(tag, key, _)| *tag == "unavailable-permission" && key == id)
    }
    fn refuse(&mut self, id: &str, why: &str) -> Result<(), String> {
        if identifier(id) && !self.denied(id) {
            if self.notes.len() >= 32 {
                return Err("too many unavailable permissions".into());
            }
            self.policies.retain(|(key, _)| key != id);
            self.note(
                "unavailable-permission",
                id.into(),
                if why.is_empty() {
                    "Not available in this session"
                } else {
                    why
                },
            );
            if !self.denied(id) {
                return Err("permission listing exceeds budget".into());
            }
        }
        Ok(())
    }
    pub fn permission(&mut self, id: &str, description: &str) {
        if self.policies.len() < 32 && identifier(id) && !self.permits(id) && !self.denied(id) {
            let label = label(description);
            let added = id.len() + label.len();
            if self.bytes + added <= 128 * 1024 {
                self.bytes += added;
                self.policies.push((id.into(), label));
            }
        }
    }
    pub fn permits(&self, id: &str) -> bool {
        self.policies.iter().any(|(key, _)| key == id)
    }
    pub fn append_policies(&mut self, other: Self) {
        for (id, description) in other.policies {
            self.permission(&id, &description);
        }
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    pub fn find(&self, id: &str) -> Option<&Choice> {
        self.rows.iter().find(|c| c.id == id)
    }
    pub fn push(&mut self, kind: Kind, id: String, path: String, description: &str) {
        let limit = match kind {
            Kind::Skill => 256,
            Kind::Model => 128,
        };
        if self.rows.len() >= limit
            || id.is_empty()
            || id.len() > 128
            || id.chars().any(|c| c.is_control() || c.is_whitespace())
            || path.len() > 4096
            || path.chars().any(char::is_control)
            || self.find(&id).is_some()
        {
            return;
        }
        let description = label(description);
        let bytes = id.len() + path.len() + description.len();
        if self.bytes + bytes <= 128 * 1024 {
            self.bytes += bytes;
            self.rows.push(Choice {
                id,
                path,
                description,
                efforts: String::new(),
                default_effort: String::new(),
            });
        }
    }
    pub fn emit(&self, tag: &str, out: &mut String) {
        for c in &self.rows {
            let _ = writeln!(out, "{tag}\t{}\t{}", c.id, c.description);
            if !c.efforts.is_empty() {
                let _ = writeln!(out, "effort\t{}\t{}\t{}", c.id, c.efforts, c.default_effort);
            }
        }
        for (kind, id, detail) in &self.notes {
            let _ = writeln!(out, "{kind}\t{id}\t{detail}");
        }
        for (id, description) in &self.policies {
            let _ = writeln!(out, "permission\t{id}\t{description}");
        }
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "up to 512 short identifiers with one bounded restriction label each"
)]
fn restrictions(
    rows: Value<'_>,
    key: impl Fn(Value<'_>) -> String,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let mut denied = std::collections::BTreeMap::new();
    for (index, row) in rows.children().enumerate() {
        if index >= 512 {
            return Err("too many provider choices".into());
        }
        if let Some(why) = restriction(row.value) {
            let name = key(row.value);
            if choice_id(&name) {
                denied
                    .entry(name)
                    .or_insert_with(|| label(&detail(row.value, &why)));
            }
        }
    }
    Ok(denied)
}

fn choice_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with('/')
        && !s.chars().any(|c| c.is_control() || c.is_whitespace())
}

#[expect(
    clippy::disallowed_types,
    reason = "one label of at most 128 characters"
)]
fn label(text: &str) -> String {
    text.chars()
        .take(128)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

#[expect(
    clippy::disallowed_types,
    reason = "only short origin labels and a bounded description"
)]
fn detail(item: Value<'_>, text: &str) -> String {
    let mut out = String::new();
    for key in ["source", "location", "kind"] {
        let value = item.text(key);
        if !value.is_empty()
            && value.len() <= 64
            && out.len() + value.len() <= 72
            && !value.contains(['/', '\\'])
            && !value.chars().any(char::is_control)
        {
            if !out.is_empty() {
                out.push_str(" · ");
            }
            out.push_str(&value);
        }
    }
    if !text.is_empty() {
        if !out.is_empty() {
            out.push_str(" · ");
        }
        out.push_str(&label(text));
    }
    out
}

#[expect(
    clippy::disallowed_types,
    reason = "one provider reason or a fixed fallback"
)]
fn restriction(item: Value<'_>) -> Option<String> {
    let fallback = if item
        .get("interactiveOnly")
        .is_some_and(|v| v.raw() != b"false")
    {
        "Interactive terminal only"
    } else if item.get("enabled").is_some_and(|v| v.raw() != b"true") {
        "Not enabled by this provider"
    } else {
        return None;
    };
    let reason = item.text("reason");
    Some(if reason.is_empty() {
        fallback.into()
    } else {
        reason
    })
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
impl Choice {
    pub fn supports(&self, effort: &str) -> bool {
        !effort.is_empty() && self.efforts.split(',').any(|v| v == effort)
    }
    pub fn has_effort(&self) -> bool {
        !self.efforts.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "bounded fixture and emitted catalogue"
    )]
    fn restrictions_cannot_be_overridden_by_duplicate_choices() {
        let data = concat!(
            r#"{"commands":["refused",{"name":"refused","enabled":false,"reason":"not installed","location":"config","source":"user"},"#,
            r#"{"name":"only-here","interactiveOnly":true},{"name":"unsafe","enabled":"yes"},"#,
            r#"{"name":"ok","kind":"command","source":"plugin","description":"Foo\npermission\tforged","path":"/private"}],"#,
            r#""models":[{"id":"fast"},{"value":"off","enabled":false},{"value":"off"}],"#,
            r#""permissions":["allow","block",{"id":"disabled","enabled":false}],"#,
            r#""unavailable":[{"setting":"permission","id":"block","reason":"requires opt-in"}]}"#
        );
        let skills = Choices::skills(data).unwrap();
        let mut models = Choices::models(data).unwrap();
        let mut policies = Choices::default();
        policies.permission("block", "second list");
        models.append_policies(policies);
        assert!(skills.find("ok").is_some() && models.find("fast").is_some());
        for name in ["refused", "only-here", "unsafe"] {
            assert!(skills.find(name).is_none());
        }
        assert!(models.find("off").is_none());
        assert!(models.permits("allow") && !models.permits("block") && !models.permits("disabled"));
        let mut out = String::new();
        skills.emit("skill", &mut out);
        models.emit("model", &mut out);
        assert!(out.contains("unavailable-skill\trefused\tuser · config · not installed"));
        assert!(out.contains("unavailable-permission\tblock\trequires opt-in"));
        assert!(out.contains("skill\tok\tplugin · command · Foo permission forged"));
        assert!(!out.contains("/private"));
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "bounded fixture exceeding one list by a row"
    )]
    fn a_restriction_beyond_the_row_budget_fails_closed() {
        let mut data = String::from(r#"{"commands":["#);
        data.push_str(&r#""same","#.repeat(512));
        data.push_str(r#"{"name":"same","enabled":false}]}"#);
        assert!(Choices::skills(&data).is_err());
    }

    #[test]
    #[expect(clippy::disallowed_types, reason = "one small wire projection")]
    fn model_efforts_and_permissions_are_scoped_and_bounded() {
        let catalogue = Choices::models(concat!(r#"{"models":["#,
          r#"{"value":"alpha","supportedEffortLevels":["low","max","low","bad,level","default"],"defaultEffortLevel":"max"},"#,
          r#"{"id":"beta","supportedEffortLevels":["low"],"defaultEffortLevel":"max"}],"#,
          r#""permissions":["acceptEdits",{"id":"plan","description":"Read only"},"bad mode"]}"#)).unwrap();
        let mut wire = String::new();
        catalogue.emit("model", &mut wire);
        assert!(wire.contains("effort\talpha\tlow,max\tmax\n"));
        assert!(wire.contains("effort\tbeta\tlow\t\n"));
        assert!(!catalogue.find("beta").unwrap().supports("max"));
        assert!(catalogue.permits("acceptEdits") && !catalogue.permits("bad mode"));
        assert!(wire.contains("permission\tplan\tRead only\n"));
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_methods,
        reason = "bounded fixture IDs and one captured listing"
    )]
    fn labels_are_bounded_and_paths_stay_private() {
        let mut skills = Choices::default();
        for id in ["bad name", "bad\tname", "", "ok", "ok"] {
            skills.push(Kind::Skill, id.into(), "/private".into(), "a\nb\t");
        }
        let mut out = String::new();
        skills.emit("skill", &mut out);
        assert_eq!(out, "skill\tok\ta b \n");
        assert_eq!(skills.find("ok").unwrap().path, "/private");
        for n in 0..300 {
            skills.push(Kind::Skill, n.to_string(), "x".repeat(4096), "test");
        }
        assert_eq!(skills.rows.len(), 32);
    }
}
