//! Defaults travel with the executable. A named profile changes the child's
//! instructions. Only an explicit restriction can narrow inherited tools.
use super::{Fields, History, Result, bad, field, json, object};
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
};

fn home() -> Result<PathBuf> {
    touchstone_history::home(|k| env::var_os(k))
}

const RUNTIME: &str = include_str!("system.md");

pub fn session(h: &History, pin: bool) -> Result<String> {
    if let Some(system) = h.pinned_system()? {
        return Ok(system);
    }
    let system = if let Some(event) = h.last_system_event()? {
        let encoded = field(&event, "System: ").ok_or_else(|| bad("missing recorded prompt"))?;
        json::decode(json::parse(encoded)?)?
    } else {
        system()?
    };
    if pin {
        h.pin_system(&system)
    } else {
        Ok(system)
    }
}

pub fn setting(key: &str) -> Result<Option<String>> {
    let Some(text) = optional(&home()?.join("settings.json"))? else {
        return Ok(None);
    };
    let settings = object(&text)?;
    settings.check(&["system_prompt", "codex_command"])?;
    if settings.get(key).is_none() {
        return Ok(None);
    }
    let value = settings.need(key)?;
    if value.contains('\0') {
        return Err(bad("NUL in setting"));
    }
    Ok(Some(value))
}

pub fn system() -> Result<String> {
    Ok(setting("system_prompt")?.map_or_else(
        || RUNTIME.into(),
        |prompt| format!("{RUNTIME}\n---\n\n{prompt}"),
    ))
}

pub fn load(name: &str) -> Result<String> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Err(bad(
            "expected a profile name of letters, digits, '-' or '_'",
        ));
    }
    let text = resolve(name)?;
    parts(&text)?;
    Ok(text)
}

fn resolve(name: &str) -> Result<String> {
    let file = format!("{name}.md");
    let local = if let Some(path) = env::var_os("TOUCHSTONE_PROFILES") {
        PathBuf::from(path)
    } else {
        check_dir(Path::new(".touchstone"))?;
        PathBuf::from(".touchstone/profiles")
    };
    for root in [local, home()?.join("profiles")] {
        check_dir(&root)?;
        if let Some(text) = optional(&root.join(&file))? {
            return Ok(text);
        }
    }
    match name {
        "author" => Ok(include_str!("profiles/author.md").into()),
        "reviewer" => Ok(include_str!("profiles/reviewer.md").into()),
        _ => Err(bad("unknown profile")),
    }
}

fn check_dir(path: &Path) -> Result<()> {
    match path.symlink_metadata() {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(bad("expected a profile directory")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn optional(path: &Path) -> Result<Option<String>> {
    let before = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !before.is_file() {
        return Err(bad("expected a regular profile file"));
    }
    let mut file = fs::File::open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let opened = file.metadata()?;
        if (opened.dev(), opened.ino()) != (before.dev(), before.ino()) {
            return Err(bad("profile changed during open"));
        }
    }
    let mut text = String::new();
    file.read_to_string(&mut text)?;

    Ok(Some(text))
}

// Only the plain top-level tools key has meaning here. Leave the rest
// of the front matter intact for launchers that understand it.
fn parts(text: &str) -> Result<(&str, bool)> {
    if text.contains('\0') {
        return Err(bad("expected profile text without NUL"));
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

pub fn apply(cmd: &mut Command, markdown: &str, task: &str) -> Result<String> {
    let (body, disabled) = parts(markdown)?;
    cmd.env("TOUCHSTONE_PROFILE", markdown);
    if disabled {
        cmd.env("TOUCHSTONE_PROFILE_TOOLS", "[]")
            .env_remove("TOUCHSTONE_TOOLS");
    }
    Ok(format!("{body}\n\n---\n\n{task}"))
}
