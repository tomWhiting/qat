//! One Claude Code stream per session. Touchstone supplies the history.
//! Check system/init because the CLI can skip a failed MCP server and exit 0.
use super::{Request, frames::Frames};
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
            .ok_or_else(|| bad("Claude needs a UTF-8 ts path"))?,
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
            "Claude did not register the requested Touchstone tool set",
        ));
    }
    Ok(())
}

fn reply(
    output: &Frames,
    allowed: &[String],
    mut ready: bool,
    model: &mut Option<String>,
) -> Result<String> {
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
                return row.need("result");
            }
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
            let answer = reply(&frames, &allowed, ready, &mut model)?;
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
