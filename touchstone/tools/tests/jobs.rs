//! Exercise the CLI against recorded assignments. No worker or provider is launched.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Each test owns one disposable history, its event IDs and CLI output"
)]
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use touchstone_history::History;

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .join(format!("jobs-{case}-{}", std::process::id()));
        fs::create_dir(&dir).expect("own fixture directory");
        Self(dir)
    }

    fn prime(&self) -> History {
        History::create(&self.0.join("prime")).expect("private history")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove private histories");
    }
}

fn tip(h: &History) -> String {
    h.tip(h.branch()).expect("branch tip")
}

fn record(h: &History, meta: &str) -> String {
    h.event(h.branch(), &tip(h), meta).expect("record event")
}

fn job(h: &History, description: &str) -> String {
    record(
        h,
        &format!(
            r#"Action: {description}
Tool: agent
Call: {{"description":"{description}","prompt":"Private prompt"}}
Agent: "offline"
Origin: {}
Run: prompt
"#,
            tip(h)
        ),
    )
}

fn observe(h: &History, id: &str, output: &str) -> String {
    record(
        h,
        &format!("Observation: tool-{id}\nResult: {id}\nOutput: {output}"),
    )
}

fn cli(h: &History, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_longhand"))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", h.root())
        .env("TOUCHSTONE_HISTORY", h.root())
        .current_dir(h.root())
        .args(args)
        .output()
        .expect("longhand")
}

fn ok(h: &History, args: &[&str]) -> String {
    let out = cli(h, args);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).expect("UTF-8 output")
}

#[test]
fn brief_lists_assignments_not_bodies_or_receipts() {
    let f = Fixture::new("statuses");
    let h = &f.prime();
    let shell = record(h, "Action: Other command\nTool: shell\nRun: command\n");
    assert_eq!(ok(h, &["ps", "--brief"]), "");
    assert_eq!(tip(h), shell);
    let failed = job(h, "Check: β");
    let done = job(h, "Review");
    let missing = job(h, "Unobserved");
    observe(h, &done, r#"{"status":"done","text":"Private answer"}"#);
    let before = observe(
        h,
        &failed,
        r#"{"status":"failed","stderr":"Private error"}"#,
    );
    assert_eq!(
        ok(h, &["ps", "--brief"]),
        format!(
            "unknown\t{missing}\tUnobserved\ndone\t{done}\tReview\nfailed\t{failed}\tCheck: β\n"
        )
    );
    assert_eq!(tip(h), before);
}

#[test]
fn linked_checkout_uses_its_own_observations_and_first_parent() {
    let f = Fixture::new("branch");
    let main = &f.prime();
    let shared = job(main, "Inherited");
    main.fork("job-test", &shared).expect("fork");
    main.worktree("job-test").expect("linked checkout");
    let child = &History::linked(&f.0.join("job-test")).expect("linked history");
    observe(main, &shared, r#"{"status":"done"}"#);
    job(main, "Main only");
    let nested = job(child, "Nested");
    let before = observe(
        child,
        &nested,
        r#"{"status":"incomplete","error":"Stopped"}"#,
    );
    assert_eq!(
        ok(child, &["ps", "--brief"]),
        format!("incomplete\t{nested}\tNested\nunknown\t{shared}\tInherited\n")
    );
    assert_eq!(tip(child), before);
}

#[test]
fn continuation_opens_the_first_omitted_job_without_reading_its_status() {
    let f = Fixture::new("page");
    let h = &f.prime();
    let oldest = job(h, "Older");
    observe(h, &oldest, r#"{"status":false}"#);
    let mut expected = format!("# longhand show agents:{oldest}\n");
    for i in 1..=32 {
        let id = job(h, &format!("Job {i}"));
        expected.insert_str(0, &format!("unknown\t{id}\tJob {i}\n"));
    }
    let before = tip(h);
    let page = ok(h, &["ps", "--brief"]);
    assert_eq!(page, expected);
    assert_eq!(tip(h), before);
    let cursor = page
        .lines()
        .last()
        .expect("hint")
        .strip_prefix("# longhand show ")
        .expect("command");
    let next = ok(h, &["show", cursor]);
    assert!(next.contains(&format!(r#""ref":"{oldest}""#)));
}

#[test]
fn done_requires_unambiguous_completion_facts() {
    let f = Fixture::new("facts");
    let h = &f.prime();
    let id = job(h, "Conflicting completion");
    let other = job(h, "Valid newer job");
    let before = observe(h, &id, r#"{"status":"done","exit":"exit status: 0"}"#);
    assert_eq!(
        ok(h, &["ps", "--brief"]),
        format!("unknown\t{other}\tValid newer job\ndone\t{id}\tConflicting completion\n")
    );
    assert_eq!(tip(h), before);
    for extra in [
        r#"Output: {"status":"failed"}"#,
        &format!("Result: {other}"),
        "Observation: another-key",
        "Event: message",
    ] {
        let before = observe(h, &id, &format!("{{\"status\":\"done\"}}\n{extra}"));
        rejected(h, &before);
    }
}

#[test]
fn corrupt_status_cannot_forge_rows_or_become_unknown() {
    let f = Fixture::new("invalid");
    let h = &f.prime();
    let id = job(h, "Bad observation");
    let other = job(h, "Valid newer job");
    for output in [
        "{}",
        r#"{"status":false}"#,
        r#"{"status":"running"}"#,
        r#"{"status":"done\nfailed"}"#,
        r#"{"status":"done","status":"failed"}"#,
        r#"{"status":"done","exit":"exit status: 1"}"#,
        r#"{"status":"done","exit":"exit status: 0","exit":"exit status: 1"}"#,
    ] {
        let before = observe(h, &id, output);
        rejected(h, &before);
    }
    let mismatch = record(
        h,
        &format!(
            r#"Observation: tool-{id}
Result: {other}
Output: {{"status":"done"}}"#
        ),
    );
    rejected(h, &mismatch);
}

fn rejected(h: &History, before: &str) {
    let out = cli(h, &["ps", "--brief"]);
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"");
    assert!(out.stderr.starts_with(b"longhand: "), "{out:?}");
    assert_eq!(tip(h), before);
}

#[test]
fn a_tab_in_stored_metadata_cannot_add_a_column() {
    let f = Fixture::new("description");
    let h = &f.prime();
    let before = record(
        h,
        "Action: Invalid\tdescription\nAgent: offline\nRun: prompt\n",
    );
    rejected(h, &before);
}
