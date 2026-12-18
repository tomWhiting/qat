//! Provider work has a separate lifetime from a user turn. Only the original
//! turn may clear its approvals, advance the queue or confirm staged choices.
use super::*;
use std::fmt::Write as _;

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one bounded request or event and one provider turn per slot"
)]
impl Bridge {
    pub(super) fn offers(&self, cap: &str) -> bool {
        self.capabilities.split_whitespace().any(|c| c == cap)
    }

    pub(super) fn request(
        &mut self,
        op: &str,
        slot: usize,
        thread: &str,
        reply: Reply,
    ) -> Result<(), String> {
        let now = Instant::now();
        self.controls.poll(now, |_| {});
        self.serial += 1;
        let run = format!("c{}-{}", std::process::id(), self.serial);
        self.controls
            .dispatch(run, reply, Some(now + CONTROL_TIMEOUT), |id| {
                self.tx
                    .try_send(format!(
                        r#"{{"op":"{op}","slot":{},"thread":{},"run":{}}}"#,
                        slot + 1,
                        quote(thread),
                        quote(id)
                    ))
                    .map_err(|_| "provider writer full or closed")
            })
            .map_err(Into::into)
    }

    pub(super) fn close_question(&mut self, slot: usize, room: &mut Room, run: &str) {
        if let Some(i) = self
            .approvals
            .iter()
            .position(|(n, owner, _)| *n == slot && owner == run)
        {
            self.approvals.swap_remove(i);
            room.question = None;
        }
    }

    pub(super) fn activity(
        &mut self,
        rooms: &mut [Room],
        run: &str,
        v: Value<'_>,
    ) -> Option<Change> {
        let event = v.text("event");
        if matches!(event.as_str(), "task" | "child" | "turn") {
            let thread = v.text("thread");
            if !valid(&thread) {
                return Some(Change::None);
            }
            if event == "turn"
                && (!self.offers("turns")
                    || !valid(run)
                    || run.strip_prefix('r').is_some_and(|s| {
                        s.split_once('-').is_some_and(|(pid, seq)| {
                            pid.parse::<u32>().is_ok() && seq.parse::<u64>().is_ok()
                        })
                    })
                    || !v.get("origin").is_some_and(|o| o.equals_str("provider"))
                    || rooms
                        .iter()
                        .any(|r| r.turn == run || r.follow_up.as_deref() == Some(run)))
            {
                return Some(Change::None);
            }
            let Some((slot, r)) = rooms
                .iter_mut()
                .enumerate()
                .find(|(_, r)| r.thread == thread)
            else {
                return Some(Change::None);
            };
            if event == "turn" {
                if r.follow_up.is_some() {
                    return Some(Change::None);
                }
                r.follow_up = Some(run.into());
                r.put_at(run, "", "system", "Provider follow-up", false);
                return Some(Change::All);
            }
            let id = v.text("id");
            if !self.offers("tasks") || !valid(&id) {
                return Some(Change::None);
            }
            if event == "task" {
                r.put_at("task", &id, "tool", &description(v), false);
                // Finished work answers no more of its calls.
                if !matches!(v.text("status").as_str(), "" | "running") {
                    r.settle(&format!("child-{id}"));
                }
            } else {
                let task = v.text("task");
                if !valid(&task) {
                    return Some(Change::None);
                }
                // A child's call is its own record, attributed to the child
                // and scoped to its task. It never joins the parent's calls.
                if v.get("status").is_some() {
                    let by = v.text("by");
                    let caller = wire::label(if by.is_empty() { &task } else { &by });
                    let parent = wire::label(&v.text("parent"));
                    tools::record(r, &format!("child-{task}"), v, None, (&caller, &parent));
                    return Some(Change::Slot(slot));
                }
                let text = format!(
                    "Child · {task} · {}\n{}",
                    wire::label(&v.text("kind")),
                    v.text("text")
                );
                r.put_at(&format!("child-{task}"), &id, "tool", &text, false);
            }
            return Some(Change::Slot(slot));
        }
        if run.is_empty() || !self.offers("turns") {
            return None;
        }
        let (slot, r) = rooms
            .iter_mut()
            .enumerate()
            .find(|(_, r)| r.follow_up.as_deref() == Some(run))?;
        if v.get("thread").is_some_and(|t| !t.equals_str(&r.thread)) {
            return Some(Change::None);
        }
        match event.as_str() {
            "tool" => {
                tools::record(r, run, v, None, ("", ""));
                Some(Change::Slot(slot))
            }
            "delta" | "item" => {
                let id = v.text("id");
                if !valid(&id) {
                    return Some(Change::None);
                }
                let kind = match v.text("kind").as_str() {
                    "tool" => "tool",
                    "command" => "command",
                    "files" => "files",
                    "system" => "system",
                    _ => "follow-up",
                };
                r.put_at(run, &id, kind, &v.text("text"), event == "delta");
                Some(Change::Slot(slot))
            }
            "done" | "error" => {
                self.close_question(slot, r, run);
                r.settle(run);
                r.follow_up = None;
                if event == "error" {
                    r.put_at(
                        run,
                        "",
                        "error",
                        &format!("Follow-up · {}", v.text("text")),
                        false,
                    );
                }
                Some(Change::All)
            }
            // Share the approval UI, retaining the exact run for the reply.
            "approval" | "cancelled" => None,
            _ => Some(Change::None),
        }
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "one clipped task heading and summary"
)]
fn description(v: Value<'_>) -> String {
    let label = |key| wire::label(&v.text(key));
    let mut out = label("status");
    for key in ["agent", "title"] {
        let s = label(key);
        if !s.is_empty() {
            out.push_str(" · ");
            out.push_str(&s);
        }
    }
    let _ = write!(out, "\n{} · {}", label("kind"), label("id"));
    let parent = label("parent");
    if !parent.is_empty() {
        let _ = write!(out, " · parent {parent}");
    }
    let text = v.text("text");
    if !text.is_empty() {
        out.push('\n');
        out.push_str(&text[..text.floor_char_boundary(text.len().min(1024))]);
    }
    out
}

