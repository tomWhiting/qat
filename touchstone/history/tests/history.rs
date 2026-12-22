use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use touchstone::Source;
use touchstone_history::History;

const STAMP: &str = "2026/12/19/235956";
const A: &str = include_str!("../../fixtures/A.md");
const B: &str = include_str!("../../fixtures/B.md");
const C: &str = include_str!("../../fixtures/C.md");
const D: &str = include_str!("../../fixtures/D.md");
const E: &str = include_str!("../../fixtures/E.md");
const F: &str = include_str!("../../fixtures/F.md");

struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .join(format!(
                "history-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir(&path).expect("exclusive fixture directory");
        Self(path)
    }

    fn git(&self, args: &[&str]) -> String {
        let mut command = Command::new("git");
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        let out = command
            .current_dir(&self.0)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(args)
            .output()
            .expect("git");
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("fixture text")
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("clean up fixture");
    }
}

#[test]
fn pins_survive_reopen_and_only_reviewed_text_reaches_main() -> std::io::Result<()> {
    let repo = Repo::new();
    let history = History::create(&repo.0)?;
    let original = history.message("main", &history.tip("main")?, STAMP, A)?;
    assert_eq!(original.path, "2026/12/19/235956.md");
    history.fork("author", &original.revision)?;
    let draft = history.record("author", &original.source(), B)?;
    let plan = history.accept(
        "main",
        &original.source(),
        &draft.source(),
        &history.read(&draft.source())?,
    )?;
    let task = Source {
        bytes: Some(15..44),
        ..plan.source()
    };
    history.fork("measure", &plan.revision)?;
    history.fork("review", &plan.revision)?;
    let metadata = format!(
        "Assignment: measure\nInput: {}:{}#15..44\n",
        plan.revision, plan.path
    );
    let assigned = history.event("measure", &plan.revision, &metadata)?;
    let parent = history.record("main", &plan.source(), C)?;
    let history = History::open(&repo.0)?;
    assert_eq!(history.read(&original.source())?, A);
    assert_eq!(history.read(&task)?, "- [ ] Measure memory on open.");
    assert_eq!(
        repo.git(&["show", &format!("{}:{}", plan.revision, plan.path)]),
        B
    );
    assert_eq!(history.metadata(&assigned)?, metadata);
    assert_eq!(
        repo.git(&["diff", "--name-only", &plan.revision, &assigned]),
        ""
    );
    let first = history.record(
        "measure",
        &Source {
            revision: &assigned,
            ..plan.source()
        },
        D,
    )?;
    let second = history.record("review", &plan.source(), E)?;
    assert_eq!(history.read(&second.source())?, E);
    let view = history.compare(&parent.source(), &first.source())?;
    assert_eq!((&*view.base, &*view.current, &*view.proposal), (B, C, D));
    let checked = view.proposal.lines().nth(2).expect("task");
    let result = view.proposal.lines().nth(5).expect("measurement");
    let reviewed = format!(
        "{}\n{result}\n",
        view.current.replace(&history.read(&task)?, checked)
    );
    let accepted = history.accept("main", &parent.source(), &first.source(), &reviewed)?;
    assert_eq!(history.read(&accepted.source())?, F);
    assert_eq!(fs::read_to_string(repo.0.join(&accepted.path))?, F);
    assert_eq!(
        repo.git(&["show", "-s", "--format=%P", &accepted.revision])
            .trim(),
        parent.revision
    );
    assert_eq!(history.tip("measure")?, first.revision);
    repo.git(&["worktree", "add", "--quiet", "inspect", "measure"]);
    assert_eq!(
        fs::read_to_string(repo.0.join("inspect").join(&first.path))?,
        D
    );
    repo.git(&["worktree", "remove", "inspect"]);
    assert!(!repo.0.join("inspect").exists());
    history.event("measure", &first.revision, "Outcome: proposed")?;
    let log = repo.git(&["show", "-s", "--format=%B", &accepted.revision]);
    let citation = log
        .lines()
        .find_map(|line| line.strip_prefix("Source: "))
        .expect("citation");
    assert_eq!(citation, format!("{}:{}", first.revision, first.path));
    assert_eq!(repo.git(&["show", citation]), D);
    assert_eq!(history.read(&first.source())?, D);
    assert!(
        history
            .accept("main", &parent.source(), &second.source(), E)
            .is_err()
    );
    let conflict = history.compare(&accepted.source(), &second.source())?;
    assert_eq!(
        (&*conflict.base, &*conflict.current, &*conflict.proposal),
        (B, F, E)
    );
    assert_eq!(history.tip("main")?, accepted.revision);
    assert_eq!(history.tip("review")?, second.revision);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    Ok(())
}

