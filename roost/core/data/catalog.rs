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
}

#[derive(Default, Clone)]
#[expect(
    clippy::disallowed_types,
    reason = "up to 256 skills or 128 models within 128 KiB"
)]
pub struct Choices {
    rows: Vec<Choice>,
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
            out.push(Kind::Model, id, String::new(), &about);
        }
        if out.rows.is_empty() {
            return Err("provider returned no selectable models".into());
        }
        Ok(out)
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
            });
        }
    }
    pub fn emit(&self, tag: &str, out: &mut String) {
        for c in &self.rows {
            let _ = writeln!(out, "{tag}\t{}\t{}", c.id, c.description);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
