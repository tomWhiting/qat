//! Providers own discovery. A view receives labels only, never skill paths.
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
    reason = "up to 256 skills or 128 models within 128 KiB"
)]
pub struct Choices {
    rows: Vec<Choice>,
    policies: Vec<(String, String)>,
    bytes: usize,
}

#[expect(
    clippy::disallowed_types,
    reason = "one bounded listing and its wire representation"
)]
impl Choices {
    pub fn models(raw: &str) -> Result<Self, String> {
        use crate::json::Json;
        let data = harness_wire::object(raw)?;
        let rows = data
            .get("models")
            .filter(|v| v.raw().starts_with(b"["))
            .ok_or("missing provider model list")?;
        let mut out = Self::default();
        for row in rows.children().take(128) {
            let item = row.value;
            let id = if item.get("value").is_some() {
                item.text("value")
            } else {
                item.text("id")
            };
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
        if let Some(policies) = data
            .get("permissions")
            .filter(|v| v.raw().starts_with(b"["))
        {
            for item in policies.children().take(32).map(|v| v.value) {
                if item.raw().starts_with(b"\"") {
                    out.permission(&crate::json::decode(item), "");
                } else {
                    out.permission(&item.text("id"), &item.text("description"));
                }
            }
        }
        if out.rows.is_empty() {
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

    pub fn permission(&mut self, id: &str, description: &str) {
        if self.policies.len() < 32 && identifier(id) && !self.permits(id) {
            let label: String = description
                .chars()
                .take(128)
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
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
        let description: String = description
            .chars()
            .take(128)
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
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
        for (id, description) in &self.policies {
            let _ = writeln!(out, "permission\t{id}\t{description}");
        }
    }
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