#[test]
fn rediscover_jobs_and_recover_exact_metadata() -> std::io::Result<()> {
    let repo = Repo::new();
    let h = History::create(&repo.0)?;
    let root = h.tip("main")?;
    for worker in ["job-2", "job-1", "jobs/a/b", "jobs/a/c", "owner"] {
        h.fork(worker, &root)?;
    }
    assert_eq!(h.branches("job-")?, ["job-1", "job-2"]);
    assert_eq!(h.branches("jobs/")?, ["jobs/a/b", "jobs/a/c"]);
    assert_eq!(
        h.branches("job")?,
        ["job-1", "job-2", "jobs/a/b", "jobs/a/c"]
    );
    assert_eq!(h.branches("")?.len(), 6);
    assert!(h.metadata(&root).is_err());
    let mut expected = root.clone();
    for data in [
        "Owner: one\nProject: two",
        "\t leading\r\ntrailing  \n\n",
        "",
    ] {
        expected = h.event("owner", &expected, data)?;
        assert_eq!(History::open(&repo.0)?.metadata(&expected)?, data);
    }
    assert!(h.event("owner", &root, "stale").is_err());
    assert!(h.event("owner", &expected, "a\0b").is_err());
    let max = "x".repeat(1 << 20);
    let full = h.event("owner", &expected, &max)?;
    assert_eq!(h.metadata(&full)?, max);
    let over = format!("{max}x");
    let next = h.event("owner", &full, &over)?;
    assert_eq!(h.metadata(&next)?, over);
    let a = h.message("main", &root, STAMP, &over)?;
    assert_eq!(h.read(&a.source())?, over);
    Ok(())
}

#[test]
fn unrelated_index_and_files_survive_repeated_clock_and_midnight() -> std::io::Result<()> {
    let repo = Repo::new();
    let h = History::create(&repo.0)?;
    let original = h.message("main", &h.tip("main")?, STAMP, A)?;
    fs::write(repo.0.join("notes"), "staged")?;
    repo.git(&["add", "notes"]);
    fs::write(repo.0.join("notes"), "newer")?;
    h.fork("other", &original.revision)?;
    let worker = h.message("other", &original.revision, STAMP, "private")?;
    assert_eq!(worker.path, "2026/12/19/235956-2.md");
    assert!(!repo.0.join(worker.path).exists());
    let next = h.message("main", &original.revision, STAMP, B)?;
    assert_eq!(next.path, "2026/12/19/235956-3.md");
    let last = h.message("main", &next.revision, "2026/12/20/000000", C)?;
    assert_eq!(last.path, "2026/12/20/000000.md");
    assert_eq!(
        repo.git(&["ls-tree", "-r", "--name-only", "HEAD", "--", "notes"]),
        ""
    );
    assert_eq!(repo.git(&["show", ":notes"]), "staged");
    assert_eq!(fs::read_to_string(repo.0.join("notes"))?, "newer");
    assert_eq!(fs::read_to_string(repo.0.join(original.path))?, A);
    fs::write(repo.0.join(&last.path), "staged plan")?;
    repo.git(&["add", &last.path]);
    assert!(h.record("main", &last.source(), "replacement").is_err());
    assert_eq!(
        repo.git(&["show", &format!(":{}", last.path)]),
        "staged plan"
    );
    Ok(())
}

