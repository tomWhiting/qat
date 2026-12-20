//! Exercise the native callbacks in-process, including on sandboxed hosts.
use std::process::Command;

#[test]
fn native_callbacks() {
    let out = env!("OUT_DIR");
    let source = std::env::current_dir().unwrap().join("tests/bridge.m");
    assert!(
        Command::new("/usr/bin/clang")
            .current_dir(out)
            .args([
                "-fobjc-arc",
                "-fblocks",
                "-Wall",
                "-Werror",
                "-framework",
                "Foundation"
            ])
            .arg(source)
            .args(["-o", "bridge"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("./bridge")
            .current_dir(out)
            .status()
            .unwrap()
            .success()
    );
}
