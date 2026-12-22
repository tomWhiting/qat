//! Plain bindings share Git receipts with JSON callers; no provider is needed.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Each test owns a private checkout, CLI output and expected receipt IDs"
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
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .join(format!("groups-{case}-{}", std::process::id()));
        fs::create_dir(&dir).expect("own fixture directory");
        Self(dir)
    }

    fn prime(&self) -> History {
        History::create(&self.0.join("prime")).expect("private history")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("clean up private checkouts");
    }
}

fn tip(h: &History) -> String {
    h.tip(h.branch()).expect("branch tip")
}

fn message(h: &History, role: &str) -> Pin {
    h.observed(
        h.branch(),
        &tip(h),
        "2026/12/21/010203",
        "Same text",
        &format!("Role: {role}\n"),
    )
    .expect("record original")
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
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).expect("UTF-8 stdout")
}

fn rejected(h: &History, args: &[&str]) -> String {
    let out = cli(h, args);
    assert!(!out.status.success(), "{args:?}");
    assert!(out.stdout.is_empty(), "{args:?}");
    assert!(!out.stderr.is_empty(), "{args:?}");
    String::from_utf8(out.stderr).expect("UTF-8 diagnostic")
}

#[test]
fn nested_members_are_direct_ordered_and_read_only() {
    let fixture = Fixture::new("nested");
    let h = &fixture.prime();
    let a = message(h, "note").revision;
    let b = message(h, "user").revision;
    let json = format!(r#"{{"description":"Pair","refs":["{b}","{a}"]}}"#);
    let receipt = ok(h, &["bind", &json]);
    let pair = tip(h);
    assert!(receipt.contains(&format!(r#""ref":"{pair}""#)));
    let out = ok(h, &["bind", "--name", r#"A "pair""#, &pair, &a, &pair]);
    let group = tip(h);
    assert_eq!(out, format!("{group}\n"));
    let meta = h.metadata(&group).expect("ordinary receipt");
    assert!(meta.lines().any(|line| line == r#"Name: A "pair""#));
    assert!(meta.contains(r#""brief":true"#));
    assert_eq!(
        ok(h, &["members", &group]),
        format!("{pair}\n{a}\n{pair}\n")
    );
    assert_eq!(ok(h, &["members", &pair]), format!("{b}\n{a}\n"));
    rejected(h, &["members", &group, &pair]);
    assert_eq!(tip(h), group);
}

#[test]
fn grouping_an_action_does_not_invoke_it() {
    let fixture = Fixture::new("action");
    let h = &fixture.prime();
    let meta = r#"Action: Test
Tool: shell
Call: {"description":"Test","command":"touch unexpected"}
Run: command
"#;
    let action = h.event(h.branch(), &tip(h), meta).expect("stored action");
    let out = ok(h, &["bind", &action]);
    assert_eq!(out, format!("{}\n", tip(h)));
    assert_eq!(ok(h, &["members", out.trim_end()]), format!("{action}\n"));
    rejected(h, &["bind", &format!("retry:{action}")]);
    assert!(!h.root().join("unexpected").exists());
}

#[test]
fn last_uses_originals_on_the_selected_branch_across_pages() {
    let fixture = Fixture::new("last");
    let main = &fixture.prime();
    message(main, "assistant");
    let question = message(main, "user");
    main.fork("job-test", &question.revision).expect("fork");
    main.worktree("job-test").expect("checkout");
    let h = &History::linked(&fixture.0.join("job-test")).expect("linked history");
    let other = message(main, "assistant");
    let answer = message(h, "assistant");
    h.record(h.branch(), &answer.source(), "Revised")
        .expect("edit");
    // The question is the next page's first ID, not part of the first 32.
    for _ in 0..30 {
        message(h, "commentary");
    }
    message(h, "note");
    let out = ok(h, &["bind", "--name", "Exchange", "--last", "2"]);
    let group = tip(h);
    assert_eq!(out, format!("{group}\n"));
    assert_eq!(
        ok(h, &["members", &group]),
        format!("{}\n{}\n", question.revision, answer.revision)
    );
    assert_eq!(tip(main), other.revision);
}

#[test]
fn invalid_requests_do_not_publish_partial_bindings() {
    let fixture = Fixture::new("reject");
    let h = &fixture.prime();
    message(h, "note");
    let id = message(h, "user").revision;
    for args in [
        &["bind"][..],
        &["bind", "--name"],
        &["bind", "--name", "label"],
        &["bind", "--name", "bad\nname", &id],
        &["bind", &id, "unknown"],
        &["bind", "--last"],
        &["bind", "--last", "0"],
        &["bind", "--last", "-1"],
        &["bind", "--last", "two"],
        &["bind", "--last", "1", &id],
        &["bind", &id, "--last", "1"],
        &["members"],
        &["members", &id],
    ] {
        rejected(h, args);
    }
    assert!(rejected(h, &["bind", "--last", "2"]).contains("found 1"));
    assert!(rejected(h, &["bind", "--last", "257"]).contains("256"));
    assert_eq!(tip(h), id);
    let malformed = h
        .event(
            h.branch(),
            &id,
            &format!("Tool: bind\nMembers: {id} HEAD\n"),
        )
        .expect("malformed binding");
    rejected(h, &["members", &malformed]);
    let group = ok(h, &["bind", "--last", "1"]);
    assert_eq!(ok(h, &["members", group.trim_end()]), format!("{id}\n"));
}