#[test]
fn editor_replacement_and_interrupted_publication_reopen_without_losing_either_version()
-> std::io::Result<()> {
    let repo = Repo::new();
    let h = History::create(&repo.0)?;
    let a = h.message("main", &h.tip("main")?, STAMP, A)?;
    assert_eq!(h.capture("main", &a.source())?, a);
    let file = repo.0.join(&a.path);
    let replacement = repo.0.join("editor-save");
    fs::write(&replacement, B)?;
    let start = std::sync::Barrier::new(2);
    let submission = std::thread::scope(|scope| {
        scope.spawn(|| {
            start.wait();
            fs::rename(&replacement, &file).expect("editor save");
        });
        start.wait();
        h.record("main", &a.source(), C)
    });
    let mut current = a.clone();
    match submission {
        Ok(sent) => {
            assert_eq!(h.read(&sent.source())?, C);
            current = sent;
        }
        Err(error) => {
            let tip = h.tip("main")?;
            if tip == a.revision {
                assert!(error.to_string().contains("editor"), "{error}");
            } else {
                assert!(error.to_string().contains(&tip));
                current.revision = tip;
                assert_eq!(h.read(&current.source())?, C);
            }
        }
    }
    assert_eq!(fs::read_to_string(&file)?, B);
    let lock = repo.0.join(".git/refs/heads/main.lock");
    fs::write(&lock, "held")?;
    let error = h
        .capture("main", &current.source())
        .expect_err("publication must fail");
    assert!(error.to_string().contains("publication"), "{error}");
    assert_eq!(h.tip("main")?, current.revision);
    assert_eq!(fs::read_to_string(&file)?, B);
    assert_eq!(
        repo.git(&["show", &format!(":{}", a.path)]),
        h.read(&current.source())?
    );
    fs::remove_file(lock)?;
    let reopened = History::open(&repo.0)?;
    let b = reopened.capture("main", &current.source())?;
    assert_eq!(reopened.read(&a.source())?, A);
    assert_eq!(reopened.read(&b.source())?, B);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    Ok(())
}

#[test]
fn an_empty_passage_cannot_publish_a_comment_or_a_partial_selection() -> std::io::Result<()> {
    let repo = Repo::new();
    let h = History::create(&repo.0)?;
    let pin = h.message("main", &h.tip("main")?, STAMP, "π!")?;
    let selected = Source {
        bytes: Some(0..2),
        ..pin.source()
    };
    let empty = Source {
        bytes: Some(2..2),
        ..pin.source()
    };
    let sources = [selected, empty];
    assert!(History::passage(&format!("{}:{}:2..2", pin.revision, pin.path)).is_err());
    assert!(h.comment(&sources, "review").is_err());
    assert!(h.keep(&sources).is_err());
    assert_eq!(h.tip("main")?, pin.revision);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert_eq!(h.read(&sources[0])?, "π");
    assert!(h.read(&sources[1]).is_err());
    assert!(
        h.read_page(&sources[1..], |_, _| panic!("empty passage returned"))
            .is_err()
    );
    Ok(())
}

