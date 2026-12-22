//! Exercise the actual native requests, not just the assignment metadata.
#![cfg(unix)]
use std::process::Command;

fn check(parent: &str) {
    let status = Command::new("python3")
        .args([
            "-IB",
            "tests/agent_routes.py",
            env!("CARGO_BIN_EXE_ts"),
            parent,
        ])
        .status()
        .expect("offline route fixture");
    assert!(status.success(), "{parent}: {status}");
}

#[test]
fn switch_without_inheriting_a_foreign_model() {
    check("codex");
}

#[cfg(all(target_os = "macos", feature = "responses-fixture"))]
#[test]
fn delegate_between_responses_and_claude() {
    check("responses");
    check("claude");
}
