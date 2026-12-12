//! The fixture runs the built command in a private foreground process group.

#[cfg(any(
    target_os = "macos",
    all(
        target_os = "linux",
        any(target_arch = "aarch64", target_arch = "x86_64")
    )
))]
#[test]
fn pager_on_a_controlling_terminal() {
    for script in [
        "tests/pager.py",
        "tests/search.py",
        "tests/table.py",
        "tests/records.py",
        "tests/pretty.py",
        "tests/detail.py",
    ] {
        let status = std::process::Command::new("python3")
            .args(["-IB", script, env!("CARGO_BIN_EXE_qat")])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status()
            .expect("run the Python 3.11+ PTY fixture");
        assert!(status.success(), "{script} failed with {status}");
    }
}
