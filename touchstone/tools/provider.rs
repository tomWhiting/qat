//! One session in a separate process. Each provider sees the same pinned
//! instructions, Markdown history and four tool contracts.
pub mod catalog;
mod claude;
mod codex;
mod events;
mod frames;
mod mcp;

use crate::{Fields, History, Result, bad, field, json, pipe, quote, records};
use std::{
    env,
    fmt::Write as _,
    io::{self, BufRead, Read},
    process::Command,
};
use touchstone::Source;

pub use mcp::serve;

struct Request<'a> {
    persistent: bool,
    system: &'a str,
    prompt: &'a str,
    context: &'a str,
    model: Option<&'a str>,
    tools: bool,
}

pub fn name() -> Result<String> {
    if let Ok(launcher) = env::var("TOUCHSTONE_AGENT") {
        if launcher.is_empty() {
            return Err(bad("empty TOUCHSTONE_AGENT"));
        }
        return Ok(launcher);
    }
    let name = env::var("TOUCHSTONE_PROVIDER").unwrap_or_else(|_| "codex".into());
    match name.as_str() {
        "codex" | "claude" => Ok(name),
        _ => Err(bad("expected TOUCHSTONE_PROVIDER=codex or claude")),
    }
}

// Custom launchers take a prompt argument and selected rows on stdin.
// Native prompts stay off argv. The byte length separates them from rows.
pub fn prepare(
    cmd: &mut Command,
    h: &History,
    prompt: &str,
    selected: bool,
    facts: &mut String,
) -> Result<String> {
    let _ = writeln!(facts, "Provider: {}", quote(&name()?));
    if env::var_os("TOUCHSTONE_AGENT").is_some() {
        cmd.arg(prompt);
        Ok(String::new())
    } else {
        // An empty selection is still a selection. Only an unanchored call
        // can ask us to reconstruct the recent conversation.
        let mut input = prompt.to_owned();
        if selected {
            facts.push_str("Context: selected\n");
        } else {
            previous(h, &mut input, facts)?;
        }
        if let Ok(model) = env::var("TOUCHSTONE_MODEL") {
            let _ = writeln!(facts, "Requested-Model: {}", quote(&model));
        }
        cmd.arg("--infer").arg(prompt.len().to_string());
        Ok(input)
    }
}

pub fn previous(h: &History, input: &mut String, facts: &mut String) -> Result<()> {
    let mut rows = Vec::new();
    let mut failed = std::collections::HashSet::new();
    let mut offset = 0u32;
    // Git ancestry controls what can be read. The most recent selection
    // controls what travels automatically, including an empty selection.
    'history: loop {
        let page = h.messages(offset)?;
        for line in page.lines() {
            let (id, _) = line
                .split_once(':')
                .ok_or_else(|| bad("missing message revision"))?;
            let event = h.description(id)?;
            if let Some(prompt) = field(&event, "Failed-Prompt: ") {
                failed.insert(prompt.to_owned());
                continue;
            }
            let Some(role @ ("assistant" | "user")) = field(&event, "Role: ") else {
                continue;
            };
            if failed.remove(id)
                || (role == "assistant"
                    && field(&event, "Exit: ").is_some_and(|s| s != "exit status: 0"))
            {
                continue;
            }
            let selected = field(&event, "Context: ") == Some("selected");
            // Carry forward the task without reapplying its temporary skill.
            let body = if let Some(assignment) = field(&event, "Assignment: ") {
                let action = h.description(assignment)?;
                if selected {
                    input.push_str(&super::run::selection(h, &action)?);
                }
                let call = field(&action, "Call: ").ok_or_else(|| bad("missing assignment"))?;
                json::object(call)?.need("prompt")?
            } else {
                h.read(&Source {
                    revision: id,
                    path: field(&event, "Body: ")
                        .ok_or_else(|| bad("missing recorded message path"))?,
                    bytes: None,
                })?
            };
            rows.push((
                id.to_owned(),
                format!(
                    r#"{{"ref":"{id}","role":"{role}","text":{}}}"#,
                    quote(&body)
                ),
            ));
            if selected {
                break 'history;
            }
        }
        if page.lines().count() < 32 {
            break;
        }
        offset = offset
            .checked_add(32)
            .ok_or_else(|| bad("history offset overflow"))?;
    }
    facts.push_str("Context-Refs:");
    for (id, row) in rows.into_iter().rev() {
        let _ = write!(facts, " {id}");
        let _ = writeln!(input, "{row}");
    }
    facts.push('\n');
    Ok(())
}

