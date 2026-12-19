//! A launcher runs in the project. The same contract applies at the root
//! and on worker branches. Keep prompts and replies where Shell can read them.
use super::{History, Result, bad, profile, quote, records};
use std::{env, fmt::Write as _, process::Command};

pub fn launcher(h: &History, system: &str) -> Result<Command> {
    let mut cmd = match env::var_os("TOUCHSTONE_AGENT") {
        Some(path) => Command::new(path),
        None => Command::new(env::current_exe()?),
    };
    cmd.env("TOUCHSTONE_HISTORY", h.root())
        .env("TOUCHSTONE_SYSTEM_PROMPT", system)
        .env_remove("TS_PENDING_SYSTEM")
        .env_remove("TS_PENDING_PROFILE")
        .env_remove("TOUCHSTONE_PROFILE");
    if env::var("TOUCHSTONE_PROFILE_TOOLS").as_deref() == Ok("[]") {
        cmd.env_remove("TOUCHSTONE_TOOLS");
    } else {
        cmd.env_remove("TOUCHSTONE_PROFILE_TOOLS")
            .env("TOUCHSTONE_TOOLS", env::current_exe()?);
    }
    Ok(cmd)
}

pub fn message(h: &History, role: &str, body: &str, extra: &str) -> Result<()> {
    let stamp = touchstone_history::stamp(0)?;
    let path = h.post(&stamp, body)?;
    record(h, &path, role, body, extra)
}

pub fn record(h: &History, path: &str, role: &str, body: &str, extra: &str) -> Result<()> {
    let _guard = records::lock(h)?;
    h.commit_post(
        &h.tip(h.branch())?,
        path,
        body,
        &format!("Role: {role}\n{extra}"),
    )?;
    // A worker may never have another turn. Keep its observed Markdown
    // edits on its own branch before reporting completion. The reply is
    // already recorded, so an edit that cannot be captured stays on disk.
    if role == "assistant" {
        let _ = h.saves();
    }
    Ok(())
}

pub fn assignment(
    h: &History,
    id: &str,
    task: &str,
    name: Option<&str>,
    selected: bool,
) -> Result<(Command, String)> {
    let system =
        env::var("TS_PENDING_SYSTEM").map_err(|_| bad("missing assigned system prompt"))?;
    let mut cmd = launcher(h, &system)?;
    let mut facts = format!("Assignment: {id}\nSystem: {}\n", quote(&system));
    let input = if let Some(name) = name {
        let markdown =
            env::var("TS_PENDING_PROFILE").map_err(|_| bad("missing assigned profile"))?;
        let _ = writeln!(facts, "Name: {name}\nProfile: {}", quote(&markdown));
        profile::apply(&mut cmd, &markdown, task)?
    } else {
        task.to_owned()
    };
    let stdin = super::provider::prepare(&mut cmd, h, &input, selected, &mut facts)?;
    message(h, "user", &input, &facts)?;
    Ok((cmd, stdin))
}
