//! Optional fields appended to a timed view. A missing field means unknown.
use super::*;

#[derive(Clone, Default)]
#[expect(clippy::disallowed_types, reason = "eight short host labels per slot")]
pub(super) struct Settings {
    pub effort: String,
    pub permission: String,
    pub sandbox: String,
    pub profile: String,
    pub next_model: String,
    pub next_effort: String,
    pub next_permission: String,
    pub resolved: String,
}
impl Settings {
    pub fn read<'a>(mut fields: impl Iterator<Item = &'a str>) -> Self {
        let mut next = || wire::token(fields.next().unwrap_or_default()).into();
        Self {
            effort: next(),
            permission: next(),
            sandbox: next(),
            profile: next(),
            next_model: next(),
            next_effort: next(),
            next_permission: next(),
            resolved: next(),
        }
    }
}
#[expect(clippy::disallowed_types, reason = "one visible header field")]
impl Meta {
    pub fn setting_label(&self, field: &str) -> String {
        let s = &self.settings;
        let (current, next) = match field {
            "effort" => (&s.effort, &s.next_effort),
            "permissions" => (&s.permission, &s.next_permission),
            _ => (&self.model, &s.next_model),
        };
        let mut text = if field == "model" && !s.resolved.is_empty() {
            s.resolved.clone()
        } else if current.is_empty() {
            field.into()
        } else {
            current.clone()
        };
        if !next.is_empty() && next != current {
            text.push_str(" → ");
            text.push_str(next);
        }
        text
    }
}
