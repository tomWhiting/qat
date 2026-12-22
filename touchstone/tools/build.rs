// Build the same Sign in with ChatGPT flow as KKS with a separate client and grant.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = std::env::var_os("OUT_DIR").expect("Cargo build output");
    let out = std::path::Path::new(&out);
    let login = "../../kks-reader/respond/login";
    println!("cargo:rerun-if-changed={login}");
    let status = std::process::Command::new("/usr/bin/swiftc")
        .current_dir(login)
        .args([
            "-swift-version",
            "6",
            "-parse-as-library",
            "-warnings-as-errors",
            "-O",
            "-D",
            "TOUCHSTONE",
            "-module-cache-path",
        ])
        .arg(out.join("oauth-modules"))
        .args(["Callback.swift", "Identity.swift", "Plan.swift", "-o"])
        .arg(out.join("ts-chatgpt"))
        .status()
        .expect("compile ChatGPT sign-in");
    assert!(status.success(), "could not compile ChatGPT sign-in");
}