#[test]
fn no_substitution_for_missing_objects_malformed_sources_or_unsafe_paths() -> std::io::Result<()> {
    let repo = Repo::new();
    assert!(History::open(&repo.0).is_err());
    let h = History::create(&repo.0)?;
    assert!(History::create(&repo.0).is_err());
    let root = h.tip("main")?;
    for bad in [
        "../path",
        "2026/13/30/000000",
        "2026/02/29/124501",
        "2026/12/01/240000",
        "2026/12/01/236001",
    ] {
        assert!(h.message("main", &root, bad, A).is_err());
    }
    for bad in [
        "",
        "..",
        "foo/../bar",
        "--help",
        "job*",
        "job\nowner",
        "main.lock",
        "HEAD",
    ] {
        assert!(h.fork(bad, &root).is_err());
    }
    let pin = h.message("main", &root, STAMP, "a—b")?;
    let source = pin.source();
    for revision in ["main", "A", &pin.revision[..12], &"0".repeat(40), &root] {
        assert!(
            h.read(&Source {
                revision,
                ..source.clone()
            })
            .is_err()
        );
    }
    for path in [
        "../file",
        "/etc/passwd",
        ".git/HEAD",
        "2026/12/19/../235956.md",
        "2026/12/19/235956.md\n",
        "2026/12/19/235956-0.md",
    ] {
        let bad = Source {
            path,
            ..source.clone()
        };
        assert!(h.read(&bad).is_err());
        assert!(h.record("main", &bad, "lost").is_err());
    }
    for bytes in [1..2, 2..4, 0..6] {
        let bad = Source {
            bytes: Some(bytes),
            ..source.clone()
        };
        assert!(h.read(&bad).is_err());
        assert!(h.accept("main", &source, &bad, "lost").is_err());
    }
    assert_eq!(h.tip("main")?, pin.revision);
    let blob = repo.git(&["rev-parse", &format!("HEAD:{}", pin.path)]);
    let id = blob.trim();
    let object = repo.0.join(".git/objects").join(&id[..2]).join(&id[2..]);
    fs::rename(object, repo.0.join("withheld"))?;
    assert!(h.read(&source).is_err());
    assert_eq!(fs::read_to_string(repo.0.join(&pin.path))?, "a—b");
    Ok(())
}

#[cfg(unix)]
#[test]
fn reject_symlinked_checkout_files_and_directories() -> std::io::Result<()> {
    use std::os::unix::fs::symlink;
    let repo = Repo::new();
    let h = History::create(&repo.0)?;
    let pin = h.message("main", &h.tip("main")?, STAMP, A)?;
    let file = repo.0.join(&pin.path);
    let draft = repo.0.join("draft");
    fs::rename(&file, &draft)?;
    symlink(&draft, &file)?;
    assert!(!h.matches(&pin.path, |_, _| panic!("followed a symlink")));
    assert!(h.capture("main", &pin.source()).is_err());
    assert!(h.record("main", &pin.source(), B).is_err());
    assert_eq!(h.read(&pin.source())?, A);
    symlink(repo.0.join("2026"), repo.0.join("2027"))?;
    assert!(
        h.message("main", &pin.revision, "2027/12/19/235957", C)
            .is_err()
    );
    assert_eq!(h.tip("main")?, pin.revision);
    assert_eq!(fs::read_to_string(draft)?, A);
    Ok(())
}

#[test]
fn concurrent_workers_cannot_both_publish_from_the_same_tip() -> std::io::Result<()> {
    let repo = Repo::new();
    let history = History::create(&repo.0)?;
    let plan = history.message("main", &history.tip("main")?, STAMP, B)?;
    history.fork("worker", &plan.revision)?;
    let start = std::sync::Barrier::new(2);
    let submit = |body: &str| {
        start.wait();
        history.record("worker", &plan.source(), body)
    };
    let (one, two) = std::thread::scope(|scope| {
        let first = scope.spawn(|| submit(D));
        let second = submit(E);
        (first.join().expect("first submission"), second)
    });
    let (pin, body, error) = match (one, two) {
        (Ok(pin), Err(e)) => (pin, D, e),
        (Err(e), Ok(pin)) => (pin, E, e),
        pair => panic!("expected one publication, got {pair:?}"),
    };
    assert!(error.to_string().contains("stale"), "{error}");
    assert_eq!(history.tip("worker")?, pin.revision);
    assert_eq!(history.read(&pin.source())?, body);
    assert_eq!(history.tip("main")?, plan.revision);
    let citation = Source {
        bytes: Some(15..18),
        ..pin.source()
    };
    history.accept("main", &plan.source(), &citation, &history.read(&citation)?)?;
    assert!(
        repo.git(&["show", "-s", "--format=%B", "HEAD"])
            .contains("Bytes: 15..18\n")
    );
    Ok(())
}

