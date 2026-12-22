//! Exercise the two requests a client makes: the ID returned by edit is
//! the only address it can send back on revise.
use super::{Client, LAUNCHER, Project, field};
use std::{
    fs, io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::Path,
    process::Command,
};
use touchstone_history::{History, Pin};

pub fn session(
    name: &str,
    run: impl FnOnce(&Client<'_>, &str, &History) -> io::Result<()>,
) -> io::Result<()> {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target")
        .canonicalize()?
        .join("reference-tests");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&parent)?;
    let dir = parent.join(format!("{name}-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let _project = Project(dir.clone());
    let launcher = dir.join("launcher");
    fs::write(&launcher, LAUNCHER)?;
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700))?;
    let client = Client {
        dir: &dir,
        launcher,
    };
    let id = field(&client.send("", "one", "first")?, "thread").expect("session");
    let root = client.act(&id, "path", "")?.expect("checkout");
    let h = History::open(Path::new(&root))?;
    run(&client, &id, &h)?;
    assert_eq!(fs::read(dir.join("calls"))?, b"first\n");
    Ok(())
}

fn note(h: &History, text: &str) -> io::Result<Pin> {
    h.observed(
        "main",
        &h.tip("main")?,
        "2026/12/19/235956",
        text,
        "Role: note\n",
    )
}

pub fn git(h: &History, args: &[&str]) -> io::Result<String> {
    let out = Command::new("git")
        .current_dir(h.root())
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@localhost",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).map_err(io::Error::other)
}

#[test]
fn amending_a_neighbours_revision_cannot_redirect_the_next_save() -> io::Result<()> {
    session("amend", |client, id, h| {
        let a = note(h, "one")?;
        let b = note(h, "two")?;
        h.record("main", &b.source(), "two revised")?;
        // An ordinary amend changes both files but retains B's event description.
        fs::write(h.root().join(&a.path), "one amended")?;
        git(h, &["commit", "--amend", "--no-edit", "--", &a.path])?;
        let tip = h.tip("main")?;
        if let Ok(snapshot) = client.act(id, "edit", &a.revision)? {
            let base = field(&snapshot, "revision").expect("edit base");
            let result = client.act(id, "revise", &format!("{base} one again"))?;
            assert_eq!(
                fs::read_to_string(h.root().join(&b.path))?,
                "two revised",
                "{snapshot} -> {result:?}"
            );
            panic!("offered another note's revision: {snapshot}");
        }
        assert_eq!(h.tip("main")?, tip);
        assert_eq!(fs::read_to_string(h.root().join(&a.path))?, "one amended");
        Ok(())
    })
}

#[test]
fn an_external_commit_is_not_a_revisable_note_id() -> io::Result<()> {
    session("ordinary", |client, id, h| {
        let a = note(h, "first version")?;
        let group = h.keep(&[a.source()])?;
        let file = h.root().join(&a.path);
        fs::write(&file, "ordinary commit")?;
        git(h, &["commit", "-m", "Edit in Git", "--", &a.path])?;
        let tip = h.tip("main")?;
        let edit = client.act(id, "edit", &group)?;
        assert!(edit.is_err(), "unusable save base: {edit:?}");
        assert_eq!(h.tip("main")?, tip);
        fs::write(&file, "external save")?;
        let snapshot = client.act(id, "edit", &group)?.expect("capture");
        let base = field(&snapshot, "revision").expect("save ID");
        assert_eq!(base, h.tip("main")?);
        assert_eq!(field(&snapshot, "text").as_deref(), Some("external save"));
        assert!(
            client
                .act(id, "revise", &format!("{base} revised"))?
                .is_ok()
        );
        assert_eq!(fs::read_to_string(file)?, "revised");
        Ok(())
    })
}

#[test]
fn non_binding_metadata_cannot_capture_a_pending_save() -> io::Result<()> {
    session("members", |client, id, h| {
        let a = note(h, "original")?;
        let other = h.event(
            "main",
            &a.revision,
            &format!("Tool: follow\nMembers: {}\n", a.revision),
        )?;
        let file = h.root().join(&a.path);
        fs::write(&file, "draft")?;
        let result = client.act(id, "edit", &other)?;
        assert_eq!(h.tip("main")?, other, "unexpected capture: {result:?}");
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(file)?, "draft");
        Ok(())
    })
}

#[test]
fn an_adjacent_file_does_not_inherit_the_originals_note_role() -> io::Result<()> {
    session("role", |client, id, h| {
        let a = note(h, "a note")?;
        let path = "2026/12/19/235957.md";
        fs::write(h.root().join(path), "other document")?;
        git(h, &["add", "--", path])?;
        git(h, &["commit", "--amend", "--no-edit"])?;
        let original = h.original(path)?;
        assert_eq!(h.original(&a.path)?.revision, original.revision);
        fs::write(h.root().join(path), "edited outside")?;
        let captured = h.capture("main", &original.source())?;
        let edit = client.act(id, "edit", &captured.revision)?;
        assert!(edit.is_err(), "not the recorded note: {edit:?}");
        assert!(
            client
                .act(id, "revise", &format!("{} overwrite", captured.revision))?
                .is_err()
        );
        assert_eq!(h.tip("main")?, captured.revision);
        assert_eq!(fs::read_to_string(h.root().join(path))?, "edited outside");
        Ok(())
    })
}

