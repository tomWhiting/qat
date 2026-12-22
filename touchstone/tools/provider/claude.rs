//! One Claude Code stream per session. Touchstone supplies the history.
//! Check system/init because the CLI can skip a failed MCP server and exit 0.
use super::{Request, events, frames::Frames};
use crate::{Fields, Result, Value, bad, json, object, quote, raw};
use std::{
    env,
    io::{self, Write},
    process::{Command, Stdio},
};

fn config() -> Result<String> {
    let executable = env::current_exe()?;
    let command = quote(
        executable
            .to_str()
            .ok_or_else(|| bad("Claude needs a UTF-8 Longhand path"))?,
    );
    // MCP clients may filter their child's environment. Pass only routing
    // fields explicitly. Credentials must never be copied to the command line.
    let mut fields = Vec::new();
    for key in [
        "TOUCHSTONE_HISTORY",
        "TOUCHSTONE_HOME",
        "TOUCHSTONE_PROVIDER",
        "TOUCHSTONE_CLAUDE",
        "TOUCHSTONE_MODEL",
        "TOUCHSTONE_PROFILES",
        "TOUCHSTONE_TOOLS",
        "TOUCHSTONE_PROFILE_TOOLS",
    ] {
        if let Some(value) = env::var_os(key) {
            let value = value
                .to_str()
                .ok_or_else(|| bad("Claude needs UTF-8 routing options"))?;
            fields.push(format!(r#""{key}":{}"#, quote(value)));
        }
    }
    let env = fields.join(",");
    Ok(format!(
        r#"{{"mcpServers":{{"touchstone":{{"type":"stdio","command":{command},"args":["--mcp"],"env":{{{env}}}}}}}}}"#
    ))
}

fn check_registration(row: Value<'_>, allowed: &[String]) -> Result<()> {
    let names = row
        .get("tools")
        .filter(|v| v.raw()[0] == b'[')
        .ok_or_else(|| bad("Claude did not report its tools"))?;
    if names.children().count() != allowed.len()
        || !allowed
            .iter()
            .all(|name| names.children().any(|t| t.value.equals_str(name)))
    {
        return Err(bad(
            "Claude did not register the requested Longhand tool set",
        ));
    }
    Ok(())
}

fn reply(
    output: &Frames,
    allowed: &[String],
    mut ready: bool,
    model: &mut Option<String>,
    persistent: bool,
) -> Result<String> {
    let mut display = Display::default();
    while let Some(line) = output.next()? {
        let row = object(&line)?;
        match row.need("type")?.as_str() {
            "system" if row.text("subtype")?.as_deref() == Some("init") => {
                check_registration(row, allowed)?;
                if let Some(reported) = row.text("model")? {
                    *model = Some(reported);
                }
                ready = true;
            }
            "result" => {
                let kind = row.need("subtype")?;
                if kind != "success" || row.get("is_error").map(raw) != Some("false") {
                    let detail = row
                        .text("result")?
                        .or_else(|| row.get("errors").map(|v| raw(v).to_owned()))
                        .unwrap_or_default();
                    return Err(io::Error::other(format!("Claude {kind} {detail}")));
                }
                if !ready {
                    return Err(bad("unexpected Claude result"));
                }
                let answer = row.need("result")?;
                if display.pending {
                    writeln!(io::stdout().lock(), r#"{{"retire":{}}}"#, display.number)?;
                }
                return Ok(answer);
            }
            kind if persistent && ready => display.receive(kind, row)?,
            _ => (),
        }
    }
    Err(bad("missing Claude result"))
}

pub(super) fn command() -> Command {
    let mut cmd = Command::new(env::var_os("TOUCHSTONE_CLAUDE").unwrap_or_else(|| "claude".into()));
    // Bare mode skips project discovery but cannot use a Claude subscription.
    if env::var_os("ANTHROPIC_API_KEY").is_some_and(|key| !key.is_empty()) {
        cmd.arg("--bare");
    }
    cmd.env("CLAUDE_CODE_ATTRIBUTION_HEADER", "0")
        .env("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1")
        .env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")
        .env("CLAUDE_CODE_ENABLE_CFC", "0")
        .env("ENABLE_TOOL_SEARCH", "false")
        .args([
            "--print",
            "--verbose",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--no-session-persistence",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--setting-sources",
            "",
            "--tools",
            "",
        ]);
    cmd
}

pub(super) fn run(request: &Request<'_>) -> Result<String> {
    let mut cmd = command();
    if request.persistent {
        cmd.arg("--include-partial-messages");
    }
    cmd.args(["--system-prompt", request.system]);
    if let Some(model) = request.model {
        cmd.args(["--model", model]);
    }
    let mut allowed = Vec::new();
    if request.tools {
        for tool in json::parse(&super::tools())?.children() {
            allowed.push(format!("mcp__touchstone__{}", tool.value.need("name")?));
        }
        cmd.args([
            "--mcp-config",
            &config()?,
            "--allowedTools",
            &allowed.join(","),
        ]);
    } else {
        cmd.args(["--disallowedTools", "*"]);
    }
    let text = if request.context.is_empty() {
        quote(request.prompt)
    } else {
        format!(
            r#"[{{"type":"text","text":{}}},{{"type":"text","text":{}}}]"#,
            quote(request.context),
            quote(request.prompt)
        )
    };
    let input = |text: &str| {
        format!(
            r#"{{"type":"user","parent_tool_use_id":null,"client_composed":true,"message":{{"role":"user","content":{text}}}}}"#
        )
    };
    // Start draining frames before writing a large first prompt.
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| io::Error::other(format!("cannot start Claude CLI: {e}")))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let frames = Frames::read(child.stdout.take().expect("piped stdout"));
    let result = (|| {
        let mut line = input(&text);
        let mut ready = false;
        let mut model = None;
        loop {
            writeln!(stdin, "{line}")?;
            let answer = reply(&frames, &allowed, ready, &mut model, request.persistent)?;
            ready = true;
            let Some(prompt) = super::next(request, &answer, model.as_deref())? else {
                return Ok(answer);
            };
            line = input(&quote(&prompt));
        }
    })();
    drop(stdin);
    let _ = child.kill();
    child.wait()?;
    result
}

// Claude sends public text before it says whether a tool follows. A tool
// makes that text commentary. Only a successful result supersedes the
// remaining preview. Keep the block number, never a second transcript.
#[derive(Default)]
struct Display {
    number: usize,
    streaming: bool,
    pending: bool,
}

impl Display {
    fn receive(&mut self, kind: &str, row: Value<'_>) -> Result<()> {
        if row
            .get("parent_tool_use_id")
            .is_some_and(|v| raw(v) != "null")
        {
            return Ok(());
        }
        if kind == "stream_event" {
            let Some(event) = row.get("event") else {
                return Ok(());
            };
            let Some(ty) = event.get("type") else {
                return Ok(());
            };
            if ty.equals_str("content_block_start") {
                self.streaming = false;
                if let Some(block) = event.get("content_block") {
                    self.block("start", block)?;
                }
            } else if ty.equals_str("content_block_delta")
                && let Some(delta) = event.get("delta")
            {
                self.block("delta", delta)?;
            }
        } else if matches!(kind, "assistant" | "user")
            && let Some(content) = row.get("message").and_then(|m| m.get("content"))
        {
            for child in content.children() {
                self.block(kind, child.value)?;
            }
        }
        Ok(())
    }

    fn block(&mut self, source: &str, block: Value<'_>) -> Result<()> {
        let Some(ty) = block.get("type") else {
            return Ok(());
        };
        let assistant = matches!(source, "assistant" | "start");
        if (assistant && ty.equals_str("text") || source == "delta" && ty.equals_str("text_delta"))
            && let Some(text) = block.get("text").filter(|v| !v.equals_str(""))
        {
            if !self.streaming {
                self.number += 1;
            }
            // A completed assistant block corrects its own partial text.
            self.streaming = source != "assistant";
            self.pending = true;
            events::text(
                if self.streaming { "delta" } else { "item" },
                self.number,
                text,
            )?;
        } else if assistant && ty.equals_str("tool_use") {
            self.streaming = false;
            self.pending = false;
            if let (Ok(id), Ok(name), Some(input)) =
                (block.need("id"), block.need("name"), block.get("input"))
                && let Some(name) = name.strip_prefix("mcp__touchstone__")
            {
                events::start(&id, name, input)?;
            }
        } else if source == "user"
            && ty.equals_str("tool_result")
            && let (Ok(id), Some(content)) = (block.need("tool_use_id"), block.get("content"))
        {
            let failed = block.get("is_error").map(raw) == Some("true");
            events::result(&id, failed, content)?;
        }
        Ok(())
    }
}