#[test]
fn simultaneous_messages_on_independent_branches_both_get_names() -> std::io::Result<()> {
    let repo = Repo::new();
    let history = History::create(&repo.0)?;
    let root = history.tip("main")?;
    history.fork("one", &root)?;
    history.fork("two", &root)?;
    let start = std::sync::Barrier::new(2);
    let send = |branch: &str, body: &str| {
        start.wait();
        history.message(branch, &root, STAMP, body)
    };
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| send("one", A));
        let second = send("two", B);
        (first.join().expect("first message"), second)
    });
    let (first, second) = (first?, second?);
    assert_ne!(first.path, second.path);
    assert_eq!(history.read(&first.source())?, A);
    assert_eq!(history.read(&second.source())?, B);
    assert_eq!(history.tip("main")?, root);
    Ok(())
}

#[test]
fn never_publish_substituted_bytes_from_a_damaged_object_store() -> std::io::Result<()> {
    let repo = Repo::new();
    let h = History::create(&repo.0)?;
    let root = h.tip("main")?;
    let first = h.message("main", &root, STAMP, "first")?;
    h.fork("other", &root)?;
    let second = h.message("other", &root, STAMP, "other")?;
    let object = |pin: &touchstone_history::Pin| {
        let hash = repo.git(&["rev-parse", &format!("{}:{}", pin.revision, pin.path)]);
        let id = hash.trim();
        repo.0.join(".git/objects").join(&id[..2]).join(&id[2..])
    };
    let copy = repo.0.join("substitute");
    fs::copy(object(&first), &copy)?;
    fs::rename(copy, object(&second))?;
    assert!(h.read(&second.source()).is_err());
    assert!(
        h.read_page(&[second.source()], |_, _| panic!(
            "substituted body returned"
        ))
        .is_err()
    );
    assert!(h.record("main", &first.source(), "other").is_err());
    assert_eq!(h.tip("main")?, first.revision);
    Ok(())
}

#[test]
fn reopening_leaves_foreign_index_locks_and_replacement_refs_alone() -> std::io::Result<()> {
    let repo = Repo::new();
    let h = History::create(&repo.0)?;
    let original = h.message("main", &h.tip("main")?, STAMP, A)?;
    let later = h.record("main", &original.source(), B)?;
    repo.git(&["replace", &original.revision, &later.revision]);
    let lock = repo.0.join(".git/index.lock");
    fs::write(&lock, b"DIRC\0\xff")?;
    let reopened = History::open(&repo.0)?;
    assert_eq!(reopened.read(&original.source())?, A);
    assert!(reopened.record("main", &later.source(), C).is_err());
    assert_eq!(fs::read(&lock)?, b"DIRC\0\xff");
    assert_eq!(reopened.tip("main")?, later.revision);
    assert_eq!(fs::read_to_string(repo.0.join(later.path))?, B);
    Ok(())
}

#[test]
fn observation_and_original_are_published_together() -> std::io::Result<()> {
    let repo = Repo::new();
    let history = History::create(&repo.0)?;
    let key = "x".repeat(512);
    let facts = format!("Observation: {key}\n");
    let pin = history.observed("main", &history.tip("main")?, STAMP, A, &facts)?;
    assert!(
        history
            .observed("main", &pin.revision, STAMP, B, &facts)
            .is_err()
    );
    let again = History::open(&repo.0)?;
    assert_eq!(again.tip("main")?, pin.revision);
    assert_eq!(
        again.find_event(&key)?.expect("published observation").0,
        pin.revision
    );
    assert!(again.find_event("../main").is_err());
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    // The commit remains the evidence on a pre-index checkout.
    repo.git(&["update-ref", "-d", "refs/touchstone/index-base"]);
    let name = repo.git(&[
        "for-each-ref",
        "--format=%(refname)",
        "refs/touchstone/seen",
    ]);
    repo.git(&["update-ref", "-d", name.trim()]);
    assert_eq!(
        again.find_event(&key)?.expect("published observation").0,
        pin.revision
    );
    Ok(())
}

