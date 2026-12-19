//! Drive the real stdio client, provider and history through a gated Git executable.
#![cfg(unix)]
use std::process::Command;

fn check(provider: &str) {
    let status = Command::new("python3")
        .args([
            "-IB",
            "tests/publication.py",
            env!("CARGO_BIN_EXE_ts"),
            provider,
        ])
        .status()
        .expect("start offline client");
    assert!(
        status.success(),
        "{provider} background publication: {status}"
    );
}

#[test]
fn git_can_wait_for_the_reader() {
    check("codex");
}

#[test]
fn claude_can_read_after_startup() {
    check("claude");
}

#[test]
fn launcher_answer_precedes_publication() {
    check("launcher");
}
