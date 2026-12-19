//! New-thread context is a property of the requesting runtime. Do not read
//! the device daemon's own environment when admitting another project.
use super::quote;
use std::{fmt::Write as _, io, process::Command};

const PROFILE: &str = "ROOST_CODEX_CONTEXT";
const BASE: &str = "ROOST_CODEX_BASE_INSTRUCTIONS";
const DEVELOPER: &str = "ROOST_CODEX_DEVELOPER_INSTRUCTIONS";
const KEYS: [&str; 4] = [PROFILE, BASE, DEVELOPER, "ROOST_CODEX_TOUCHSTONE"];
const LIMIT: usize = 64 * 1024;

// The app server combines per-thread config with other layers. These flags
// reduce supplied context and features, not the underlying access policy.
const MINIMAL: &str = concat!(
    r#","config":{"project_doc_max_bytes":0,"include_permissions_instructions":false,"#,
    r#""include_collaboration_mode_instructions":false,"include_apps_instructions":false,"#,
    r#""include_environment_context":false,"web_search":"disabled","#,
    r#""features":{"shell_tool":false,"view_image":false,"goals":false,"image_generation":false,"#,
    r#""apps":false,"multi_agent":false,"multi_agent_v2":false,"code_mode":false,"#,
    r#""code_mode_only":false,"plugins":false,"memories":false,"tool_search":false,"hooks":false},"#,
    r#""skills":{"include_instructions":false},"tools":{"experimental_request_user_input":{"enabled":false}}}"#
);

/// Standalone launches inherit the caller's environment. Managed launches
/// instead arrive with their exact environment already set on the command.
pub(crate) fn inherit(cmd: &mut Command) {
    for key in KEYS {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
}

pub(crate) fn touchstone(cmd: &Command) -> io::Result<(Option<bool>, bool)> {
    match field(cmd, "ROOST_CODEX_TOUCHSTONE")? {
        None => Ok((None, true)),
        Some("on") => Ok((Some(true), true)),
        Some("off") => Ok((Some(false), false)),
        Some("record") => Ok((Some(true), false)),
        Some("scoped") => Ok((Some(false), true)),
        _ => Err(io::Error::other(
            "ROOST_CODEX_TOUCHSTONE must be on, off, record or scoped",
        )),
    }
}

fn field<'a>(cmd: &'a Command, key: &str) -> io::Result<Option<&'a str>> {
    let Some(raw) = cmd
        .get_envs()
        .find_map(|(k, v)| (k == key).then_some(v).flatten())
    else {
        return Ok(None);
    };
    let value = raw
        .to_str()
        .ok_or_else(|| io::Error::other("Codex context must be UTF-8"))?;
    if value.len() > LIMIT {
        return Err(io::Error::other("Codex instruction exceeds 64 KiB"));
    }
    Ok(Some(value))
}

#[expect(
    clippy::disallowed_types,
    reason = "one pre-encoded suffix per runtime, two inputs of at most 64 KiB each"
)]
pub(crate) fn take(cmd: &mut Command, external: bool) -> io::Result<String> {
    let mut fields = String::new();
    if !external {
        let minimal = match field(cmd, PROFILE)? {
            None | Some("inherit") => false,
            Some("minimal") => true,
            _ => {
                return Err(io::Error::other(
                    "ROOST_CODEX_CONTEXT must be inherit or minimal",
                ));
            }
        };
        for (key, name) in [
            (BASE, "baseInstructions"),
            (DEVELOPER, "developerInstructions"),
        ] {
            if let Some(value) = field(cmd, key)?.or(minimal.then_some("")) {
                let _ = write!(fields, r#","{name}":{}"#, quote(value));
            }
        }
        if minimal {
            fields.push_str(MINIMAL);
        }
    }
    // Only the host needs the launch options. Do not also pass instruction
    // strings through to child processes as environment variables.
    for key in KEYS {
        cmd.env_remove(key);
    }
    Ok(fields)
}
