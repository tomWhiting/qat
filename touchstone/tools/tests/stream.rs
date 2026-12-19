//! Both providers face the same public client and the same blocked Shell.
#![cfg(unix)]
use std::process::Command;

fn check(provider: &str, mode: &str) {
    let status = Command::new("python3")
        .args([
            "-IB",
            "tests/stream.py",
            env!("CARGO_BIN_EXE_ts"),
            provider,
            mode,
        ])
        .status()
        .expect("start offline client");
    assert!(status.success(), "{provider} streaming: {status}");
}

#[test]
fn watch_codex_work() {
    check("codex", "stream");
}

#[test]
fn watch_claude_work() {
    check("claude", "stream");
}

#[test]
fn follow_recorded_messages_and_agent_answers() {
    for provider in ["codex", "claude"] {
        check(provider, "files");
    }
}