#[expect(
    clippy::disallowed_types,
    reason = "one private page of at most 64 tasks"
)]
pub(super) fn snapshot(raw: &str) -> Result<String, String> {
    let data = harness_wire::object(raw)?;
    let rows = data
        .get("tasks")
        .filter(|s| s.raw().starts_with(b"["))
        .ok_or("missing tasks")?;
    let mut out = String::new();
    for row in rows.children().take(64) {
        if valid(&row.value.text("id")) {
            let _ = writeln!(out, "{}\n", description(row.value));
        }
    }
    if let Some(n) = data
        .get("dropped")
        .and_then(|n| n.raw_id().parse::<u64>().ok())
        .filter(|n| *n > 0)
    {
        let _ = writeln!(out, "{n} earlier tasks omitted");
    }
    if out.is_empty() {
        out.push_str("No tasks reported by this worker");
    }
    Ok(out)
}

pub(super) fn prepared(room: &mut Room, raw: &str) -> bool {
    if !room.thread.is_empty() || room.settings_revision != 0 || room.busy() || room.rev != 0 {
        return false;
    }
    let Some(v) = harness_wire::object(raw)
        .ok()
        .and_then(|v| v.get("settings"))
    else {
        return false;
    };
    // A prepared worker may have supplied the entire catalogue. Never
    // replace a listing requested separately while it was starting.
    if room.catalog_request == 0 {
        if let Ok(models) = Choices::models(raw) {
            room.models = models;
        }
        if let Ok(skills) = Choices::skills(raw) {
            room.skills = skills;
        }
    }
    update(room, v);
    true
}

fn update(room: &mut Room, v: Value<'_>) {
    let resolved = v.text("resolved");
    if valid(&resolved) {
        room.resolved = resolved;
    } else if v.get("model").is_some_and(|m| !m.equals_str(&room.model)) {
        room.resolved.clear();
    }
    for (key, field) in [
        ("model", &mut room.model),
        ("effort", &mut room.effort),
        ("permission", &mut room.permission),
    ] {
        let value = v.text(key);
        if valid(&value) {
            *field = value;
        } else if key == "effort" && v.get(key).is_some_and(|x| x.raw() == b"null") {
            field.clear();
        }
    }
    room.settings_revision += 1;
}

pub(super) fn settings(r: &mut Room, v: Value<'_>) {
    update(r, v);
    if v.get("model").is_some() && r.selected.as_ref() == Some(&r.model) {
        r.selected = None;
    }
    if r.selected.is_none()
        && v.get("effort")
            .is_some_and(|v| v.raw() == b"null" || valid(&crate::json::decode(v)))
        && r.next_effort
            .as_deref()
            .is_some_and(|level| level == "default" || level == r.effort)
    {
        r.next_effort = None;
    }
    if v.get("permission").is_some() && r.next_permission.as_ref() == Some(&r.permission) {
        r.next_permission = None;
    }
}
