//! Full Touchstone session and MCP subprocess. Only Claude itself is a fixture.
#![cfg(unix)]
use std::{
    fs, io,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Stdio},
};

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove Claude fixture");
    }
}

impl Project {
    fn new() -> io::Result<Self> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .canonicalize()?
            .join(format!("claude-{}", std::process::id()));
        fs::create_dir(&root)?;
        let project = Self(root);
        let cli = project.0.join("fake-claude");
        fs::write(&cli, include_str!("claude_fixture.py"))?;
        fs::set_permissions(cli, fs::Permissions::from_mode(0o700))?;
        Ok(project)
    }

    fn send(&self, text: &str, tools: bool, thread: &str) -> io::Result<String> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ts"));
        cmd.current_dir(&self.0)
            .env_clear()
            .env("HOME", &self.0)
            .env("PATH", "/usr/bin:/bin")
            .env("TOUCHSTONE_HOME", self.0.join("home"))
            .env("TOUCHSTONE_PROVIDER", "claude")
            .env("TOUCHSTONE_MODEL", "haiku")
            .env("TOUCHSTONE_CLAUDE", self.0.join("fake-claude"))
            .env("ANTHROPIC_API_KEY", "fixture-key-only")
            .env("PYTHONDONTWRITEBYTECODE", "1");
        if !tools {
            cmd.env("TOUCHSTONE_PROFILE_TOOLS", "[]");
        }
        let run = if thread.is_empty() {
            "first"
        } else {
            cmd.env("TEST_BACKPRESSURE", "1");
            "again"
        };
        let mut child = cmd
            .arg("--stdio")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        writeln!(
            child.stdin.take().expect("input"),
            r#"{{"op":"send","text":"{text}","run":"{run}","thread":"{thread}"}}"#
        )?;
        let out = child.wait_with_output()?;
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(String::from_utf8(out.stdout).expect("events"))
    }
}

#[test]
fn claude_handoff_checks_registration_and_the_actual_mcp_tools() -> io::Result<()> {
    let p = Project::new()?;
    let normal = p.send("/literal @plan", true, "")?;
    assert!(
        normal.contains("reply from Claude") && normal.contains(r#""event":"done""#),
        "{normal}"
    );
    let thread = fs::read_dir(p.0.join("home/sessions"))?
        .next()
        .expect("new session")?
        .file_name();
    let resumed = p.send(
        &"again".repeat(30000),
        true,
        thread.to_str().expect("session id"),
    )?;
    assert!(resumed.contains("reply from Claude"), "{resumed}");
    let disabled = p.send("restricted", false, "")?;
    assert!(disabled.contains("reply from Claude"), "{disabled}");
    for case in ["missing tools", "failure"] {
        let bad = p.send(case, true, "")?;
        if case == "failure" {
            assert!(bad.contains(r#""status":"failed""#) && bad.contains("… [clipped]"));
            assert!(bad.len() < 34 * 1024);
            assert!(
                bad.contains("unfinished") && !bad.contains(r#""id":"answer""#),
                "{bad}"
            );
        }
        assert!(
            bad.contains(r#""event":"error""#) && !bad.contains(r#""event":"done""#),
            "{bad}"
        );
    }
    Ok(())
}
