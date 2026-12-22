//! Exercise the real Roost bridge against a separate, offline Touchstone binary.
#![cfg(target_os = "macos")]
use roost_core::{
    data::catalog::Kind,
    model::{Action, Reference, Room},
};
use roost_providers::transport;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::sync_channel,
    thread,
    time::Duration,
};

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("private project");
    }
}

const WAIT: Duration = Duration::from_secs(15);

#[test]
#[ignore = "run just check-responses-touchstone with the pipe-only ts fixture"]
fn pick_stream_and_keep() -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target")
        .canonicalize()?
        .join(format!("roost-responses-{}", std::process::id()));
    fs::create_dir(&path)?;
    let project = Project(path);
    let folder = project.0.join(".touchstone/chatgpt");
    fs::create_dir_all(&folder)?;
    let session = folder.join("session.json");
    fs::write(
        &session,
        r#"{"access":"fixture-access","scope":"chatgpt.tokens.use.direct","expires":4102444800}"#,
    )?;
    fs::set_permissions(&session, fs::Permissions::from_mode(0o600))?;
    fs::write(
        folder.join("models.json"),
        r#"[{"slug":"test","display_name":"Test","visibility":"list"}]"#,
    )?;
    let peer = project.0.join("peer");
    fs::write(
        &peer,
        r#"#!/bin/sh
set -eu
cat >request
cat <<'EVENTS'
data: {"type":"response.output_text.delta","item_id":"m","delta":"preview"}

data: {"type":"response.completed","response":{"id":"resp_1","status":"completed","model":"resolved","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"durable answer"}]}],"usage":{"input_tokens":12,"input_tokens_details":{"cached_tokens":7},"output_tokens":3}}}

EVENTS
"#,
    )?;
    fs::set_permissions(&peer, fs::Permissions::from_mode(0o700))?;
    let mut cmd = Command::new(std::env::var("TOUCHSTONE_TS")?);
    cmd.arg("--stdio")
        .env_clear()
        .current_dir(&project.0)
        .env("HOME", &project.0)
        .env("PATH", "/usr/bin:/bin")
        .env("TOUCHSTONE_RESPONSES_FIXTURE", peer);
    let (mut provider, mut process, reader) = transport::launch_in(cmd, true)?;
    let (tx, rx) = sync_channel(1);
    let drain = thread::spawn(move || {
        transport::read(reader, |line| {
            tx.send(line.to_owned()).map_err(|_| "closed".into())
        })
    });
    let mut rooms = [Room::default()];
    let (tx, choices) = sync_channel(1);
    provider.discover(&rooms[0], 0, Kind::Model, tx)?;
    provider.event(&mut rooms, &rx.recv_timeout(WAIT)?)?;
    let choices = choices.recv_timeout(WAIT)??;
    rooms[0].selected = Some(
        choices
            .find("responses/test")
            .expect("Responses entry")
            .id
            .clone(),
    );
    provider.act(&mut rooms, 0, Action::Send("hello"))?;
    let run = rooms[0].turn.clone();
    let mut view = String::new();
    let mut preview = false;
    while !rooms[0].turn.is_empty() {
        provider.event(&mut rooms, &rx.recv_timeout(WAIT)?)?;
        view.clear();
        rooms[0].emit(&mut view, 0, false, false);
        preview |= view.contains("preview");
    }
    assert!(preview, "{view:?}");
    assert!(
        view.contains("durable answer") && !view.contains("preview"),
        "{view:?}"
    );
    assert_eq!(rooms[0].model, "responses/test");
    assert_eq!(rooms[0].resolved, "resolved");
    assert_eq!(rooms[0].usage, "12 in · 7 cached · 3 out");
    let (tx, kept) = sync_channel(1);
    provider.reference(
        &rooms[0],
        0,
        Reference {
            action: "keep",
            argument: "",
            latest: Some(&run),
            selection: &[],
        },
        tx,
    )?;
    provider.event(&mut rooms, &rx.recv_timeout(WAIT)?)?;
    let binding = kept.recv_timeout(WAIT)??;
    assert!(binding.starts_with("Kept "), "{binding}");
    provider.shutdown();
    assert_eq!(
        rx.recv_timeout(WAIT),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
    );
    drain.join().expect("bridge reader")?;
    assert!(process.0.wait()?.success());
    Ok(())
}
