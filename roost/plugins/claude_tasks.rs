//! Work Claude starts beside a conversation: subagents, shells and anything
//! later releases add. Status and child output are reported apart from the
//! parent's transcript, keyed by conversation, task and the starting tool call.
use super::{DISPLAY, Json, Value, block_text, check_id, quote, tools};
use std::fmt::Write as _;

const LIMIT: usize = 64; // tasks remembered per worker
const ACTIVE: &str = "running";

#[derive(Default, Clone, PartialEq)]
#[expect(
    clippy::disallowed_types,
    reason = "seven clipped labels per task, at most 64 tasks per worker"
)]
struct Task {
    id: String,
    parent: String,
    agent: String,
    title: String,
    kind: String,
    status: String,
    text: String,
    depth: u8,
    background: bool,
    /// Named in a whole-set report. Only such a task can leave the set.
    listed: bool,
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "at most 64 tasks and 64 waiting call IDs per worker"
)]
pub(super) struct Tasks {
    rows: Vec<Task>,
    dropped: u64,
    data: tools::Data,
}

#[expect(clippy::disallowed_types, reason = "one clipped label")]
fn short(text: &str, max: usize) -> String {
    text[..text.floor_char_boundary(text.len().min(max))].into()
}

#[expect(clippy::disallowed_types, reason = "one task row")]
impl Task {
    fn json(&self, out: &mut String) {
        let _ = write!(
            out,
            r#""id":{},"parent":{},"agent":{},"title":{},"kind":{},"status":{},"text":{},"depth":{},"background":{}"#,
            quote(&self.id),
            quote(&self.parent),
            quote(&self.agent),
            quote(&self.title),
            quote(&self.kind),
            quote(&self.status),
            quote(&self.text),
            self.depth,
            self.background
        );
    }

    /// Take whatever this report states. Later releases can state more.
    fn absorb(&mut self, row: Value<'_>) {
        let patch = row.get("patch").filter(|p| p.raw().starts_with(b"{"));
        for (field, key, max) in [
            (&mut self.parent, "tool_use_id", 128),
            (&mut self.agent, "subagent_type", 128),
            (&mut self.title, "description", 256),
            (&mut self.kind, "task_type", 64),
            (&mut self.status, "status", 32),
            (&mut self.text, "summary", 512),
        ] {
            let stated = patch.map(|p| p.text(key)).filter(|v| !v.is_empty());
            let value = stated.unwrap_or_else(|| row.text(key));
            if !value.is_empty() {
                *field = short(&value, max);
            }
        }
        let flag = |key| patch.and_then(|p| p.get(key)).or_else(|| row.get(key));
        if let Some(depth) = flag("spawn_depth").and_then(|v| v.raw_id().parse().ok()) {
            self.depth = depth;
        }
        if let Some(value) = flag("is_backgrounded") {
            self.background = value.raw() == b"true";
        }
    }
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one bounded event line and at most 64 task rows"
)]
impl Tasks {
    /// The row for a task, created on first sight. Finished work makes room.
    fn slot(&mut self, id: &str) -> Option<usize> {
        if check_id(id).is_err() {
            return None;
        }
        if let Some(i) = self.rows.iter().position(|t| t.id == id) {
            return Some(i);
        }
        if self.rows.len() == LIMIT {
            let Some(done) = self.rows.iter().position(|t| t.status != ACTIVE) else {
                self.dropped += 1;
                return None;
            };
            self.rows.remove(done);
        }
        self.rows.push(Task {
            id: id.into(),
            status: ACTIVE.into(),
            ..Default::default()
        });
        Some(self.rows.len() - 1)
    }

