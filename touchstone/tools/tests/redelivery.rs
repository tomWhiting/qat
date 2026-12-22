//! Every packet crosses a process restart. Count actual launcher calls.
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
        fs::remove_dir_all(&self.0).expect("remove redelivery fixture");
    }
}

#[test]
fn a_turn_id_dispatches_once() -> io::Result<()> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target")
        .canonicalize()?
        .join(format!("redelivery-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let _fixture = Project(dir.clone());
    let launcher = dir.join("launcher");
    fs::write(
        &launcher,
        "#!/bin/sh\necho \"$1\" >> calls\necho received\n",
    )?;
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700))?;
    let send = |thread: &str, run: &str, text: &str| -> io::Result<String> {
        let mut client = Command::new(env!("CARGO_BIN_EXE_ts"))
            .arg("--stdio")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &dir)
            .env("TOUCHSTONE_AGENT", &launcher)
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        writeln!(
            client.stdin.take().expect("pipe"),
            r#"{{"op":"send","thread":"{thread}","run":"{run}","text":"{text}"}}"#
        )?;
        let out = client.wait_with_output()?;
        assert!(out.status.success());
        String::from_utf8(out.stdout).map_err(io::Error::other)
    };
    let first = send("", "one", "start")?;
    let id = first
        .split_once(r#""thread":""#)
        .expect("session")
        .1
        .split('"')
        .next()
        .expect("id");
    let reply = send(id, "two", "once")?;
    assert!(
        reply.contains("received") && reply.contains(r#""event":"done""#),
        "{reply}"
    );
    assert_eq!(send(id, "two", "once")?, reply);
    assert!(send(id, "two", "changed")?.contains(r#""event":"error""#));
    let root = dir.join(".touchstone/sessions").join(id).join("prime");
    let h = touchstone_history::History::open(&root)?;
    // Publication succeeded, but the client lost the provider's outcome.
    let key = touchstone_history::item_key("lost", "prompt-user", "complete")?;
    h.observed(
        "main",
        &h.tip("main")?,
        "2026/12/19/070000",
        "unconfirmed",
        &format!("Role: user\nObservation: {key}\n"),
    )?;
    assert!(send(id, "lost", "unconfirmed")?.contains("unknown"));
    // Simulate lost publication after a provider could already have acted.
    let lock = h.git_dir().join("index.lock");
    fs::write(&lock, "")?;
    assert!(send(id, "three", "blocked")?.contains(r#""event":"error""#));
    fs::remove_file(lock)?;
    assert!(send(id, "three", "blocked")?.contains("unknown"));
    assert!(send(id, "four", "explicit")?.contains("received"));
    // A failed process start still records the attempted prompt and the
    // failure. Restoring the executable cannot turn replay into dispatch.
    let offline = dir.join("missing");
    fs::rename(&launcher, &offline)?;
    let missing = send(id, "five", "unavailable")?;
    assert!(missing.contains(r#""event":"error""#), "{missing}");
    let key = touchstone_history::item_key("five", "answer", "complete")?;
    let (_, event) = h.find_event(&key)?.expect("recorded launch failure");
    assert!(event.contains("Role: failure"), "{event}");
    fs::rename(&offline, &launcher)?;
    let retry = send(id, "five", "unavailable")?;
    assert!(retry.contains(r#""event":"error""#), "{retry}");
    assert_eq!(
        fs::read_to_string(dir.join("calls"))?,
        "start\nonce\nblocked\nexplicit\n"
    );
    Ok(())
}
