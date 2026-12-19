//! Run the public recorder in another process. Exiting skips all Rust drops.
use super::*;
use std::process::Command;

pub fn stop(stage: &str) {
    if std::env::var("TOUCHSTONE_TEST_STOP").as_deref() == Ok(stage) {
        std::process::exit(81);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
    let out = cmd
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(args)
        .output()
        .expect("Git");
    assert!(out.status.success(), "{args:?} {:?}", out.stderr);
    String::from_utf8(out.stdout).expect("text")
}

#[test]
fn reopen_after_process_exit() -> io::Result<()> {
    if let Some(root) = std::env::var_os("TOUCHSTONE_TEST_ROOT") {
        let dir = Path::new(&root);
        assert_eq!(
            dir.parent().expect("fixture root").canonicalize()?,
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../target")
                .canonicalize()?
        );
        let h = History::open(dir)?;
        let pin = Pin {
            revision: h.tip("main")?,
            path: "2026/12/19/120000.md".into(),
        };
        if std::env::var_os("TOUCHSTONE_TEST_CAPTURE").is_some() {
            h.capture("main", &pin.source())?;
        } else {
            h.record("main", &pin.source(), "submitted")?;
        }
        panic!("child missed exit point");
    }
    for (stage, capture, edit) in [
        ("published", false, false),
        ("prepared", true, false),
        ("published", true, true),
        ("published", false, true),
        ("displaced", false, false),
        ("displaced", false, true),
        ("installed", false, true),
    ] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../target/history-exit-{}", git::nonce()));
        let h = History::create(&root)?;
        let a = h.message("main", &h.tip("main")?, "2026/12/19/120000", "original")?;
        let file = root.join(&a.path);
        fs::write(root.join("note"), "staged")?;
        git(&root, &["add", "note"]);
        fs::write(root.join("note"), "unstaged")?;
        let mut process = Command::new(std::env::current_exe()?);
        if capture {
            fs::write(&file, "submitted")?;
            process.env("TOUCHSTONE_TEST_CAPTURE", "1");
        }
        let status = process
            .args(["--exact", "interruption::reopen_after_process_exit"])
            .env("TOUCHSTONE_TEST_ROOT", &root)
            .env("TOUCHSTONE_TEST_STOP", stage)
            .status()?;
        assert_eq!(status.code(), Some(81), "{stage}");
        if edit {
            fs::write(&file, "later draft")?;
        }
        let before = git(&root, &["rev-parse", "main"]);
        let expected = if stage == "prepared" {
            "original"
        } else {
            "submitted"
        };
        assert_eq!(git(&root, &["show", &format!("main:{}", a.path)]), expected);
        let reopened = History::open(&root)?;
        assert_eq!(reopened.tip("main")?, before.trim());
        assert_eq!(reopened.read(&a.source())?, "original");
        assert_eq!(
            git(&root, &["show", &format!(":{}", a.path)]),
            expected,
            "index at {stage}"
        );
        assert_eq!(
            fs::read_to_string(&file)?,
            if edit { "later draft" } else { "submitted" },
            "{stage}"
        );
        assert_eq!(git(&root, &["show", ":note"]), "staged");
        assert_eq!(fs::read_to_string(root.join("note"))?, "unstaged");
        assert!(!root.join(".git/index.lock").exists());
        let again = History::open(&root)?;
        let latest = Source {
            revision: before.trim(),
            ..a.source()
        };
        let pin = again.capture("main", &latest)?;
        assert_eq!(again.read(&pin.source())?, fs::read_to_string(file)?);
        fs::remove_dir_all(root)?;
    }
    Ok(())
}

thread_local! {
    pub static COMMANDS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn budget<T>(name: &str, limit: u32, call: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    COMMANDS.set(0);
    let result = call()?;
    let count = COMMANDS.get();
    assert!(
        count <= limit,
        "{name} used {count} Git commands, limit {limit}"
    );
    Ok(result)
}

#[test]
fn one_document_work_stays_bounded() -> io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../target/history-budget-{}", git::nonce()));
    let h = History::create(&root)?;
    let tip = h.tip("main")?;
    let sent = h.message("main", &tip, "2026/12/19/120000", "sent")?;
    assert_eq!(budget("read", 3, || h.read(&sent.source()))?, "sent");
    fs::write(root.join(&sent.path), "changed")?;
    let saved = budget("capture", 15, || h.capture("main", &sent.source()))?;
    assert_eq!(h.read(&saved.source())?, "changed");
    budget("fork", 2, || h.fork("worker", &saved.revision))?;
    let memo = budget("worker message", 11, || {
        h.message("worker", &saved.revision, "2026/12/19/120000", "review")
    })?;
    assert_eq!(h.read(&memo.source())?, "review");
    let event = h.event("worker", &memo.revision, "done")?;
    assert_eq!(budget("metadata", 2, || h.metadata(&event))?, "done");
    budget("browser page", 1, || h.recent("worker"))?;
    assert!(budget("unseen event", 1, || h.find_event("absent"))?.is_none());
    fs::remove_dir_all(root)
}