    fn emit(thread: &str, task: &Task) {
        let mut line = format!(r#"{{"event":"task","thread":{},"#, quote(thread));
        task.json(&mut line);
        println!("{line}}}");
    }

    /// A `system` frame about tasks. Report each row that it changes.
    pub(super) fn observe(&mut self, thread: &str, subtype: &str, row: Value<'_>) {
        if subtype == "background_tasks_changed" {
            let Some(list) = row.get("tasks").filter(|t| t.raw().starts_with(b"[")) else {
                return;
            };
            let mut present = [false; LIMIT];
            for item in list.children().take(LIMIT).map(|entry| entry.value) {
                let Some(i) = self.slot(&item.text("task_id")) else {
                    continue;
                };
                let before = self.rows[i].clone();
                self.rows[i].absorb(item);
                self.rows[i].listed = true;
                self.rows[i].background = true;
                present[i] = true;
                if self.rows[i] != before {
                    Self::emit(thread, &self.rows[i]);
                }
            }
            for (i, task) in self.rows.iter_mut().enumerate() {
                if task.listed && !present[i] && task.status == ACTIVE {
                    task.status = "ended".into();
                    Self::emit(thread, task);
                }
            }
            return;
        }
        let Some(i) = self.slot(&row.text("task_id")) else {
            return;
        };
        let before = self.rows[i].clone();
        self.rows[i].absorb(row);
        if self.rows[i] != before || subtype == "task_started" {
            Self::emit(thread, &self.rows[i]);
        }
    }

    /// A message written inside a task. It never joins the parent's turn.
    pub(super) fn child(
        &mut self,
        thread: &str,
        kind: &str,
        row: Value<'_>,
    ) -> Result<(), &'static str> {
        let parent = row.text("parent_tool_use_id");
        let Some(body) = row.get("message") else {
            return Ok(());
        };
        let Some(parts) = body.get("content").filter(|c| c.raw().starts_with(b"[")) else {
            return Ok(());
        };
        let mut stem = row.text("uuid");
        if check_id(&stem).is_err() {
            stem = body.text("id");
        }
        if check_id(&parent).is_err() || check_id(&stem).is_err() {
            return Ok(());
        }
        let agent = row.text("agent_id");
        let index = self
            .rows
            .iter()
            .position(|t| (!agent.is_empty() && t.id == agent) || t.parent == parent);
        let task = index.map_or(agent.as_str(), |i| self.rows[i].id.as_str());
        let head = format!(
            r#"{{"event":"child","thread":{},"task":{},"parent":{}"#,
            quote(thread),
            quote(task),
            quote(&parent)
        );
        // A child's calls are attributed to the agent that made them.
        let by = index
            .map(|i| &self.rows[i])
            .map(|t| {
                if t.agent.is_empty() {
                    &t.title
                } else {
                    &t.agent
                }
            })
            .filter(|name| !name.is_empty())
            .map_or_else(String::new, |name| format!(r#","by":{}"#, quote(name)));
        let detail = (kind == "user")
            .then(|| tools::detail(row, parts))
            .flatten();
        let mut latest = None;
        for (n, block) in parts.children().take(64).enumerate() {
            let tool = match block.value.text("type").as_str() {
                "tool_use" if kind == "assistant" => tools::call(block.value, &mut self.data),
                "tool_result" if kind == "user" => {
                    tools::result(block.value, detail, &mut self.data)?
                }
                _ => None,
            };
            if let Some(members) = tool {
                println!("{head}{by},{members}}}");
                continue;
            }
            let Some((label, text)) = block_text(kind == "assistant", block.value) else {
                continue;
            };
            let clipped = &text[..text.floor_char_boundary(text.len().min(DISPLAY))];
            println!(
                r#"{head},"kind":"{label}","id":{},"text":{}}}"#,
                quote(&format!("{stem}.{n}")),
                quote(clipped)
            );
            if label == "agent" {
                latest = Some(short(&text, 512));
            }
        }
        if let (Some(i), Some(text)) = (index, latest) {
            self.rows[i].text = text;
        }
        Ok(())
    }

    pub(super) fn reply(&self, run: &str) {
        let mut out = String::from(r#"{"tasks":["#);
        for (n, task) in self.rows.iter().enumerate() {
            out.push_str(if n == 0 { "{" } else { ",{" });
            task.json(&mut out);
            out.push('}');
        }
        println!(
            r#"{{"event":"control","run":{run},"result":{out}],"dropped":{}}}}}"#,
            self.dropped
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(raw: &str) -> Value<'_> {
        Value::parse(raw.as_bytes()).unwrap()
    }

    #[test]
    fn rows_follow_reports_and_finished_work_makes_room() {
        let mut tasks = Tasks::default();
        tasks.observe(
            "s",
            "task_started",
            value(
                r#"{"task_id":"a","tool_use_id":"t1","subagent_type":"Explore","description":"look","task_type":"local_agent","spawn_depth":2,"is_backgrounded":true}"#,
            ),
        );
        let row = &tasks.rows[0];
        assert_eq!(
            (
                row.parent.as_str(),
                row.agent.as_str(),
                row.status.as_str(),
                row.depth,
                row.background
            ),
            ("t1", "Explore", ACTIVE, 2, true)
        );
        tasks.observe(
            "s",
            "task_updated",
            value(r#"{"task_id":"a","patch":{"status":"completed"}}"#),
        );
        tasks.observe(
            "s",
            "task_notification",
            value(r#"{"task_id":"a","status":"completed","summary":"found"}"#),
        );
        assert_eq!(
            (tasks.rows[0].status.as_str(), tasks.rows[0].text.as_str()),
            ("completed", "found")
        );

        // Only a task once named in a whole-set report ends by leaving it.
        tasks.observe("s", "task_started", value(r#"{"task_id":"fg"}"#));
        tasks.observe(
            "s",
            "background_tasks_changed",
            value(r#"{"tasks":[{"task_id":"bg","description":"shell"}]}"#),
        );
        tasks.observe("s", "background_tasks_changed", value(r#"{"tasks":[]}"#));
        let status = |id: &str| {
            tasks
                .rows
                .iter()
                .find(|t| t.id == id)
                .unwrap()
                .status
                .clone()
        };
        assert_eq!(
            (status("fg"), status("bg")),
            (ACTIVE.into(), "ended".into())
        );
        tasks.observe("s", "background_tasks_changed", value(r#"{"tasks":null}"#));
        tasks.observe("s", "task_started", value(r#"{"task_id":"bad\nid"}"#));
        assert_eq!(tasks.rows.len(), 3);

        for n in 0..LIMIT + 4 {
            tasks.observe(
                "s",
                "task_started",
                value(&format!(r#"{{"task_id":"n{n}"}}"#)),
            );
        }
        assert_eq!(tasks.rows.len(), LIMIT);
        assert!(tasks.rows.iter().all(|t| t.status == ACTIVE) && tasks.dropped == 5);
    }

    #[test]
    fn child_messages_update_their_task_only() {
        let mut tasks = Tasks::default();
        tasks.observe(
            "s",
            "task_started",
            value(r#"{"task_id":"a","tool_use_id":"t1"}"#),
        );
        let frame = r#"{"parent_tool_use_id":"t1","uuid":"u1","message":{"id":"m","content":[{"type":"text","text":"progress"},{"type":"thinking"}]}}"#;
        tasks.child("s", "assistant", value(frame)).unwrap();
        assert_eq!(tasks.rows[0].text, "progress");
        tasks
            .child(
                "s",
                "user",
                value(r#"{"parent_tool_use_id":"t1","message":{"content":"plain"}}"#),
            )
            .unwrap();
        tasks.child("s", "assistant", value(r#"{"parent_tool_use_id":"other","uuid":"u2","message":{"content":[{"type":"text","text":"x"}]}}"#)).unwrap();
        assert_eq!(tasks.rows[0].text, "progress");
    }
}
