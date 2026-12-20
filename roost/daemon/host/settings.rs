//! The catalogue belongs to a slot. Keep staged choices distinct from the last
//! report, and never hold the host lock while a provider applies a change.
use super::*;
use crate::json::{Json, quote};

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "a single slot of bounded labels"
)]
pub(super) fn snapshot(key: &str, room: &Room) -> String {
    format!(
        r#"{{"provider":{},"thread":{},"model":{},"resolved":{},"effort":{},"permission":{},"sandbox":{},"profile":{},"nextModel":{},"nextEffort":{},"nextPermission":{}}}"#,
        quote(key),
        quote(&room.thread),
        quote(&room.model),
        quote(&room.resolved),
        quote(&room.effort),
        quote(&room.permission),
        quote(&room.sandbox),
        quote(&room.profile),
        quote(room.selected.as_deref().unwrap_or("")),
        quote(room.next_effort.as_deref().unwrap_or("")),
        quote(room.next_permission.as_deref().unwrap_or(""))
    )
}

fn has(caps: &str, key: &str) -> bool {
    caps.split_whitespace().any(|s| s == key)
}

/// A typed command may arrive before any picker has opened. Request only
/// model metadata here, leaving skill discovery and policy changes explicit.
#[expect(
    clippy::disallowed_types,
    reason = "one bounded provider listing with a deadline"
)]
pub(super) fn discover(shared: &Shared, n: usize, op: &str) -> Result<(), String> {
    if op == "permission" {
        return Ok(());
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let slot = n.checked_sub(1).ok_or("expected a conversation slot")?;
    let (version, thread) = {
        let mut host = shared.lock().unwrap();
        if let Some(err) = &host.offline {
            return Err(err.clone());
        }
        if host.stopping.is_some() {
            return Err("host shutting down".into());
        }
        let Host {
            provider, rooms, ..
        } = &mut *host;
        let room = rooms.get_mut(slot).ok_or("no such slot")?;
        let caps = provider.capabilities();
        if !room.models.is_empty()
            || !has(caps, "models")
            || (op == "effort" && !has(caps, "effort"))
        {
            return Ok(());
        }
        room.catalog_request += 1;
        provider.discover(room, slot, Kind::Model, tx)?;
        (room.catalog_request, room.thread.clone())
    };
    let models = rx
        .recv_timeout(TIMEOUT)
        .map_err(|_| "models unavailable")??;
    let mut host = shared.lock().unwrap();
    let room = &mut host.rooms[slot];
    if room.catalog_request != version || room.thread != thread {
        return Err("model discovery superseded · refresh /model".into());
    }
    room.models = models;
    Ok(())
}

#[expect(
    clippy::disallowed_types,
    reason = "one model-specific short identifier or an error"
)]
fn level(room: &Room, model: &str, value: &str, caps: &str) -> Result<String, String> {
    if !has(caps, "effort") {
        return Err("provider does not support effort".into());
    }
    let choice = room
        .models
        .find(model)
        .ok_or("choose a model or refresh /model first")?;
    if value == "default" && choice.has_effort() {
        if has(caps, "concrete-default") {
            if choice.default_effort.is_empty() {
                return Err("no confirmed default for this model".into());
            }
            return Ok(choice.default_effort.clone());
        }
        return Ok(value.into());
    }
    if !choice.supports(value) {
        return Err("effort unavailable for this model".into());
    }
    Ok(value.into())
}

