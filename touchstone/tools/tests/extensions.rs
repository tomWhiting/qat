//! Only an explicit `ext NAME` can run a file from the caller's private home.
#![cfg(unix)]

use std::{
    fs, io,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const LONGHAND: &str = env!("CARGO_BIN_EXE_longhand");

struct Case(PathBuf);

impl Drop for Case {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove extension fixture");
    }
}

impl Case {
    fn new(label: &str) -> io::Result<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .canonicalize()?
            .join(format!("extensions-{label}-{}", std::process::id()));
        fs::create_dir(&root)?;
        let case = Self(root);
        fs::create_dir(case.0.join("project"))?;
        Ok(case)
    }

    fn cli(&self) -> Command {
        let project = self.0.join("project");
        let mut cmd = Command::new(LONGHAND);
        cmd.env_clear()
            .current_dir(&project)
            .env("PATH", &project)
            .env("HOME", &self.0)
            .env("TOUCHSTONE_HOME", self.0.join("my home"));
        cmd
    }

    fn dir(&self) -> PathBuf {
        self.0.join("my home/extensions")
    }
}

fn script(path: &Path, body: &str) -> io::Result<()> {
    fs::write(path, format!("#!/bin/sh\n{body}\n"))?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

fn success(cmd: &mut Command, expected: &[u8]) -> io::Result<()> {
    let out = cmd.output()?;
    assert!(out.status.success(), "{cmd:?}: {out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    assert_eq!(out.stdout, expected);
    Ok(())
}

fn refused(cmd: &mut Command) -> io::Result<()> {
    let out = cmd.output()?;
    assert!(!out.status.success(), "{cmd:?}: {out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(out.stderr.starts_with(b"longhand:"), "{out:?}");
    Ok(())
}

#[test]
fn one_home_no_history_no_implicit_dispatch() -> io::Result<()> {
    let case = Case::new("home")?;
    let project = case.0.join("project");
    let default = case.0.join(".touchstone/extensions");
    fs::create_dir_all(&default)?;
    fs::create_dir_all(project.join(".touchstone/extensions"))?;
    script(&default.join("mine"), "printf default")?;
    script(&project.join("mine"), "printf path")?;
    script(
        &project.join(".touchstone/extensions/mine"),
        "printf project",
    )?;
    success(case.cli().arg("ext"), b"")?;
    assert!(!case.dir().exists());
    refused(case.cli().args(["ext", "mine"]))?;
    refused(case.cli().env("TOUCHSTONE_HOME", ".touchstone").arg("ext"))?;
    success(
        case.cli().env_remove("TOUCHSTONE_HOME").arg("ext"),
        b"mine\n",
    )?;
    success(
        case.cli().env("TOUCHSTONE_HOME", "").args(["ext", "mine"]),
        b"default",
    )?;
    fs::create_dir_all(case.dir())?;
    script(&case.dir().join("mine"), "printf chosen")?;
    refused(case.cli().arg("mine"))?;
    success(case.cli().args(["ext", "mine"]), b"chosen")
}

#[test]
fn replaces_process_with_literal_arguments_streams_and_selection() -> io::Result<()> {
    let case = Case::new("exec")?;
    fs::create_dir_all(case.dir())?;
    script(
        &case.dir().join("echo-it.sh"),
        r#"set -eu
printf '%s\n' "$$" "$PWD" "$LONGHAND" "$TOUCHSTONE_HISTORY" "$#" "$@"
/bin/cat
printf diagnostic >&2
exit 37"#,
    )?;
    let input = case.0.join("input");
    fs::write(&input, b"\0\xffraw")?;
    let child = case
        .cli()
        .env("LONGHAND", "stale")
        .env("TOUCHSTONE_HISTORY", "not a checkout")
        .args([
            "ext",
            "echo-it.sh",
            "--",
            "",
            "a b",
            "$(printf nope)",
            "*",
            "λ",
        ])
        .stdin(fs::File::open(input)?)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let expected = format!(
        "{}\n{}\n{}\nnot a checkout\n6\n--\n\na b\n$(printf nope)\n*\nλ\n",
        child.id(),
        case.0.join("project").display(),
        fs::canonicalize(LONGHAND)?.display()
    );
    let out = child.wait_with_output()?;
    assert_eq!(out.status.code(), Some(37), "{out:?}");
    assert_eq!(out.stderr, b"diagnostic");
    assert_eq!(out.stdout, [expected.as_bytes(), b"\0\xffraw"].concat());
    Ok(())
}

#[test]
fn discovery_and_dispatch_reject_unsafe_entries() -> io::Result<()> {
    let case = Case::new("entries")?;
    let dir = case.dir();
    fs::create_dir_all(dir.join("folder"))?;
    fs::write(dir.join("plain"), "not executable")?;
    script(&dir.join("z-2"), "printf ran")?;
    script(&dir.join("A_1.sh"), "printf ran")?;
    script(&dir.join("../outside"), "printf escaped")?;
    symlink("z-2", dir.join("link"))?;
    for name in [
        ".hidden",
        "-opt",
        "a b",
        "a\nb",
        "a;b",
        "é",
        &"x".repeat(65),
    ] {
        script(&dir.join(name), "printf invalid")?;
        refused(case.cli().args(["ext", name]))?;
    }
    for name in [
        "",
        ".",
        "..",
        "./z-2",
        "../outside",
        "folder",
        "plain",
        "link",
    ] {
        refused(case.cli().args(["ext", name]))?;
    }
    refused(case.cli().arg("ext").arg(dir.join("z-2")))?;
    success(case.cli().arg("ext"), b"A_1.sh\nz-2\n")?;
    fs::rename(&dir, dir.with_file_name("redirect"))?;
    symlink("redirect", &dir)?;
    refused(case.cli().arg("ext"))?;
    refused(case.cli().args(["ext", "z-2"]))
}

#[test]
fn discovery_counts_every_entry_and_never_returns_a_partial_list() -> io::Result<()> {
    let case = Case::new("limit")?;
    let dir = case.dir();
    fs::create_dir_all(&dir)?;
    let name = "x".repeat(64);
    script(&dir.join(&name), "printf ok")?;
    for index in 1..256 {
        fs::write(dir.join(format!(".{index}")), "")?;
    }
    success(case.cli().arg("ext"), format!("{name}\n").as_bytes())?;
    fs::write(dir.join(".overflow"), "")?;
    refused(case.cli().arg("ext"))?;
    success(case.cli().args(["ext", &name]), b"ok")
}

#[test]
fn no_shell_fallback_for_executable_text() -> io::Result<()> {
    let case = Case::new("format")?;
    let dir = case.dir();
    fs::create_dir_all(&dir)?;
    let plain = dir.join("plain");
    fs::write(&plain, "printf unintended")?;
    fs::set_permissions(&plain, fs::Permissions::from_mode(0o700))?;
    refused(case.cli().args(["ext", "plain"]))?;
    fs::remove_file(plain)?;
    fs::hard_link(LONGHAND, dir.join("native"))?;
    success(case.cli().args(["ext", "native", "ext"]), b"native\n")
}

#[test]
fn only_the_extension_name_must_be_text() -> io::Result<()> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let case = Case::new("raw-argv")?;
    fs::create_dir_all(case.dir())?;
    script(&case.dir().join("echoarg"), r#"printf %s "$1""#)?;
    let filename = OsStr::from_bytes(b"file\xff");
    refused(case.cli().arg("ext").arg(filename))?;
    success(
        case.cli().args(["ext", "echoarg"]).arg(filename),
        filename.as_bytes(),
    )
}
