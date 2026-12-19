//! The launcher receives one frozen Markdown profile. It owns enforcement
//! of the tool policy and any harness-specific metadata.
use super::{Result, bad};
use std::{env, fs, io::Read, path::PathBuf, process::Command};

const LIMIT: usize = 16 * 1024;

pub fn load(name: &str) -> Result<String> {
    let text = match name {
        "author" => include_str!("profiles/author.md").into(),
        "reviewer" => include_str!("profiles/reviewer.md").into(),
        _ => local(name)?,
    };
    parts(&text)?;
    Ok(text)
}

fn local(name: &str) -> Result<String> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Err(bad(
            "expected a profile name of 1–64 letters, digits, '-' or '_'",
        ));
    }
    let root = if let Some(path) = env::var_os("TOUCHSTONE_PROFILES") {
        PathBuf::from(path)
    } else {
        if !fs::symlink_metadata(".touchstone")?.is_dir() {
            return Err(bad("expected a local .touchstone directory"));
        }
        PathBuf::from(".touchstone/profiles")
    };
    if !root.symlink_metadata()?.is_dir() {
        return Err(bad("expected a profile directory"));
    }
    let path = root.join(format!("{name}.md"));
    let before = path.symlink_metadata()?;
    if !before.is_file() {
        return Err(bad("expected a regular profile file"));
    }
    let file = fs::File::open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let opened = file.metadata()?;
        if (opened.dev(), opened.ino()) != (before.dev(), before.ino()) {
            return Err(bad("profile changed during open"));
        }
    }
    let mut text = String::new();
    file.take(LIMIT as u64 + 1).read_to_string(&mut text)?;
    Ok(text)
}

// Only the plain top-level tools key has meaning here. Leave the rest
// of the front matter intact for launchers that understand it.
fn parts(text: &str) -> Result<(&str, bool)> {
    if text.len() > LIMIT || text.contains('\0') {
        return Err(bad("expected at most 16 KiB of profile text without NUL"));
    }
    let mut body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut disabled = false;
    if body
        .lines()
        .next()
        .is_some_and(|line| line.trim_end() == "---")
    {
        body = body.split_once('\n').map_or("", |(_, rest)| rest);
        loop {
            let (line, rest) = body
                .split_once('\n')
                .ok_or_else(|| bad("missing profile delimiter or body"))?;
            body = rest;
            if line.trim_end() == "---" {
                break;
            }
            if let Some((key, value)) = line.split_once(':')
                && key.trim_end() == "tools"
            {
                if disabled || value.trim() != "[]" {
                    return Err(bad("omit tools or use one tools: [] entry"));
                }
                disabled = true;
            }
        }
    }
    if body.trim().is_empty() {
        return Err(bad("empty profile instructions"));
    }
    Ok((body, disabled))
}

pub fn apply(cmd: &mut Command, markdown: &str) -> Result<()> {
    let (body, disabled) = parts(markdown)?;
    cmd.env("TOUCHSTONE_PROFILE", markdown)
        .env("TOUCHSTONE_SYSTEM_PROMPT", body);
    if disabled {
        cmd.env("TOUCHSTONE_PROFILE_TOOLS", "[]")
            .env_remove("TOUCHSTONE_TOOLS");
    } else {
        cmd.env_remove("TOUCHSTONE_PROFILE_TOOLS");
    }
    Ok(())
}
