//! Output files through the library: exact ranges, refusals and reachability.
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use touchstone_history::History;

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .join(format!("output-{}-{name}", std::process::id()));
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
            .current_dir(self.0.join("prime"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(args)
            .output()
            .expect("git");
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8(out.stdout).expect("text")
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove fixture");
    }
}

fn pattern(len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| u8::try_from(i % 251).expect("byte"))
        .collect()
}

// Every range reads back exactly. Every malformed request writes nothing.
fn check(history: &History, output: &str, action: &str, out: &[u8]) {
    let len = out.len() as u64;
    let ranges = [
        0..0,
        0..1,
        65_535..65_537,
        1_048_570..2_097_200,
        len - 3..len,
        0..len,
    ];
    assert_eq!(history.output_len(output, "stdout").expect("len"), len);
    assert_eq!(history.output_len(output, "stderr").expect("len"), 7);
    for range in ranges {
        let (a, b) = (
            usize::try_from(range.start).expect("start"),
            usize::try_from(range.end).expect("end"),
        );
        assert_eq!(
            history.read_output(output, "stdout", range).expect("read"),
            out[a..b]
        );
    }
    assert_eq!(
        history.read_output(output, "stderr", 0..7).expect("read"),
        b"\xffwarned"
    );
    // Refused before any byte is written.
    let mut sink = Vec::new();
    for (name, range) in [
        ("stdout", len..len + 1),
        ("stdout", 9..len + 1),
        ("stdin", 0..1),
    ] {
        assert!(history.copy_output(output, name, range, &mut sink).is_err());
    }
    #[expect(clippy::reversed_empty_ranges, reason = "A backwards range is refused")]
    let backwards = 9..3;
    assert!(
        history
            .copy_output(output, "stdout", backwards, &mut sink)
            .is_err()
    );
    assert!(
        history
            .copy_output(action, "stdout", 0..1, &mut sink)
            .is_err()
    );
    assert!(
        history
            .copy_output("main", "stdout", 0..1, &mut sink)
            .is_err()
    );
    assert_eq!(sink, [] as [u8; 0]);
}

#[test]
fn an_output_is_committed_once_and_read_by_position() {
    let repo = Repo::new("ranges");
    let history = History::create(&repo.0.join("prime")).expect("history");
    let action = history
        .event(
            "main",
            &history.tip("main").expect("tip"),
            "Action: Print\n",
        )
        .expect("action");
    // Larger than Git's streaming threshold and than one copy buffer.
    let out = pattern(3 * 1024 * 1024 + 17);
    let spool = history.spool(&action).expect("spool");
    fs::write(spool.join("stdout"), &out).expect("stdout");
    fs::write(spool.join("stderr"), b"\xffwarned").expect("stderr");
    let output = history.keep_output(&spool, &action).expect("keep");
    assert!(!spool.exists(), "the spool becomes the plain copy");

    let tip = history.tip("main").expect("tip");
    let event = history
        .output_event("main", &tip, "Observation: tool-1\nResult: x", &output)
        .expect("event");
    assert_eq!(
        history.metadata(&event).expect("metadata"),
        "Observation: tool-1\nResult: x"
    );
    // The output is reachable from the branch, yet off its first-parent line.
    assert_eq!(
        repo.git(&["rev-list", "--parents", "-1", &event])
            .trim_end(),
        format!("{event} {tip} {output}")
    );
    assert!(
        !repo
            .git(&["rev-list", "--first-parent", "main"])
            .contains(&output)
    );
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert_eq!(
        repo.git(&["cat-file", "-s", &format!("{output}:stdout")])
            .trim_end(),
        out.len().to_string()
    );

    let file = history
        .output_file(&output, "stdout")
        .expect("lookup")
        .expect("plain copy");
    assert!(fs::metadata(&file).expect("copy").permissions().readonly());
    check(&history, &output, &action, &out);

    // A linked checkout shares the copy. Without it Git supplies the bytes.
    history.fork("job-1", &event).expect("fork");
    history.worktree("job-1").expect("worktree");
    let linked = History::linked(&repo.0.join("job-1")).expect("linked");
    assert_eq!(
        linked.output_file(&output, "stdout").expect("lookup"),
        Some(file.clone())
    );
    check(&linked, &output, &action, &out);
    let copies = file.parent().expect("directory").to_path_buf();
    for name in ["stdout", "stderr"] {
        let mut mode = fs::metadata(copies.join(name)).expect("copy").permissions();
        #[expect(clippy::permissions_set_readonly_false, reason = "Remove a test copy")]
        mode.set_readonly(false);
        fs::set_permissions(copies.join(name), mode).expect("writable");
    }
    fs::remove_dir_all(&copies).expect("drop copies");
    assert_eq!(
        history.output_file(&output, "stdout").expect("lookup"),
        None
    );
    check(&history, &output, &action, &out);
    check(&linked, &output, &action, &out);

    // Text recorded with its event keeps only the plain copy, by action.
    let spool = history.spool(&action).expect("spool");
    fs::write(spool.join("stdout"), b"short").expect("stdout");
    assert!(history.keep_copy(&spool, &action).is_err(), "both streams");
    fs::write(spool.join("stderr"), b"").expect("stderr");
    history.keep_copy(&spool, &action).expect("copy");
    assert_eq!(
        history.read_output(&action, "stdout", 1..4).expect("read"),
        b"hor"
    );
    assert_eq!(history.output_len(&action, "stderr").expect("len"), 0);

    // A stale tip or a missing output commit publishes nothing.
    let now = history.tip("main").expect("tip");
    assert!(
        history
            .output_event("main", &tip, "Late: 1", &output)
            .is_err()
    );
    assert!(
        history
            .output_event("main", &now, "Late: 1", &"0".repeat(40))
            .is_err()
    );
    assert!(
        history
            .output_event("main", &now, "Late: \0", &output)
            .is_err()
    );
    assert_eq!(history.tip("main").expect("tip"), now);
}
