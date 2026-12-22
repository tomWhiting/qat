//! Discover CLI models and include signed-in `ChatGPT` models.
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

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with(['-', '/'])
        && !id.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn plan_models() -> Vec<(String, String)> {
    #[cfg(target_os = "macos")]
    {
        super::responses::plan::models()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

// Internal child selection takes precedence over the account default.
pub fn configured_model() -> Option<String> {
    explicit_model().or_else(|| plan_models().into_iter().next().map(|m| m.0))
}

fn explicit_model() -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let selected = std::env::var("TOUCHSTONE_PROVIDER").as_deref() == Ok("responses");
    let id = if selected {
        std::env::var("TOUCHSTONE_MODEL").ok()
    } else {
        None
    }
    .or_else(|| std::env::var("TOUCHSTONE_RESPONSES_MODEL").ok())?;
    let raw = id.strip_prefix("responses/").unwrap_or(&id);
    valid_id(raw).then(|| raw.to_owned())
}

#[derive(Default)]
pub struct Catalog {
    rows: Vec<Model>,
    refreshed: Option<Instant>,
}

impl Catalog {
    fn refresh(
        &mut self,
        codex: Result<Vec<Model>>,
        claude: Result<Vec<Model>>,
        responses: Vec<(String, String)>,
    ) -> Result<()> {
        if let (Err(a), Err(b)) = (&codex, &claude)
            && responses.is_empty()
        {
            return Err(bad(&format!("Codex: {a}. Claude: {b}")));
        }
        self.refreshed = (codex.is_ok() && claude.is_ok()).then(Instant::now);
        self.rows = codex.unwrap_or_default();
        self.rows.extend(claude.unwrap_or_default());
        for (id, title) in responses {
            self.rows.push(Model {
                id: format!("responses/{id}"),
                provider: "responses",
                display: format!("Responses · {title}"),
            });
        }
        Ok(())
    }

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
            let mut models = plan_models();
            if let Some(id) = explicit_model()
                && !models.iter().any(|row| row.0 == id)
            {
                models.push((id.clone(), id));
            }
            self.refresh(codex, claude, models)?;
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
        if !valid_id(&id)
            || (cfg!(target_os = "macos") && id.starts_with("responses/"))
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

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::{Catalog, Result, bad, models};

    #[test]
    fn responses_does_not_require_a_cli() -> Result<()> {
        let mut catalog = Catalog::default();
        let missing = || Err(bad("missing CLI"));
        assert!(catalog.refresh(missing(), missing(), Vec::new()).is_err());
        catalog.refresh(
            missing(),
            missing(),
            vec![("model-x".into(), "Model X".into())],
        )?;
        assert_eq!(catalog.provider("responses/model-x")?, "responses");
        assert!(catalog.provider("model-x").is_err());
        Ok(())
    }

    #[test]
    fn picker_distinguishes_the_same_model_on_two_providers() -> Result<()> {
        let mut catalog = Catalog::default();
        let mut codex = Vec::new();
        models(
            "codex",
            crate::json::parse(r#"[{"model":"model-x"},{"model":"responses/model-x"}]"#)?,
            &mut codex,
        );
        catalog.refresh(
            Ok(codex),
            Ok(Vec::new()),
            vec![("model-x".into(), "Model X".into())],
        )?;
        let result = catalog.list()?;
        assert_eq!(result.matches("responses/model-x").count(), 1);
        assert_eq!(catalog.provider("model-x")?, "codex");
        assert_eq!(catalog.provider("responses/model-x")?, "responses");
        Ok(())
    }
}
