//! Real CLI and Git, with a local executable standing in for the agent.
#![cfg(unix)]
use lodestone_json::Value;
use std::{
    fs, io,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use touchstone_history::History;

struct Case(PathBuf);
impl Drop for Case {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove fixture");
    }
}
impl Case {
    fn new(label: &str) -> io::Result<Self> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .canonicalize()?
            .join(format!("profile-{label}-{}", std::process::id()));
        fs::create_dir(&root)?;
        let case = Self(root);
        History::create(&case.0.join("prime"))?;
        fs::create_dir_all(case.0.join(".touchstone/profiles"))?;
        let fixture = case.0.join("launcher");
        fs::write(
            &fixture,
            r#"#!/bin/sh
set -eu
test -z "${TS_PENDING_PROFILE-}"
test -z "${LONGHAND-}"
if test "${TOUCHSTONE_PROFILE_TOOLS-}" = "[]"; then
  test -z "${TOUCHSTONE_TOOLS-}"
else
  test -x "$TOUCHSTONE_TOOLS"
  "$TOUCHSTONE_TOOLS" shell '{"description":"Check the inherited shell","command":"test -f \"$TOUCHSTONE_HISTORY/.git\""}' | grep -q '"status":"done"'

fi
printf %s "${TOUCHSTONE_PROFILE-}" > markdown
printf %s "$TOUCHSTONE_SYSTEM_PROMPT" > prompt
printf %s "$1" > input
printf %s "${TOUCHSTONE_PROFILE_TOOLS-}" > tools
printf %s "$TOUCHSTONE_HISTORY" > location
printf received
"#,
        )?;
        fs::set_permissions(fixture, fs::Permissions::from_mode(0o700))?;
        Ok(case)
    }
    fn command(&self, tool: &str, args: &str) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ts"));
        cmd.current_dir(&self.0)
            .env("TOUCHSTONE_HISTORY", self.0.join("prime"))
            .env("TOUCHSTONE_HOME", self.0.join("home"))
            .env("TOUCHSTONE_AGENT", self.0.join("launcher"))
            .env_remove("TOUCHSTONE_PROFILES")
            .env("LONGHAND", "parent CLI")
            .env("TOUCHSTONE_PROFILE", "inherited instructions")
            .env("TOUCHSTONE_PROFILE_TOOLS", "inherited tools")
            .args([tool, args])
            .stdin(Stdio::null());
        cmd
    }
}

fn response(cmd: &mut Command) -> io::Result<String> {
    let out = cmd.output()?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(Value::parse(&out.stdout).is_ok());
    let text = String::from_utf8(out.stdout).expect("JSON");
    assert!(!text.contains("private instructions"), "{text}");
    Ok(text)
}

fn completed<'a>(h: &History, receipt: &'a str) -> io::Result<&'a str> {
    let id = Value::parse(receipt.as_bytes())
        .expect("receipt")
        .children()
        .find(|e| e.key.expect("key").equals_str("ref"))
        .expect("reference")
        .value;
    let id = std::str::from_utf8(id.raw())
        .expect("ref")
        .trim_matches('"');
    let deadline = Instant::now() + Duration::from_secs(10);
    while h.find_event(&format!("tool-{id}"))?.is_none() {
        assert!(Instant::now() < deadline, "missing outcome {id}");
        std::thread::sleep(Duration::from_millis(15));
    }
    Ok(id)
}

