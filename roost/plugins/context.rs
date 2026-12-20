//! Explicit per-runtime context. Leave ordinary Claude startup untouched.
//! The adapter launches a separate CLI for each worker, including discovery.
use std::{env, io, process::Command};

const MODE: &str = "ROOST_CLAUDE_CONTEXT";
const PROMPT: &str = "ROOST_CLAUDE_SYSTEM_PROMPT";
const TOOLS: &str = "ROOST_CLAUDE_TOOLS";

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[expect(
    clippy::disallowed_types,
    reason = "three bounded options for the current CLI process"
)]
fn read(key: &str) -> io::Result<Option<String>> {
    match env::var(key) {
        Ok(text) if text.len() <= 65536 => Ok(Some(text)),
        Err(env::VarError::NotPresent) => Ok(None),
        _ => Err(invalid(
            "Claude context options must be UTF-8 and at most 64 KiB each",
        )),
    }
}

pub(super) fn apply(cmd: &mut Command) -> io::Result<()> {
    let mode = read(MODE)?;
    let prompt = read(PROMPT)?;
    let tools = read(TOOLS)?;
    let minimal = match mode.as_deref() {
        None | Some("inherit") => false,
        Some("minimal") => {
            cmd.arg("--safe-mode");
            true
        }
        Some("bare") => {
            cmd.arg("--bare");
            true
        }
        _ => {
            return Err(invalid(
                "ROOST_CLAUDE_CONTEXT must be inherit, minimal or bare",
            ));
        }
    };
    if minimal {
        // Claude otherwise adds DeferredToolPlaceholder even for a single
        // explicitly requested tool. A minimal worker has no MCP search.
        cmd.env("ENABLE_TOOL_SEARCH", "false");
        cmd.args([
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--setting-sources",
            "",
        ]);
    }
    let default = minimal.then_some("");
    if let Some(value) = prompt.as_deref().or(default) {
        cmd.args(["--system-prompt", value]);
    }
    if let Some(value) = tools.as_deref().or(default) {
        if !value.is_empty()
            && (value.len() > 4096
                || value.split(',').any(|name| {
                    name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                }))
        {
            return Err(invalid(
                "ROOST_CLAUDE_TOOLS expects comma-separated tool names or an empty string",
            ));
        }
        cmd.args(["--tools", value]);
    }
    for key in [MODE, PROMPT, TOOLS] {
        cmd.env_remove(key);
    }
    Ok(())
}
