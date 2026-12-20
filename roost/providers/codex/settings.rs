//! Thread defaults affect subsequent turns. Never send a sandbox or profile
//! override to implement an approval policy change.
use super::{Choices, Json, Room, Value, model_field, quote};
use crate::wire;
use std::fmt::Write as _;

#[expect(
    clippy::disallowed_types,
    reason = "one bounded discovery result or error"
)]
pub(super) fn policies(v: Value<'_>) -> Result<Choices, String> {
    let requirements = v
        .get("result")
        .and_then(|r| r.get("requirements"))
        .ok_or("approval requirements unavailable")?;
    let allowed = if requirements.raw() == b"null" {
        None
    } else {
        let list = requirements
            .get("allowedApprovalPolicies")
            .ok_or("unknown approval requirements")?;
        match list.raw()[0] {
            b'[' => Some(list),
            b'n' => None,
            _ => return Err("invalid approval requirements".into()),
        }
    };
    let mut out = Choices::default();
    for (id, description) in [
        (
            "untrusted",
            "Ask before untrusted commands. Keep the current sandbox.",
        ),
        ("on-request", "Codex can ask to run outside the sandbox."),
        (
            "never",
            "Never ask for escalation. Commands blocked by the sandbox fail.",
        ),
    ] {
        if allowed.is_none_or(|list| list.children().any(|item| item.value.equals_str(id))) {
            out.permission(id, description);
        }
    }
    Ok(out)
}

#[expect(
    clippy::disallowed_types,
    reason = "one model ID and one approval policy"
)]
pub(super) fn start(room: &Room) -> String {
    let mut fields = model_field(room);
    if let Some(policy) = &room.next_permission {
        let _ = write!(fields, r#","approvalPolicy":{}"#, quote(policy));
    }
    fields
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "at most two bounded settings for one native request"
)]
pub(super) fn update(setting: &str, value: &str) -> Result<String, String> {
    Ok(match setting {
        "permission" => format!(r#"{{"approvalPolicy":{}}}"#, quote(value)),
        "effort" => format!(r#"{{"effort":{}}}"#, quote(value)),
        "model" => match value.split_once(' ') {
            Some((id, effort)) => {
                format!(r#"{{"model":{},"effort":{}}}"#, quote(id), quote(effort))
            }
            None => format!(r#"{{"model":{}}}"#, quote(value)),
        },
        _ => return Err("unsupported Codex setting".into()),
    })
}

fn apply(room: &mut Room, data: Value<'_>, sandbox: &str, effort: &str) {
    if let Some(v) = data.get("model") {
        room.model = wire::token(&crate::json::decode(v)).into();
    }
    if let Some(v) = data.get(effort) {
        room.effort = wire::label(&crate::json::decode(v));
    }
    if let Some(v) = data.get("approvalPolicy") {
        room.permission = if v.get("granular").is_some() {
            "granular".into()
        } else {
            wire::label(&crate::json::decode(v))
        };
    }
    if let Some(v) = data.get(sandbox) {
        room.sandbox = wire::label(&v.text("type"));
    }
    if let Some(v) = data.get("activePermissionProfile") {
        room.profile = wire::label(&v.text("id"));
    }
}

pub(super) fn opened(room: &mut Room, result: Value<'_>) {
    apply(room, result, "sandbox", "reasoningEffort");
}

pub(super) fn updated(room: &mut Room, data: Value<'_>) {
    apply(room, data, "sandboxPolicy", "effort");
    room.settings_revision += 1;
    if data.get("model").is_some() && room.selected.as_ref() == Some(&room.model) {
        room.selected = None;
    }
    if room.selected.is_none()
        && data.get("effort").is_some()
        && room.next_effort.as_ref() == Some(&room.effort)
    {
        room.next_effort = None;
    }
    if data.get("approvalPolicy").is_some()
        && room.next_permission.as_ref() == Some(&room.permission)
    {
        room.next_permission = None;
    }
}