#[test]
fn a_copy_cannot_cite_a_missing_body() -> io::Result<()> {
    session("missing", |client, id, h| {
        let a = note(h, "old")?;
        h.record("main", &a.source(), "new")?;
        git(h, &["rm", "--", &a.path])?;
        git(h, &["commit", "--amend", "--no-edit"])?;
        let tip = h.tip("main")?;
        let result = client.act(id, "note-copy", &format!("{tip} draft"))?;
        assert!(result.is_err(), "copy cites a deletion: {result:?}");
        assert_eq!(h.tip("main")?, tip);
        Ok(())
    })
}

#[test]
fn capture_and_revise_keep_the_neighbours_tree_index_and_draft_separate() -> io::Result<()> {
    session("capture", |client, id, h| {
        let neighbour = note(h, "committed")?;
        let (group, a) = h.comment(&[neighbour.source()], "before")?;
        let other = h.root().join(&neighbour.path);
        fs::write(&other, "staged")?;
        git(h, &["add", "--", &neighbour.path])?;
        fs::write(&other, "working")?;
        let check = || -> io::Result<()> {
            assert_eq!(
                git(h, &["show", &format!("HEAD:{}", neighbour.path)])?,
                "committed"
            );
            assert_eq!(
                git(h, &["show", &format!(":{}", neighbour.path)])?,
                "staged"
            );
            assert_eq!(fs::read_to_string(&other)?, "working");
            assert!(!h.git_dir().join("index.lock").try_exists()?);
            Ok(())
        };
        let file = h.root().join(&a.path);
        let replacement = file.with_extension("tmp");
        fs::write(&replacement, "edited")?;
        fs::rename(replacement, &file)?;
        // Even an identical submission must not acknowledge a changed working file.
        assert!(
            client
                .act(id, "revise", &format!("{} before", a.revision))?
                .is_err()
        );
        assert_eq!(h.tip("main")?, group);
        let snapshot = client.act(id, "edit", &group)?.expect("capture");
        let base = field(&snapshot, "revision").expect("base");
        assert_eq!(h.tip("main")?, base);
        assert_eq!(field(&snapshot, "text").as_deref(), Some("edited"));
        assert_eq!(git(h, &["rev-parse", "HEAD^"])?.trim(), group);
        assert_eq!(
            git(h, &["diff", "--name-only", "HEAD^", "HEAD"])?.trim(),
            a.path
        );
        check()?;
        assert_eq!(client.act(id, "edit", &group)?, Ok(snapshot));
        assert_eq!(h.tip("main")?, base);
        let saved = client
            .act(id, "revise", &format!(r"{base}   π\t\r\n"))?
            .expect("revision");
        assert_eq!(saved, format!("Saved {}", h.tip("main")?));
        assert_eq!(fs::read_to_string(file)?, "  π\t\r\n");
        assert_eq!(
            git(h, &["diff", "--name-only", &base, "HEAD"])?.trim(),
            a.path
        );
        check()
    })
}

#[test]
fn stale_revision_can_only_supply_an_explicit_copy_on_the_fork() -> io::Result<()> {
    session("fork", |client, id, h| {
        let a = note(h, "original")?;
        let base = h.record("main", &a.source(), "inherited")?;
        let group = h.keep(&[a.source()])?;
        let fork = client.act(id, "fork", "")?.expect("fork");
        let root = client.act(&fork, "path", "")?.expect("checkout");
        let child = History::open(Path::new(&root))?;
        let current = client.act(&fork, "edit", &group)?.expect("inherited note");
        assert_eq!(field(&current, "revision"), Some(base.revision.clone()));
        let save = |body: &str| client.act(&fork, "revise", &format!("{} {body}", base.revision));
        assert!(save("fork version")?.is_ok());
        let fork_tip = child.tip("main")?;
        let file = child.root().join(&a.path);
        fs::write(&file, "pending")?;
        assert!(client.act(&fork, "edit", &base.revision)?.is_err());
        assert!(save("stale")?.is_err());
        assert_eq!(child.tip("main")?, fork_tip);
        let saved = client
            .act(&fork, "note-copy", &format!("{} stale", base.revision))?
            .expect("copy");
        let copy = saved.strip_prefix("Saved ").expect("copy ID");
        let binding = child.tip("main")?;
        let event = child.description(copy)?;
        let source = format!("Source: {}:{}", base.revision, a.path);
        assert!(event.lines().any(|line| line == source));
        assert!(
            child
                .metadata(&binding)?
                .lines()
                .any(|line| line == format!("Members: {copy}"))
        );
        let reopened = client.act(&fork, "edit", &binding)?.expect("copy binding");
        assert_eq!(field(&reopened, "revision").as_deref(), Some(copy));
        assert_eq!(field(&reopened, "text").as_deref(), Some("stale"));
        assert_eq!(
            child.revisions(&binding, &a.path)?.lines().next(),
            Some(fork_tip.as_str())
        );
        assert_eq!(fs::read_to_string(file)?, "pending");
        assert_eq!(h.tip("main")?, group);
        assert_eq!(fs::read_to_string(h.root().join(&a.path))?, "inherited");
        assert!(client.act(id, "edit", copy)?.is_err());
        Ok(())
    })
}