#[test]
fn shell_sees_prompt_before_commit_and_edit_survives() -> std::io::Result<()> {
    let repo = Repo::new();
    let h = History::create(&repo.0)?;
    let old = h.tip("main")?;
    let path = h.post(STAMP, A)?;
    let file = repo.0.join(&path);
    assert_eq!(fs::read_to_string(&file)?, A);
    assert_eq!(h.tip("main")?, old);
    fs::write(&file, B)?;
    let pin = h.commit_post(&old, &path, A, "Role: user\n")?;
    assert_eq!(h.read(&pin.source())?, A);
    assert_eq!(fs::read_to_string(&file)?, B);
    h.saves()?;
    assert_eq!(repo.git(&["show", &format!("main:{path}")]), B);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    Ok(())
}

#[test]
fn concurrent_first_launch_has_one_prompt_and_rejects_wrong_object() -> std::io::Result<()> {
    let repo = Repo::new();
    let h = History::create(&repo.0)?;
    let before = h.tip("main")?;
    assert!(h.pin_system("").is_err());
    assert!(h.pin_system("broken\0input").is_err());
    let (a, b) = std::thread::scope(|scope| {
        let first = scope.spawn(|| h.pin_system("one\n"));
        let second = h.pin_system("two\n");
        (first.join().expect("first starter"), second)
    });
    let winner = a?;
    assert_eq!(winner, b?);
    assert!(matches!(winner.as_str(), "one\n" | "two\n"));
    assert_eq!(History::open(&repo.0)?.pinned_system()?, Some(winner));
    assert_eq!(h.tip("main")?, before);
    repo.git(&["update-ref", "refs/touchstone/system", &before]);
    assert!(h.pinned_system().is_err());
    Ok(())
}

#[test]
fn page_reads_are_the_same_as_single_pins_including_revisions_and_repeated_ranges()
-> std::io::Result<()> {
    let repo = Repo::new();
    let h = History::create(&repo.0)?;
    let first = h.message("main", &h.tip("main")?, STAMP, "early 🐕")?;
    let second = h.record("main", &first.source(), "later")?;
    let mut range = first.source();
    range.bytes = Some(6..10);
    let inputs = [second.source(), range, first.source(), second.source()];
    let mut got = Vec::new();
    h.read_page(&inputs, |i, bytes| {
        assert_eq!(i, got.len());
        assert_eq!(bytes, h.read(&inputs[i])?);
        got.push(bytes.to_owned());
        Ok(())
    })?;
    assert_eq!(got, ["later", "🐕", "early 🐕", "later"]);
    let mut invalid = first.source();
    invalid.bytes = Some(6..7);
    assert!(
        h.read_page(&[invalid], |_, _| panic!("broken UTF-8"))
            .is_err()
    );
    let ids = [&first.revision[..], &second.revision[..]];
    let long = (0..65).map(|n| ids[n % 2]).collect::<Vec<_>>();
    let expected = [h.description(ids[0])?, h.description(ids[1])?];
    let mut count = 0;
    h.describe_page(&long, |i, facts| {
        assert_eq!(i, count);
        assert_eq!(facts, expected[i % 2]);
        count += 1;
        Ok(())
    })?;
    assert_eq!(count, 65);
    assert!(
        h.describe_page(&["main"], |_, _| panic!("not a full ID"))
            .is_err()
    );
    assert!(
        h.read_page(&[second.source()], |_, text| {
            assert_eq!(text, "later");
            Err(std::io::Error::other("stop"))
        })
        .is_err()
    );
    Ok(())
}