/// Selecting a model is always local. A simultaneous effort must be
/// applicable to that exact model before the next prompt is accepted.
#[expect(
    clippy::disallowed_types,
    reason = "only a discovered model ID and short effort"
)]
pub(super) fn select(room: &mut Room, arg: &str, caps: &str) -> Result<(), String> {
    if room.configuring || room.pending {
        return Err("wait for the pending request first".into());
    }
    let (id, requested) = arg
        .split_once(' ')
        .map_or((arg, None), |(id, effort)| (id, Some(effort)));
    let model = room
        .models
        .find(id)
        .ok_or("unknown model here · open /model to refresh")?;
    let effort = match requested {
        Some(value) => {
            if !has(caps, "stage-effort") {
                return Err("switch models first, then change effort on a live worker".into());
            }
            Some(level(room, id, value, caps)?)
        }
        None if id == room.model() => room.next_effort.clone(),
        None if !has(caps, "stage-effort") => None,
        None => {
            let old = room.next_effort.as_deref().unwrap_or(&room.effort);
            if old.is_empty() || !model.has_effort() {
                None
            } else if model.supports(old) {
                Some(old.into())
            } else {
                Some(level(room, id, "default", caps)?)
            }
        }
    };
    room.selected = Some(model.id.clone());
    room.next_effort = effort;
    Ok(())
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "a single live change per slot with a private reply and a deadline"
)]
pub(super) fn change(
    shared: &Shared,
    n: usize,
    setting: &str,
    arg: &str,
) -> Result<String, String> {
    let slot = n.checked_sub(1).ok_or("expected a conversation slot")?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let (thread, revision, value) = {
        let mut host = shared.lock().unwrap();
        if let Some(e) = &host.offline {
            return Err(e.clone());
        }
        if host.stopping.is_some() {
            return Err("host shutting down".into());
        }
        let Host {
            provider, rooms, ..
        } = &mut *host;
        let room = rooms.get_mut(slot).ok_or("no such slot")?;
        let caps = provider.capabilities();
        if caps == "observe" {
            return Err("read-only observer".into());
        }
        if room.configuring || room.pending {
            return Err("wait for the pending request first".into());
        }
        let (value, stage) = match setting {
            "effort" => {
                let value = level(room, room.model(), arg, caps)?;
                let changing_model = room.selected.as_ref().is_some_and(|id| id != &room.model);
                if changing_model && !has(caps, "stage-effort") {
                    return Err("apply the selected model first".into());
                }
                (
                    value,
                    has(caps, "stage-effort") && (changing_model || room.thread.is_empty()),
                )
            }
            "permission" if has(caps, "permissions") && room.models.permits(arg) => (
                arg.into(),
                has(caps, "stage-permission") && room.thread.is_empty(),
            ),
            _ => return Err("permission mode unavailable here · refresh /permissions".into()),
        };
        if stage {
            if setting == "effort" {
                room.next_effort = Some(value);
            } else {
                room.next_permission = Some(value);
            }
            host.wake(Change::All);
            return Ok(n.to_string());
        }
        provider.configure(room, slot, setting, &value, tx)?;
        room.configuring = true;
        (room.thread.clone(), room.settings_revision, value)
    };
    let response = rx
        .recv_timeout(crate::model::CONTROL_TIMEOUT)
        .unwrap_or_else(|_| Err("no settings reply · outcome unknown".into()));
    let mut host = shared.lock().unwrap();
    let uses_events = has(host.provider.capabilities(), "settings-events");
    let room = &mut host.rooms[slot];
    room.configuring = false;
    let outcome = response.and_then(|raw| {
        if room.thread != thread {
            return Err("session changed during settings request".into());
        }
        let body = harness_wire::object(&raw)?;
        let (current, next) = if setting == "effort" {
            (&mut room.effort, &mut room.next_effort)
        } else {
            (&mut room.permission, &mut room.next_permission)
        };
        if room.settings_revision == revision {
            if let Some(v) = body.get(setting) {
                let reported = crate::json::decode(v);
                if reported.is_empty()
                    || reported.len() > 128
                    || reported.chars().any(char::is_control)
                {
                    return Err("invalid settings confirmation".into());
                }
                *current = reported;
            } else if uses_events {
                // Acknowledgement and notification can arrive in either order.
                if current != &value {
                    *next = Some(value);
                }
                return Ok(n.to_string());
            } else {
                return Err("provider did not confirm the requested setting".into());
            }
        }
        *next = None;
        if current != &value && !(setting == "effort" && value == "default") {
            return Err("provider reported a different setting".into());
        }
        Ok(n.to_string())
    });
    if outcome.is_err() {
        room.pause();
    }
    host.advance(slot);
    host.wake(Change::All);
    outcome
}
