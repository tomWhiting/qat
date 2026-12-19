//! Ask each provider for its catalog before starting any conversation.
//! Only the model ID crosses the Roost picker. Keep its provider here.
use super::{claude, codex, frames::Frames};
use crate::{Fields, Result, Value, bad, object, quote, raw};
use std::{
    io::Write,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

struct Model {
    id: String,
    provider: &'static str,
    display: String,
}

#[derive(Default)]
pub struct Catalog {
    rows: Vec<Model>,
    refreshed: Option<Instant>,
}

impl Catalog {
    pub fn provider(&self, id: &str) -> Result<&'static str> {
        self.rows
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.provider)
            .ok_or_else(|| bad("Unknown model. Refresh /model."))
    }

    pub fn list(&mut self) -> Result<String> {
        if self
            .refreshed
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
        {
            let codex = thread::spawn(|| discover("codex"));
            let claude = discover("claude");
            let codex = codex.join().expect("Codex model discovery");
            if let (Err(a), Err(b)) = (&codex, &claude) {
                return Err(bad(&format!("Codex: {a}. Claude: {b}")));
            }
            self.refreshed = (codex.is_ok() && claude.is_ok()).then(Instant::now);
            self.rows = codex.unwrap_or_default();
            self.rows.extend(claude.unwrap_or_default());
        }
        let rows = self
            .rows
            .iter()
            .map(|m| {
                format!(
                    r#"{{"id":{},"displayName":{}}}"#,
                    quote(&m.id),
                    quote(&m.display)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        Ok(format!(r#"{{"models":[{rows}]}}"#))
    }
}

fn discover(provider: &'static str) -> Result<Vec<Model>> {
    let codex = provider == "codex";
    let mut command = if codex {
        codex::command()?
    } else {
        claude::command()
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let result = (|| {
        let mut out = child.stdin.take().expect("piped stdin");
        let frames = Frames::read(child.stdout.take().expect("piped stdout"));
        let mut rows = Vec::new();
        let mut cursors = std::collections::HashSet::new();
        if codex {
            codex::initialize(&mut out)?;
        } else {
            writeln!(
                out,
                r#"{{"type":"control_request","request_id":"models","request":{{"subtype":"initialize"}}}}"#
            )?;
        }
        loop {
            let frame = frames.next()?.ok_or_else(|| bad("no model catalog"))?;
            let row = object(&frame)?;
            let list = if codex {
                match row.get("id").map(raw) {
                    Some("1") if row.get("result").is_some() => {
                        writeln!(out, r#"{{"method":"initialized","params":{{}}}}"#)?;
                        writeln!(
                            out,
                            r#"{{"id":2,"method":"model/list","params":{{"includeHidden":false}}}}"#
                        )?;
                        continue;
                    }
                    Some("1" | "2") => row.get("result").and_then(|r| r.get("data")),
                    _ => continue,
                }
            } else {
                let Some(r) = row.get("response").filter(|r| {
                    r.get("request_id")
                        .is_some_and(|id| id.equals_str("models"))
                }) else {
                    continue;
                };
                r.get("response").and_then(|r| r.get("models"))
            };
            models(
                provider,
                list.ok_or_else(|| bad("missing model list"))?,
                &mut rows,
            );
            if codex
                && let Some(cursor) = row
                    .get("result")
                    .and_then(|r| r.get("nextCursor"))
                    .filter(|v| raw(*v) != "null")
            {
                let cursor = crate::json::decode(cursor)?;
                if !cursors.insert(cursor.clone()) {
                    return Err(bad("repeated model cursor"));
                }
                writeln!(
                    out,
                    r#"{{"id":2,"method":"model/list","params":{{"cursor":{},"includeHidden":false}}}}"#,
                    quote(&cursor)
                )?;
                continue;
            }
            if rows.is_empty() {
                return Err(bad("no selectable models"));
            }
            return Ok(rows);
        }
    })();
    let _ = child.kill();
    child.wait()?;
    result
}

fn models(provider: &'static str, list: Value<'_>, rows: &mut Vec<Model>) {
    for entry in list.children() {
        let row = entry.value;
        let text = |key| row.text(key).ok().flatten().filter(|v| !v.is_empty());
        let id = if provider == "codex" {
            text("model").or_else(|| text("id"))
        } else {
            text("resolvedModel")
                .or_else(|| text("value"))
                .filter(|id| id != "default")
        };
        let Some(id) = id else { continue };
        if id.starts_with(['-', '/'])
            || id.chars().any(|c| c.is_whitespace() || c.is_control())
            || row.get("hidden").is_some_and(|v| raw(v) != "false")
            || row
                .get("interactiveOnly")
                .is_some_and(|v| raw(v) != "false")
            || row.get("enabled").is_some_and(|v| raw(v) != "true")
        {
            continue;
        }
        let label = text("displayName").unwrap_or_default();
        let display = format!(
            "{} · {}",
            if provider == "codex" {
                "Codex"
            } else {
                "Claude"
            },
            label
        );
        if let Some(other) = rows.iter_mut().find(|m| m.id == id) {
            if text("value").as_deref() != Some("default") {
                other.display = display;
            }
            continue;
        }
        rows.push(Model {
            id,
            provider,
            display,
        });
    }
}
