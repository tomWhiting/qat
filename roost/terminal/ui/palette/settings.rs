//! A provider advertises the choices. A view never invents an effort or policy.
use super::*;

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "optional settings for one slot and levels for up to 128 models"
)]
pub(super) struct Options {
    pub model: String,
    pub current: settings::Settings,
    pub levels: BTreeMap<String, (String, String)>,
    pub combined: bool,
    pub can_set_effort: bool,
    pub can_set_permission: bool,
    pub target: String,
}

#[expect(
    clippy::disallowed_macros,
    reason = "bounded choice labels and model identifiers"
)]
impl Palette {
    pub(super) fn capture(&mut self, v: &View) {
        let meta = &v.meta[v.slot - 1];
        let cap = |s| v.provider.split_whitespace().skip(1).any(|word| word == s);
        let current = meta.settings.clone();
        let model = if current.next_model.is_empty() {
            meta.model.clone()
        } else {
            current.next_model.clone()
        };
        self.options = Options {
            current,
            model,
            can_set_effort: cap("effort"),
            can_set_permission: cap("permissions"),
            target: format!(
                "{} #{} · {}",
                v.provider.split_whitespace().next().unwrap_or(""),
                v.slot,
                meta.recipient(&v.default_agent)
            ),
            ..Options::default()
        };
    }
    pub(super) fn settings_catalog(&mut self, topic: &str, data: &str) -> bool {
        let mut policy_count = 0;
        let mut unavailable = 0;
        for line in data.lines() {
            let mut row = line.split('\t');
            let (Some(kind), Some(id), Some(detail)) = (row.next(), row.next(), row.next()) else {
                continue;
            };
            if !token(id) || detail.chars().any(char::is_control) || detail.len() > 512 {
                continue;
            }
            if kind == "effort" && self.options.can_set_effort && self.options.levels.len() < 128 {
                let default = row.next().unwrap_or_default();
                if detail.split(',').all(token) && (default.is_empty() || token(default)) {
                    self.options
                        .levels
                        .insert(id.into(), (detail.into(), default.into()));
                }
            }
            if kind == "unavailable-permission" && topic == "permissions" && unavailable < 32 {
                self.add(
                    id.into(),
                    detail,
                    &format!("approval unavailable {detail}"),
                    Unavailable,
                );
                unavailable += 1;
            }
            if kind == "permission"
                && topic == "permissions"
                && self.options.can_set_permission
                && policy_count < 32
            {
                self.add(id.into(), detail, "approval mode", Permission);
                policy_count += 1;
            }
        }
        match topic {
            "permissions" => {
                if policy_count == 0 && unavailable == 0 {
                    self.add(
                        "No mode changes offered for this session".into(),
                        "",
                        "",
                        Info,
                    );
                }
                self.empty = "No matches".into();
                self.filter();
                true
            }
            "effort" => {
                let model = self.options.model.clone();
                if !self.efforts(&model, false) {
                    self.empty = "No effort choices reported for this model".into();
                    self.filter();
                }
                true
            }
            _ => false,
        }
    }
    pub(super) fn permission_summary(&mut self) {
        let s = &self.options.current;
        let mut summary = format!(
            "{} · {}",
            self.options.target,
            if s.permission.is_empty() {
                "mode unknown"
            } else {
                &s.permission
            }
        );
        if !s.next_permission.is_empty() && s.next_permission != s.permission {
            summary.push_str(" → ");
            summary.push_str(&s.next_permission);
        }
        let sandbox = s.sandbox.clone();
        let profile = s.profile.clone();
        self.add(summary, "Current", "", Info);
        if !sandbox.is_empty() {
            self.add(format!("Sandbox · {sandbox}"), "Access", "", Info);
        }
        if !profile.is_empty() {
            self.add(format!("Profile · {profile}"), "Access", "", Info);
        }
    }
    pub(super) fn efforts(&mut self, model: &str, combined: bool) -> bool {
        let Some((levels, default)) = self.options.levels.get(model).cloned() else {
            return false;
        };
        self.options.model = model.into();
        self.options.combined = combined;
        self.entries.clear();
        self.editor = Draft::default();
        self.heading = "Reasoning effort";
        self.empty = "No matches".into();
        let default_label = if default.is_empty() {
            "Model default".into()
        } else {
            format!("Model default · {default}")
        };
        self.add("default".into(), &default_label, "reset", Effort);
        for level in levels.split(',').take(16) {
            let s = &self.options.current;
            let hint = if !combined && level == s.next_effort {
                "Next turn"
            } else if !combined && level == s.effort {
                "Current"
            } else {
                model
            };
            self.add(level.into(), hint, "", Effort);
        }
        self.filter();
        true
    }
}
fn token(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && !s.chars().any(|c| c.is_control() || c.is_whitespace())
}