#[test]
fn a_busy_index_or_staged_target_is_not_ours_to_replace() -> io::Result<()> {
    session("busy", |client, id, h| {
        let a = note(h, "before")?;
        let file = h.root().join(&a.path);
        let lock = h.git_dir().join("index.lock");
        let request = format!("{} after", a.revision);
        fs::write(&lock, b"another writer")?;
        assert!(client.act(id, "revise", &request)?.is_err());
        assert!(client.act(id, "note-copy", &request)?.is_err());
        assert_eq!(fs::read_to_string(&file)?, "before");
        fs::write(&file, "external")?;
        assert!(client.act(id, "edit", &a.revision)?.is_err());
        assert_eq!(h.tip("main")?, a.revision);
        assert_eq!(fs::read_to_string(&file)?, "external");
        assert_eq!(fs::read(&lock)?, b"another writer");
        fs::remove_file(&lock)?;
        git(h, &["add", "--", &a.path])?;
        assert!(client.act(id, "edit", &a.revision)?.is_err());
        fs::write(&file, "before")?;
        assert!(client.act(id, "revise", &request)?.is_err());
        assert!(!lock.try_exists()?);
        assert_eq!(git(h, &["show", &format!(":{}", a.path)])?, "external");
        assert_eq!(h.tip("main")?, a.revision);
        assert_eq!(fs::read_to_string(&file)?, "before");
        git(h, &["reset", "HEAD", "--", &a.path])?;
        assert!(client.act(id, "revise", &request)?.is_ok());
        assert_eq!(fs::read_to_string(file)?, "after");
        Ok(())
    })
}

#[test]
fn equal_bytes_do_not_make_a_worker_or_superseded_revision_current() -> io::Result<()> {
    session("worker", |client, id, h| {
        let a = note(h, "before")?;
        h.fork("job-1", &a.revision)?;
        let worker = h.record("job-1", &a.source(), "proposal")?;
        let accepted = h.accept("main", &a.source(), &worker.source(), "proposal")?;
        let snapshot = client.act(id, "edit", &a.revision)?.expect("accepted note");
        assert_eq!(
            field(&snapshot, "revision").as_deref(),
            Some(accepted.revision.as_str())
        );
        assert!(client.act(id, "edit", &worker.revision)?.is_err());
        let save = |base: &str| client.act(id, "revise", &format!("{base} before"));
        assert!(save(&worker.revision)?.is_err());
        assert_eq!(h.tip("main")?, accepted.revision);
        let restored = save(&accepted.revision)?.expect("restore");
        let tip = h.tip("main")?;
        assert_ne!(tip, a.revision);
        assert!(save(&a.revision)?.is_err());
        assert_eq!(save(&tip)?, Ok(restored));
        assert_eq!(h.tip("main")?, tip);
        assert_eq!(h.tip("job-1")?, worker.revision);
        assert_eq!(h.read(&worker.source())?, "proposal");
        assert_eq!(fs::read_to_string(h.root().join(a.path))?, "before");
        Ok(())
    })
}

#[test]
fn a_private_read_or_append_does_not_publish_the_neighbours() -> io::Result<()> {
    session("local-reads", |client, thread, h| {
        let first = note(h, "first private")?;
        let second = note(h, "not sent")?;
        let (group, _) = h.comment(&[first.source()], "about the first")?;
        let other = h.root().join(&second.path);
        fs::write(&other, "external draft")?;
        let original = h.tip("main")?;
        for (op, arg) in [
            ("open", format!("{group}@current")),
            ("append", format!("{group} {}", first.revision)),
            ("messages", "invalid".into()),
        ] {
            assert!(client.act(thread, op, &arg)?.is_err());
            assert_eq!(h.tip("main")?, original, "{op} published another file");
        }
        let path = h.root().join(&first.path);
        fs::write(&path, "saved first")?;
        let current = format!("{}@current", first.revision);
        let data = client.act(thread, "open", &current)?.expect("current");
        assert!(data.ends_with("\nsaved first"));
        let kept = || git(h, &["show", &format!("HEAD:{}", second.path)]);
        assert_eq!(kept()?, "not sent");
        fs::write(&path, "external destination:")?;
        let src = note(h, "source")?;
        fs::write(h.root().join(&src.path), "working source")?;
        let arg = format!("{}@current:0..7 {}", src.revision, first.revision);
        client
            .act(thread, "append", &arg)?
            .expect("targeted append");
        assert_eq!(fs::read_to_string(&path)?, "external destination:working");
        assert_eq!(kept()?, "not sent");
        assert_eq!(fs::read_to_string(other)?, "external draft");
        Ok(())
    })
}
