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

/// Native and supervised examples use the same foreground fixture.
#[cfg(any(
    target_os = "macos",
    all(
        target_os = "linux",
        any(target_arch = "aarch64", target_arch = "x86_64")
    )
))]
#[test]
fn examples_on_a_controlling_terminal() {
    // Cargo names no path for another package's example. A private target
    // directory avoids waiting on the lock of the build running this test.
    let target = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("terminal-examples");
    let built = std::process::Command::new(env!("CARGO"))
        .args(["build", "--quiet", "--locked", "-p", "qat-terminal"])
        .args(["--examples", "--target-dir"])
        .arg(&target)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .expect("build the terminal examples");
    assert!(
        built.success(),
        "terminal examples build failed with {built}"
    );
    for example in ["byte", "prompt", "scratch"] {
        let status = std::process::Command::new("python3")
            .args(["-IB", &format!("tests/{example}.py")])
            .arg(target.join("debug/examples").join(example))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status()
            .expect("run the Python 3.11+ PTY fixture");
        assert!(status.success(), "tests/{example}.py failed with {status}");
    }
}
