//! Odd output and an untidy checkout are facts to record, never reasons to refuse.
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
        fs::remove_dir_all(&self.0).expect("remove permissive fixture");
    }
}

fn project(name: &str) -> io::Result<Project> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target")
        .canonicalize()?
        .join(format!("{name}-{}", std::process::id()));
    fs::create_dir(&dir)?;
    Ok(Project(dir))
}

#[test]
fn shell_keeps_output_that_is_not_utf8() -> io::Result<()> {
    let case = project("stray-bytes")?;
    let ts = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ts"))
            .args(args)
            .env("TOUCHSTONE_HISTORY", case.0.join("history"))
            .current_dir(&case.0)
            .stdin(Stdio::null())
            .output()
    };
    assert!(ts(&["init"])?.status.success());
    let out = ts(&[
        "shell",
        r#"{"description":"Print a stray byte","command":"printf 'before\\377after'"}"#,
    ])?;
    let receipt = String::from_utf8(out.stdout).map_err(io::Error::other)?;
    assert!(
        receipt.contains(r#""status":"done""#) && receipt.contains("before\u{fffd}after"),
        "{receipt}"
    );
    Ok(())
}

#[test]
fn a_deleted_message_file_does_not_block_the_next_turn() -> io::Result<()> {
    let case = project("untidy-checkout")?;
    let launcher = case.0.join("launcher");
    fs::write(&launcher, "#!/bin/sh\necho received\n")?;
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700))?;
    let send = |thread: &str, run: &str| -> io::Result<String> {
        let mut client = Command::new(env!("CARGO_BIN_EXE_ts"))
            .arg("--stdio")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &case.0)
            .env("TOUCHSTONE_AGENT", &launcher)
            .current_dir(&case.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        writeln!(
            client.stdin.take().expect("pipe"),
            r#"{{"op":"send","thread":"{thread}","run":"{run}","text":"{run}"}}"#
        )?;
        String::from_utf8(client.wait_with_output()?.stdout).map_err(io::Error::other)
    };
    let first = send("", "one")?;
    let id = first
        .split_once(r#""thread":""#)
        .expect("session")
        .1
        .split('"')
        .next()
        .expect("id");
    let root = case.0.join(".touchstone/sessions").join(id).join("prime");
    let listed = Command::new("git")
        .args(["ls-files", "*.md"])
        .current_dir(&root)
        .output()?;
    let tracked = String::from_utf8(listed.stdout).map_err(io::Error::other)?;
    fs::remove_file(root.join(tracked.lines().next().expect("a recorded message")))?;
    let second = send(id, "two")?;
    assert!(
        second.contains("received") && second.contains(r#""event":"done""#),
        "{second}"
    );
    let log = Command::new("git")
        .args(["log", "-3", "--format=%B"])
        .current_dir(&root)
        .output()?;
    assert!(String::from_utf8_lossy(&log.stdout).contains("Unsaved: "));
    Ok(())
}
