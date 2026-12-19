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
if test "${TOUCHSTONE_PROFILE_TOOLS-}" = "[]"; then
  test -z "${TOUCHSTONE_TOOLS-}"
else
  test -x "$TOUCHSTONE_TOOLS"
fi
printf %s "${TOUCHSTONE_PROFILE-}" > markdown
printf %s "$TOUCHSTONE_SYSTEM_PROMPT" > prompt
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
            .env("TOUCHSTONE_AGENT", self.0.join("launcher"))
            .env_remove("TOUCHSTONE_PROFILES")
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

#[test]
fn profile_stays_with_the_child() -> io::Result<()> {
    let case = Case::new("scoped")?;
    let file = case.0.join(".touchstone/profiles/editor.md");
    let text = "---\r\nname: editor\r\ntools: []\r\n---\r\nprivate instructions\r\n";
    fs::write(&file, text)?;
    let h = History::open(&case.0.join("prime"))?;
    for (name, expected, body, tools) in [
        ("editor", text, "private instructions\r\n", "[]"),
        ("plain", "Just words.", "Just words.", ""),
        (
            "author",
            include_str!("../profiles/author.md"),
            "Write the requested document",
            "[]",
        ),
        (
            "reviewer",
            include_str!("../profiles/reviewer.md"),
            "Compare the supplied work",
            "[]",
        ),
        ("", "", "", ""),
    ] {
        let profile = if name.is_empty() {
            String::new()
        } else {
            format!(r#","profile":"{name}""#)
        };
        let args = format!(
            r#"{{"description":"Run local fixture","prompt":"Inspect the evidence"{profile}}}"#
        );
        let mut cmd = case.command("agent", &args);
        if name == "plain" {
            fs::write(case.0.join("plain.md"), expected)?;
            cmd.env("TOUCHSTONE_PROFILES", &case.0);
        }
        let receipt = response(&mut cmd)?;
        if name == "editor" {
            fs::write(&file, "New instructions")?;
        }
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
        let visit = response(&mut case.command(
            "follow",
            &format!(r#"{{"description":"Read the outcome","ref":"{id}"}}"#),
        ))?;
        assert!(visit.contains("received"), "{visit}");
        let read = |path: &str| fs::read_to_string(case.0.join(path));
        assert_eq!(read("markdown")?, expected);
        assert_eq!(read("tools")?, tools);
        let prompt = read("prompt")?;
        assert!(
            !prompt.trim().is_empty() && prompt.starts_with(body) && !prompt.contains("inherited")
        );
        if name == "editor" {
            assert_eq!(prompt, body);
            let linked = History::linked(&PathBuf::from(read("location")?))?;
            assert!(
                linked
                    .description(&linked.tip(linked.branch())?)?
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
    fs::write(root.join("large.md"), "a".repeat(16385))?;
    fs::write(root.join("broken.md"), "---\ntools: []\nNo delimiter")?;
    fs::write(root.join("empty.md"), "---\nname: empty\n---\n  ")?;
    fs::write(
        root.join("duplicate.md"),
        "---\ntools: []\ntools: []\n---\nx",
    )?;
    for name in [
        "../outside",
        "link",
        "large",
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
