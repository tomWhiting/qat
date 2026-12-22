//! Reconstruct worker evidence offline. The retained branch has no worktree.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Each test owns its private repository, recorded events and CLI output"
)]
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use touchstone_history::{History, Pin};

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .join(format!("answers-{case}-{}", std::process::id()));
        fs::create_dir(&root).expect("own fixture");
        Self(root)
    }

    fn prime(&self) -> History {
        History::create(&self.0.join("prime")).expect("private history")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("clean up private history");
    }
}

fn event(h: &History, facts: &str) -> String {
    let tip = h.tip(h.branch()).expect("submitting tip");
    h.event(h.branch(), &tip, facts).expect("record event")
}

fn assignment(h: &History) -> String {
    let origin = h.tip(h.branch()).expect("origin");
    let job = event(
        h,
        &format!(
            r#"Action: Check
Tool: agent
Call: {{"description":"Check","prompt":"Read"}}
Agent: "fixture"
Origin: {origin}
Run: prompt
"#
        ),
    );
    h.fork(&format!("job-{job}"), &origin)
        .expect("child branch");
    job
}

fn reply(h: &History, job: &str, role: &str) -> Pin {
    let branch = format!("job-{job}");
    h.observed(
        &branch,
        &h.tip(&branch).expect("child tip"),
        "2026/12/21/010203",
        "# Original\n",
        &format!("Role: {role}\nResult-For: {job}\nExit: exit status: 0\n"),
    )
    .expect("record reply")
}

const DONE: &str = r##"{"status":"done","exit":"exit status: 0","filtered":false,"text":"# Original\n","stderr":""}"##;

fn complete(h: &History, job: &str, result: &str, output: &str) -> String {
    event(
        h,
        &format!("Observation: tool-{job}\nResult: {result}\nOutput: {output}"),
    )
}

fn command(h: &History) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_longhand"));
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", h.root())
        .env("TOUCHSTONE_HISTORY", h.root())
        .current_dir(h.root());
    cmd
}

fn answer(h: &History, args: &[&str]) -> Output {
    command(h)
        .arg("answer")
        .args(args)
        .output()
        .expect("longhand answer")
}

fn rejected(h: &History, args: &[&str]) {
    let out = answer(h, args);
    assert!(!out.status.success(), "{args:?}: {out:?}");
    assert!(out.stdout.is_empty(), "{args:?}: {out:?}");
    assert!(!out.stderr.is_empty(), "{args:?}");
    if let [job] = args {
        let tip = h.tip(h.branch()).expect("before rejected lookup");
        let request = format!(r#"{{"description":"Read reply","ref":"answer:{job}"}}"#);
        let read = command(h)
            .args(["follow", &request])
            .output()
            .expect("follow");
        assert!(!read.status.success() && read.stdout.is_empty(), "{read:?}");
        assert_eq!(h.tip(h.branch()).expect("no receipt or retry"), tip);
    }
}

#[test]
fn prints_only_the_original_child_revision_after_an_edit() {
    let fixture = Fixture::new("edited");
    let h = &fixture.prime();
    let job = assignment(h);
    let original = reply(h, &job, "assistant");
    let completion = complete(h, &job, &job, DONE);
    let branch = format!("job-{job}");
    let edit = h
        .record(&branch, &original.source(), "Edited")
        .expect("edit");
    let out = answer(h, &[&job]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, format!("{}\n", original.revision).as_bytes());
    assert_eq!(h.tip(&branch).expect("child unchanged"), edit.revision);
    assert_eq!(h.tip(h.branch()).expect("parent unchanged"), completion);
}

#[test]
fn a_child_message_cannot_override_unknown_or_failed_completion() {
    let fixture = Fixture::new("unfinished");
    let h = &fixture.prime();
    let job = assignment(h);
    reply(h, &job, "assistant");
    rejected(h, &[&job]);
    assert_eq!(h.tip(h.branch()).expect("no retry"), job);
    let failed = complete(h, &job, &job, &DONE.replace("done", "failed"));
    rejected(h, &[&job]);
    assert_eq!(h.tip(h.branch()).expect("no retry"), failed);
}

#[test]
fn requires_one_full_agent_assignment_id() {
    let fixture = Fixture::new("ids");
    let h = &fixture.prime();
    let job = assignment(h);
    let original = reply(h, &job, "assistant");
    let completion = complete(h, &job, &job, DONE);
    let shell = event(h, "Action: Check\nTool: shell\nRun: command\n");
    h.fork(&format!("job-{shell}"), &job).expect("decoy branch");
    reply(h, &shell, "assistant");
    let tip = complete(h, &shell, &shell, DONE);
    for args in [
        &[][..],
        &["HEAD"],
        &[&job[..12]],
        &[&job, &job],
        &[&original.revision],
        &[&completion],
        &[&shell],
    ] {
        rejected(h, args);
    }
    assert_eq!(h.tip(h.branch()).expect("no writes"), tip);
}

#[test]
fn refuses_missing_wrong_role_or_ambiguous_child_evidence() {
    let fixture = Fixture::new("children");
    let h = &fixture.prime();
    let job = assignment(h);
    complete(h, &job, &job, DONE);
    rejected(h, &[&job]);
    reply(h, &job, "user");
    rejected(h, &[&job]);
    let other = assignment(h);
    reply(h, &other, "assistant");
    reply(h, &other, "assistant");
    complete(h, &other, &other, DONE);
    rejected(h, &[&other]);
}

#[test]
fn refuses_mismatched_or_conflicting_completions() {
    let fixture = Fixture::new("mismatch");
    let h = &fixture.prime();
    let job = assignment(h);
    let original = reply(h, &job, "assistant");
    complete(h, &job, &original.revision, DONE);
    rejected(h, &[&job]);
    let other = assignment(h);
    reply(h, &other, "assistant");
    complete(h, &other, &other, &DONE.replace("Original", "Different"));
    rejected(h, &[&other]);
    complete(h, &other, &other, DONE);
    rejected(h, &[&other]);
}

#[test]
fn resolve_only_in_the_submitting_checkout() {
    let fixture = Fixture::new("linked");
    let main = &fixture.prime();
    let branch = format!("job-{}", assignment(main));
    main.worktree(&branch).expect("submitter checkout");
    let submitter = &History::linked(&fixture.0.join(branch)).expect("linked submitter");
    // A real worker records its prompt before making any nested assignment.
    event(submitter, "Action: Start nested work\n");
    let job = assignment(submitter);
    let original = reply(submitter, &job, "assistant");
    complete(submitter, &job, &job, DONE);
    rejected(main, &[&job]);
    let out = answer(submitter, &[&job]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, format!("{}\n", original.revision).as_bytes());
}

#[test]
fn incomplete_child_or_duplicate_status_is_not_a_success() {
    let fixture = Fixture::new("invalid");
    let h = &fixture.prime();
    let job = assignment(h);
    reply(h, &job, "assistant\nStatus: incomplete");
    complete(h, &job, &job, DONE);
    rejected(h, &[&job]);
    let ambiguous = assignment(h);
    reply(h, &ambiguous, "assistant");
    let outputs = format!("{DONE}\nOutput: {{\"status\":\"failed\"}}");
    complete(h, &ambiguous, &ambiguous, &outputs);
    rejected(h, &[&ambiguous]);
    let other = assignment(h);
    reply(h, &other, "assistant");
    let conflicting = DONE.replace("done", r#"done","status":"failed"#);
    complete(h, &other, &other, &conflicting);
    rejected(h, &[&other]);
}