#[test]
fn profile_stays_with_the_child() -> io::Result<()> {
    let case = Case::new("scoped")?;
    let file = case.0.join(".touchstone/profiles/editor.md");
    let text = "---\r\nname: editor\r\ntools: []\r\n---\r\nprivate instructions\r\n";
    fs::write(&file, text)?;
    let h = History::open(&case.0.join("prime"))?;
    let central = case.0.join("home/profiles");
    fs::create_dir_all(&central)?;
    fs::write(
        case.0.join("home/settings.json"),
        r#"{"system_prompt":"From settings"}"#,
    )?;
    let long = "Global critic".repeat(1500);
    fs::write(central.join("critic.md"), &long)?;
    for (name, expected, body, tools) in [
        ("editor", text, "private instructions\r\n", "[]"),
        ("plain", "Just words.", "Just words.", ""),
        (
            "author",
            include_str!("../profiles/author.md"),
            "Write the requested document",
            "",
        ),
        (
            "reviewer",
            include_str!("../profiles/reviewer.md"),
            "Compare the supplied work",
            "",
        ),
        ("critic", long.as_str(), long.as_str(), ""),
        ("author", "Global author", "Global author", ""),
        ("author", "Project author", "Project author", ""),
        ("reviewer", "Restricted", "Restricted", "[]"),
        ("", "", "Inspect the evidence", ""),
    ] {
        let profile = match name {
            "" => String::new(),
            _ => format!(r#","profile":"{name}""#),
        };
        let args = format!(
            r#"{{"description":"Run local fixture","prompt":"Inspect the evidence"{profile}}}"#
        );
        let mut cmd = case.command("agent", &args);
        if name == "plain" {
            fs::write(case.0.join("plain.md"), expected)?;
            cmd.env("TOUCHSTONE_PROFILES", &case.0);
        }
        match expected {
            "Global author" => fs::write(central.join("author.md"), expected)?,
            "Project author" => fs::write(case.0.join(".touchstone/profiles/author.md"), expected)?,
            "Restricted" => {
                fs::write(central.join("reviewer.md"), expected)?;
                cmd.env("TOUCHSTONE_PROFILE_TOOLS", "[]");
            }
            _ => (),
        }
        let receipt = response(&mut cmd)?;
        if name == "editor" {
            fs::write(&file, "New instructions")?;
            fs::write(case.0.join("home/settings.json"), "invalid after launch")?;
        }
        let id = completed(&h, &receipt)?;
        let visit = response(&mut case.command(
            "follow",
            &format!(r#"{{"description":"Read the outcome","ref":"{id}"}}"#),
        ))?;
        assert!(visit.contains("received"), "{visit}");
        let read = |path: &str| fs::read_to_string(case.0.join(path));
        assert_eq!(read("markdown")?, expected);
        assert_eq!(read("tools")?, tools);
        assert_eq!(
            read("prompt")?,
            format!("{}\n---\n\nFrom settings", include_str!("../system.md"))
        );
        let input = read("input")?;
        assert!(input.starts_with(body));
        if name.is_empty() {
            assert_eq!(input, "Inspect the evidence");
        } else {
            assert!(input.ends_with("\n\n---\n\nInspect the evidence"));
        }
        if name == "editor" {
            let linked = History::linked(&PathBuf::from(read("location")?))?;
            assert!(
                linked
                    .description(
                        linked
                            .messages(0)?
                            .lines()
                            .nth(1)
                            .expect("task")
                            .split_once(':')
                            .expect("pin")
                            .0
                    )?
                    .contains("private instructions")
            );
            assert!(!h.description(id)?.contains("private instructions"));
        }
    }
    Ok(())
}

#[test]
fn reject_unsafe_or_malformed_before_launch() -> io::Result<()> {
    let case = Case::new("reject")?;
    let root = case.0.join(".touchstone/profiles");
    fs::write(case.0.join(".touchstone/outside.md"), "not a profile")?;
    symlink("../outside.md", root.join("link.md"))?;

    fs::write(root.join("broken.md"), "---\ntools: []\nNo delimiter")?;
    fs::write(root.join("empty.md"), "---\nname: empty\n---\n  ")?;
    fs::write(
        root.join("duplicate.md"),
        "---\ntools: []\ntools: []\n---\nx",
    )?;
    for name in [
        "../outside",
        "link",
        "broken",
        "empty",
        "duplicate",
        "missing",
    ] {
        let args = format!(
            r#"{{"description":"Refuse this profile","prompt":"test","profile":"{name}"}}"#
        );
        assert!(
            !case.command("agent", &args).output()?.status.success(),
            "{name}"
        );
    }
    assert!(!case.0.join("markdown").exists());
    Ok(())
}

#[test]
fn settings_and_session_home_are_independent_of_the_client() -> io::Result<()> {
    let case = Case::new("home")?;
    let run = |op: &str| {
        Command::new(env!("CARGO_BIN_EXE_ts"))
            .current_dir(&case.0)
            .env("HOME", &case.0)
            .env_remove("TOUCHSTONE_HOME")
            .env_remove("TOUCHSTONE_HISTORY")
            .arg(op)
            .output()
    };
    let root = case.0.join(".touchstone");
    assert_eq!(
        String::from_utf8_lossy(&run("--prompt")?.stdout).trim(),
        include_str!("../system.md").trim()
    );
    let file = root.join("settings.json");
    for invalid in [
        r#"{"system_prompt":null}"#,
        r#"{"system_prompt":""}"#,
        r#"{"system_prompt":"a","system_prompt":"b"}"#,
        "{",
    ] {
        fs::write(&file, invalid)?;
        assert!(!run("--prompt")?.status.success());
    }
    fs::write(&file, r#"{"system_prompt":"Root override"}"#)?;
    assert_eq!(
        run("--prompt")?.stdout,
        format!("{}\n---\n\nRoot override\n", include_str!("../system.md")).as_bytes()
    );
    let first = run("init")?;
    assert!(first.status.success());
    let path = PathBuf::from(String::from_utf8_lossy(&first.stdout).trim());
    assert!(path.starts_with(root.join("sessions")));
    let id = path
        .parent()
        .expect("session ID in checkout path")
        .file_name()
        .expect("session ID in checkout path")
        .to_str()
        .expect("session ID in checkout path");
    let history = touchstone_history::resume(&root.join("sessions"), id, &case.0)?;
    assert_eq!(history.root(), path);
    assert!(touchstone_history::resume(&root.join("sessions"), id, &root).is_err());
    assert_ne!(first.stdout, run("init")?.stdout);
    Ok(())
}

#[test]
fn recover_pre_pin_session_without_reading_new_settings() -> io::Result<()> {
    let case = Case::new("older")?;
    let h = History::open(&case.0.join("prime"))?;
    h.observed(
        "main",
        &h.tip("main")?,
        "2026/12/19/120001",
        "first",
        "Role: user\nObservation: complete-01-02\nSystem: \"old\\nroot\"\n",
    )?;
    h.event("main", &h.tip("main")?, "System: \"unrelated\"\n")?;
    let preview = case.command("--prompt", "").output()?;
    assert!(preview.status.success());
    assert_eq!(preview.stdout, b"old\nroot\n");
    assert_eq!(h.pinned_system()?, None);
    let receipt=response(&mut case.command("agent",r#"{"description":"Review from old session","prompt":"Inspect the evidence","profile":"reviewer"}"#))?;
    completed(&h, &receipt)?;
    assert_eq!(fs::read_to_string(case.0.join("prompt"))?, "old\nroot");
    assert_eq!(h.pinned_system()?.as_deref(), Some("old\nroot"));
    Ok(())
}
