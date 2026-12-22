//! Exercise Longhand from a shell in a private checkout, with no model calls.
#![cfg(unix)]
#[test]
fn text_and_cli_delegation() {
    let status = std::process::Command::new("python3")
        .args([
            "-IB",
            "tests/longhand.py",
            env!("CARGO_BIN_EXE_longhand"),
            env!("CARGO_BIN_EXE_ts"),
        ])
        .status()
        .expect("offline Longhand fixture");
    assert!(status.success());
}