pub fn infer(size: &str, context_len: Option<&str>) -> Result<String> {
    let n = size
        .parse::<usize>()
        .ok()
        .filter(|n| *n != 0)
        .ok_or_else(|| bad("invalid prompt size"))?;
    let mut prompt = String::new();
    let mut reader = io::stdin().lock();
    if reader.by_ref().take(n as u64).read_to_string(&mut prompt)? != n {
        return Err(bad("short prompt"));
    }
    let context = if let Some(len) = context_len {
        let n = len
            .parse::<u64>()
            .map_err(|_| bad("invalid history size"))?;
        let mut text = String::new();
        reader.by_ref().take(n).read_to_string(&mut text)?;
        if text.len() as u64 != n {
            return Err(bad("short history"));
        }
        text
    } else {
        let mut text = String::new();
        reader.read_to_string(&mut text)?;
        text
    };
    drop(reader);
    let context = if context.is_empty() {
        context
    } else {
        format!("Context\n{context}\n\nCurrent request\n")
    };
    let system =
        env::var("TOUCHSTONE_SYSTEM_PROMPT").map_err(|_| bad("missing runtime instructions"))?;
    let model = env::var("TOUCHSTONE_MODEL").ok();
    let request = Request {
        persistent: context_len.is_some(),
        prompt: &prompt,
        context: &context,
        system: &system,
        model: model.as_deref(),
        tools: env::var_os("TOUCHSTONE_TOOLS").is_some()
            && env::var("TOUCHSTONE_PROFILE_TOOLS").as_deref() != Ok("[]"),
    };
    match name()?.as_str() {
        "claude" => claude::run(&request),
        "codex" => codex::run(&request),
        _ => Err(bad("unexpected provider")),
    }
}

// A one-shot worker returns its answer directly. An interactive session
// ends its display events with one answer and waits for the next message.
fn next(request: &Request<'_>, answer: &str, model: Option<&str>) -> Result<Option<String>> {
    if !request.persistent {
        return Ok(None);
    }
    let model = model.or(request.model).unwrap_or_default();
    println!(r#"{{"answer":{},"model":{}}}"#, quote(answer), quote(model));
    io::Write::flush(&mut io::stdout())?;
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line)? == 0 {
        return Ok(None);
    }
    Ok(Some(json::decode(json::parse(line.trim_end())?)?))
}

fn invoke(name: &str, args: &str, origin: &str) -> Result<String> {
    if env::var("TOUCHSTONE_PROFILE_TOOLS").as_deref() == Ok("[]")
        || !matches!(name, "shell" | "agent" | "bind" | "follow")
    {
        return Err(bad("tool unavailable"));
    }

    let h = crate::history()?;
    drop(records::lock(&h)?);
    pipe::pipeline(&h, Some(name), json::object(args)?, &[], origin)
}

// Shared by app-server dynamic functions and the private MCP stdio server.
fn tools() -> String {
    let mut out = String::from("[");
    for (name, description, required, fields) in [
        (
            "shell",
            "Run Bash in the project. Read Git history at $TOUCHSTONE_HISTORY.",
            "command",
            r#""command":{"type":"string"},"background":{"type":"boolean"}"#,
        ),
        (
            "agent",
            "Delegate a background task. An anchor selects material. Optional profiles include author and reviewer.",
            "prompt",
            r#""prompt":{"type":"string"},"anchor":{"type":"string"},"profile":{"type":"string"}"#,
        ),
        (
            "bind",
            "Group ordered references and return a reusable reference.",
            "refs",
            r#""refs":{"type":"array","items":{"type":"string"}},"name":{"type":"string"}"#,
        ),
        (
            "follow",
            "Read refs or list messages, actions, agents or bindings. Only supply input to invoke an advertised action.",
            "ref",
            r#""ref":{"anyOf":[{"type":"string"},{"type":"array","items":{"type":"string"}}]},"input":{"type":"object","additionalProperties":true}"#,
        ),
    ] {
        if out.len() > 1 {
            out.push(',');
        }
        let _ = write!(
            out,
            r#"{{"name":"{name}","description":"{description}","inputSchema":{{"type":"object","properties":{{"description":{{"type":"string","description":"Brief intent"}},"pipe":{{"type":"object","description":"Next call with tool, description and arguments","additionalProperties":true}},{fields}}},"required":["description","{required}"],"additionalProperties":false}}}}"#
        );
    }
    out.push(']');
    out
}
