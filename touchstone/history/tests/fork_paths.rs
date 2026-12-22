//! Fork real sessions with a private home, never changing the test runner's environment.
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "Private fixture names and Git output for a fixed set of refs"
)]
use std::{env, fs, io, os::unix::fs::DirBuilderExt as _, path::Path, process::Command};
use touchstone_history::{History, Pin, begin, resume};

const STAMP: &str = "2026/12/19/235956";

fn isolated(test: impl FnOnce(&History, &Path) -> io::Result<()>) -> io::Result<()> {
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target")
        .canonicalize()?;
    if env::var_os("FORK_PATHS_CHILD").is_some() {
        let project = env::current_dir()?;
        assert_eq!(project.parent(), Some(target.as_path()));
        assert_eq!(
            env::var_os("TOUCHSTONE_HOME").as_deref(),
            Some(project.as_os_str())
        );
        return test(&begin()?, &project.join("sessions"));
    }
    let thread = std::thread::current();
    let name = thread.name().expect("test name");
    let dir = target.join(format!("fork-paths-{}-{name}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let result = Command::new(env::current_exe()?)
        .args(["--exact", name])
        .env_clear()
        .env("PATH", env::var_os("PATH").expect("Git on PATH"))
        .env("TOUCHSTONE_HOME", &dir)
        .env("FORK_PATHS_CHILD", "1")
        .current_dir(&dir)
        .output();
    let ran = dir.join("sessions").is_dir();
    fs::remove_dir_all(&dir)?;
    let output = result?;
    assert!(ran && output.status.success(), "{output:?}");
    Ok(())
}

fn git(h: &History, args: &[&str]) -> io::Result<String> {
    let out = Command::new("git")
        .current_dir(h.root())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(args)
        .output()?;
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).map_err(io::Error::other)
}

fn note(h: &History, text: &str) -> io::Result<Pin> {
    h.observed("main", &h.tip("main")?, STAMP, text, "Role: note\n")
}

#[test]
fn fork_at_tip_can_create_a_note_in_the_inherited_second() -> io::Result<()> {
    isolated(|parent, sessions| {
        let first = note(parent, "original")?;
        let id = parent.branch_turn("", false)?;
        let child = resume(sessions, &id, &env::current_dir()?)?;
        assert_ne!(child.tip("owner")?, parent.tip("owner")?);
        assert_eq!(git(&child, &["rev-parse", "HEAD^"])?.trim(), first.revision);
        let next = note(&child, "child only")?;
        assert_eq!(next.path, format!("{STAMP}-2.md"));
        assert_eq!(child.read(&first.source())?, "original");
        assert_eq!(
            fs::read_to_string(child.root().join(&first.path))?,
            "original"
        );
        assert_eq!(parent.tip("main")?, first.revision);
        assert!(!parent.root().join(&next.path).exists());
        let other = note(parent, "parent only")?;
        assert_eq!(other.path, next.path);
        assert_ne!(other.revision, next.revision);
        assert_eq!(child.read(&next.source())?, "child only");
        assert_eq!(parent.read(&other.source())?, "parent only");
        Ok(())
    })
}

#[test]
fn only_prefix_creations_reserve_paths_even_with_a_gap() -> io::Result<()> {
    isolated(|parent, sessions| {
        let first = note(parent, "one")?;
        parent.fork("worker", &first.revision)?;
        let worker = parent.message("worker", &first.revision, STAMP, "not inherited")?;
        assert_eq!(worker.path, format!("{STAMP}-2.md"));
        parent.record("main", &first.source(), "edited")?;
        let third = note(parent, "three")?;
        assert_eq!(third.path, format!("{STAMP}-3.md"));
        let binding = parent.keep(&[third.source()])?;
        let later = parent.observed("main", &binding, STAMP, "later", "Observation: after\n")?;
        let id = parent.branch_session(&third.source(), &binding)?;
        let child = resume(sessions, &id, &env::current_dir()?)?;
        let next = note(&child, "four")?;
        assert_eq!(next.path, format!("{STAMP}-4.md"));
        let mut expected = format!(
            "refs/heads/main {}\nrefs/heads/owner {}\n",
            next.revision,
            child.tip("owner")?
        );
        for pin in [&third, &next, &first] {
            use std::fmt::Write as _;
            writeln!(
                expected,
                "refs/touchstone/messages/{} {}",
                pin.path, pin.revision
            )
            .expect("fixture refs");
        }
        assert_eq!(
            git(
                &child,
                &["for-each-ref", "--format=%(refname) %(objectname)"]
            )?,
            expected
        );
        assert_eq!(parent.tip("main")?, later.revision);
        assert_eq!(parent.tip("worker")?, worker.revision);
        assert_eq!(fs::read_to_string(child.root().join(first.path))?, "edited");
        Ok(())
    })
}

fn refused_creation(facts: &str) -> io::Result<()> {
    isolated(|parent, sessions| {
        let pin = parent.observed("main", &parent.tip("main")?, STAMP, "one", facts)?;
        assert!(parent.branch_turn("", false).is_err());
        assert_eq!(fs::read_dir(sessions)?.count(), 1);
        assert_eq!(parent.tip("main")?, pin.revision);
        Ok(())
    })
}

#[test]
fn conflicting_paths_do_not_publish_a_session() -> io::Result<()> {
    refused_creation("Role: note\nBody: 2026/12/19/235956-2.md\n")
}

#[test]
fn conflicting_event_types_do_not_publish_a_session() -> io::Result<()> {
    refused_creation("Role: note\nEvent: revision\n")
}
