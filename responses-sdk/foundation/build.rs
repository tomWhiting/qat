use std::{env, process::Command};
fn main() {
    assert_eq!(
        env::var("CARGO_CFG_TARGET_OS").unwrap(),
        "macos",
        "requires Apple Foundation"
    );
    let out = env::var("OUT_DIR").unwrap();
    println!("cargo:rerun-if-changed=src/session.m");
    let source = std::env::current_dir().unwrap().join("src/session.m");
    assert!(
        Command::new("/usr/bin/clang")
            .current_dir(&out)
            .args(["-fobjc-arc", "-fblocks", "-Wall", "-Werror", "-c"])
            .arg(source)
            .args(["-o", "session.o"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("/usr/bin/ar")
            .current_dir(&out)
            .args(["rcs", "libsession.a", "session.o"])
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-lib=static=session");
    println!("cargo:rustc-link-lib=framework=Foundation");
    println!("cargo:rustc-link-lib=objc");
}
