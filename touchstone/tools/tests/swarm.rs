//! A shell extension and three assignments through the public CLI, offline.
#![cfg(unix)]

#[test]
fn join_and_assign_a_pinned_group() {
    let status = std::process::Command::new("python3")
        .args(["-IB", "tests/swarm.py", env!("CARGO_BIN_EXE_longhand")])
        .status()
        .expect("offline swarm fixture");
    assert!(status.success());
}
