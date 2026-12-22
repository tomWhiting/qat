//! Real processes and Git. The only agent is a local shell fixture.
use lodestone_json::Value;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};
use touchstone_history::History;
struct Fixture(PathBuf, History);
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove fixture");
    }
}
impl Fixture {
    fn new(name: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .canonicalize()
            .expect("target")
            .join(format!("ts-{}-{name}", std::process::id()));
        fs::create_dir(&root).expect("isolated directory");
        let history = History::create(&root.join("prime")).expect("history");
        Self(root, history)
    }
    fn child(&self, tool: &str, args: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ts"));
        command
            .current_dir(&self.0)
            .env("TOUCHSTONE_HOME", self.0.join("home"))
            .env("TOUCHSTONE_HISTORY", self.1.root())
            .env("TOUCHSTONE_AGENT", self.0.join("fixture"))
            .args([tool, args])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }
    fn call(&self, tool: &str, args: &str, input: &str) -> String {
        if input.is_empty() {
            return check(self.child(tool, args).output().expect("ts"));
        }
        let mut child = self
            .child(tool, args)
            .stdin(Stdio::piped())
            .spawn()
            .expect("ts");
        child
            .stdin
            .take()
            .expect("pipe")
            .write_all(input.as_bytes())
            .expect("write input");
        check(child.wait_with_output().expect("collect"))
    }
    fn wait(&self, id: &str) -> String {
        let start = Instant::now();
        while self
            .1
            .find_event(&format!("tool-{id}"))
            .expect("lookup")
            .is_none()
        {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "no result for {id}"
            );
            std::thread::sleep(Duration::from_millis(12));
        }
        self.call(
            "follow",
            &format!(r#"{{"description":"Read the outcome","ref":"{id}"}}"#),
            "",
        )
    }
}
fn check(out: Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Value::parse(&out.stdout).expect("valid JSON");
    String::from_utf8(out.stdout).expect("text")
}
fn items(response: &str) -> Vec<Value<'_>> {
    Value::parse(response.as_bytes())
        .expect("JSON")
        .children()
        .find(|c| c.key.expect("key").equals_str("items"))
        .expect("rows")
        .value
        .children()
        .map(|v| v.value)
        .collect()
}
fn id(response: &str) -> &str {
    let field = Value::parse(response.as_bytes())
        .expect("receipt")
        .children()
        .find(|c| c.key.expect("key").equals_str("ref"))
        .expect("ref")
        .value;
    std::str::from_utf8(field.raw())
        .expect("id")
        .trim_matches('"')
}

#[test]
fn old_words_new_interpretation() {
    let f = Fixture::new("mark");
    let h = &f.1;
    let one = h
        .message(
            "main",
            &h.tip("main").expect("tip"),
            "2026/12/19/000000",
            "The first idea\n",
        )
        .expect("message");
    let second = h
        .message(
            "main",
            &one.revision,
            "2026/12/19/000001",
            "A second idea\n",
        )
        .expect("message");
    let mut a = f
        .child("follow", r#"{"description":"Find ideas","ref":"messages"}"#)
        .spawn()
        .expect("select");
    let b = f
        .child(
            "bind",
            r#"{"description":"Keep them together","name":"Ideas"}"#,
        )
        .stdin(a.stdout.take().expect("stdout"))
        .output()
        .expect("bind");
    assert!(a.wait().expect("wait").success());
    let mark = check(b);
    assert!(mark.contains("The first idea") && mark.contains("A second idea"));
    assert!(mark.find(&second.revision) < mark.find(&one.revision));
    fs::write(h.root().join(one.path), "Rewritten").expect("edit");
    h.saves().expect("capture");
    let visit = f.call(
        "follow",
        &format!(
            r#"{{"description":"Read the original words","ref":["{}","{}"]}}"#,
            one.revision, second.revision
        ),
        "",
    );
    assert!(visit.contains("The first idea") && !visit.contains("Rewritten"));
    let filtered = f.call(
        "shell",
        r#"{"description":"Pick one","command":"grep second"}"#,
        &visit,
    );
    let single = f.call(
        "follow",
        r#"{"description":"Open that message"}"#,
        &filtered,
    );
    assert_eq!(items(&single).len(), 1);
    assert!(single.contains(&second.revision));
    let alias = f.call("bind", r#"{"description":"Another angle"}"#, &filtered);
    assert!(alias.contains("second idea") && !alias.contains("first idea"));
    let changed = f.call(
        "shell",
        r#"{"description":"Rewrite the row","command":"sed s/second/other/g"}"#,
        &filtered,
    );
    let new_mark = f.call(
        "bind",
        r#"{"description":"Keep the transformed words"}"#,
        &changed,
    );
    assert!(
        new_mark.contains("other idea") && !new_mark.contains("second idea"),
        "{new_mark}"
    );
    let reverse = f.call(
        "follow",
        &format!(
            r#"{{"description":"Find both bindings","ref":"{}"}}"#,
            second.revision
        ),
        "",
    );
    assert!(reverse.contains(id(&alias)) && reverse.contains(id(&mark)));
    let member = f.call(
        "shell",
        r#"{"description":"Only the first","command":"grep first"}"#,
        &mark,
    );
    assert!(member.contains("The first idea") && !member.contains("second idea"));
}

#[test]
fn descriptions_cannot_widen_a_selection_on_retry() {
    let f = Fixture::new("selection");
    let source =
        f.1.message(
            "main",
            &f.1.tip("main").expect("tip"),
            "2026/12/19/000000",
            "π\r\nprivate directions",
        )
        .expect("source")
        .revision;
    let cut = f
        .child("passage", &source)
        .arg("0..4")
        .output()
        .expect("cut");
    assert!(cut.status.success());
    let passage = std::str::from_utf8(&cut.stdout).expect("id").trim_end();
    let group = f.call(
        "bind",
        &format!(r#"{{"description":"Only the first line","refs":["{passage}"]}}"#),
        "",
    );
    // A retry reads Pipe fields from the original and Input fields from its
    // own event. Neither subject can add the unselected rest of the note.
    let first = f.call(
        "shell",
        &format!(r#"{{"description":"Pipe: {source}","command":"cat"}}"#),
        &group,
    );
    let retry = f.call(
        "follow",
        &format!(
            r#"{{"description":"Input: {source}","ref":"retry:{}","input":{{"command":"cat"}}}}"#,
            id(&first)
        ),
        "",
    );
    for receipt in [&first, &retry] {
        let rows = items(receipt);
        assert_eq!(rows.len(), 1, "{receipt}");
        assert_eq!(rows[0].raw(), items(&group)[0].raw());
    }
}

#[test]
fn no_accidental_execution() {
    let f = Fixture::new("retry");
    let action=f.call("shell",r#"{"description":"A failed attempt","command":"echo once >> count; echo detail >&2; exit 4"}"#,"");
    assert!(
        action.contains("failed") && action.contains("detail") && action.contains("properties")
    );
    let inspect = f.call("follow", r#"{"description":"Read the error"}"#, &action);
    assert!(inspect.contains("detail"));
    assert_eq!(
        fs::read_to_string(f.0.join("count")).expect("counter"),
        "once\n"
    );
    let retry_id = format!("retry:{}", id(&action));
    assert!(action.contains(&retry_id));
    let action_help = f.call(
        "follow",
        &format!(r#"{{"description":"Inspect retry","ref":"{retry_id}"}}"#),
        "",
    );
    assert!(action_help.contains("properties"));
    let rejected = format!(
        r#"{{"description":"Prevent broadcast","ref":["{retry_id}"],"input":{{"command":"echo bad >> count"}}}}"#
    );
    assert!(
        !f.child("follow", &rejected)
            .output()
            .expect("ts")
            .status
            .success()
    );
    let retry=f.call("follow",&format!(r#"{{"description":"Try a correction","ref":"{retry_id}","input":{{"command":"echo twice >> count; echo completed"}}}}"#),"");
    assert_ne!(id(&retry), id(&action));
    assert!(
        f.1.description(id(&retry))
            .expect("event")
            .contains(&format!("Previous: {}", id(&action)))
    );
    assert_eq!(
        fs::read_to_string(f.0.join("count")).expect("counter"),
        "once\ntwice\n"
    );
    let job = f.call(
        "shell",
        r#"{"description":"Collect in background","command":"printf complete","background":true}"#,
        "",
    );
    assert!(f.wait(id(&job)).contains("complete"));
}

#[cfg(unix)]
#[test]
fn project_and_history_are_independent() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new("agent");
    let file = f.0.join("fixture");
    fs::write(
        &file,
        "#!/bin/sh\nset -e\npwd\nprintf '%s\\n' \"$1\" \"$TOUCHSTONE_HISTORY\"\ncat\n",
    )
    .expect("script");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).expect("executable");
    let pin =
        f.1.message(
            "main",
            &f.1.tip("main").expect("tip"),
            "2026/12/19/010101",
            "words",
        )
        .expect("pin");
    let style = f.call(
        "bind",
        &format!(
            r#"{{"description":"Pin this","refs":["{}"]}}"#,
            pin.revision
        ),
        "",
    );
    {
        let tool = "agent";
        let job = f.call(
            tool,
            r#"{"description":"Send to fixture","prompt":"Read it"}"#,
            &style,
        );
        let result = f.wait(id(&job));
        let path = f.0.join(format!("job-{}", id(&job)));
        assert!(
            result.contains("words")
                && result.contains("Read it")
                && result.contains(path.to_str().expect("path")),
            "{result}"
        );
        assert!(result.contains(&format!("{}\\nRead it", f.0.display())));
        let h = History::linked(&path).expect("linked");
        let messages = h.messages(0).expect("child messages");
        assert_eq!(messages.lines().count(), 3);
        assert!(messages.contains("assistant · ") && messages.contains("user · Read it"));
        assert_eq!(f.1.messages(0).expect("parent messages").lines().count(), 1);
        assert_eq!(
            Command::new("git")
                .current_dir(&path)
                .args(["rev-parse", "HEAD~2"])
                .output()
                .expect("git")
                .stdout,
            format!("{}\n", id(&style)).as_bytes()
        );
    }
}

#[test]
fn refuse_ambiguous_input() {
    let f = Fixture::new("bad");
    for (tool, args) in [
        ("shell", r#"{"command":"touch should-not-run"}"#),
        (
            "shell",
            r#"{"description":"test","command":"touch should-not-run","command":"pwd"}"#,
        ),
        ("bind", r#"{"description":"test","refs":["main"]}"#),
        (
            "agent",
            r#"{"description":"test","prompt":"x","model":"y"}"#,
        ),
        ("follow", r#"{"description":"test","list":"all"}"#),
        ("bind", r#"{"description":"test","refs":[]}"#),
    ] {
        assert!(!f.child(tool, args).output().expect("ts").status.success());
    }
    #[cfg(unix)]
    assert!(
        !f.child(
            "shell",
            r#"{"description":"Empty upstream","command":"touch should-not-run"}"#
        )
        .stdin(Stdio::piped())
        .spawn()
        .expect("ts")
        .wait_with_output()
        .expect("empty pipe")
        .status
        .success()
    );
    assert!(!f.0.join("should-not-run").exists());
}

#[test]
fn shell_drains_both_streams_and_follow_keeps_the_tail() {
    let f = Fixture::new("large");
    let large = f.call(
        "shell",
        r#"{"description":"Drain both streams","command":"printf '%1500000sEND' x && printf '%1100000sERR' y >&2 && touch finished"}"#,
        "",
    );
    assert!(f.0.join("finished").exists());
    let saved = f.wait(id(&large));
    // A receipt is bounded. It keeps the end of each stream, states the
    // size and names the file that holds every byte.
    let mut reference = String::new();
    for receipt in [large, saved] {
        assert!(receipt.len() < 96 * 1024, "{} bytes", receipt.len());
        assert!(receipt.contains(&format!(r#""tail":"{}xEND""#, " ".repeat(8188))));
        assert!(receipt.contains(&format!(r#""stderr_tail":"{}yERR""#, " ".repeat(8188))));
        assert!(receipt.contains(r#":stdout","bytes":1500003"#), "{receipt}");
        assert!(receipt.contains(r#":stderr","bytes":1100003"#), "{receipt}");
        let end = receipt
            .find(r#":stdout","bytes""#)
            .expect("output reference");
        reference = receipt[end - 40..end].to_owned();
    }
    for (stream, expected) in [
        ("stdout", format!("{}xEND", " ".repeat(1_499_999))),
        ("stderr", format!("{}yERR", " ".repeat(1_099_999))),
    ] {
        let out = f
            .child("read", &format!("{reference}:{stream}"))
            .output()
            .expect("read");
        assert!(out.status.success());
        assert!(out.stdout == expected.as_bytes(), "{stream} differs");
    }
}

#[test]
fn independent_pipelines_join_in_request_order() {
    let f = Fixture::new("parallel");
    // The first must see the second start while it is running. A serial
    // implementation hits the deadline instead of getting a false pass.
    let batch = f.call("run", r#"[
        {"tool":"shell","description":"Wait for second","command":"until test -e ready; do if (( SECONDS > 4 )); then exit 1; fi; sleep 0.02; done; printf first"},
        {"tool":"shell","description":"Unblock first","command":"touch ready && printf second"},
        {"tool":"shell","description":"Third","command":"printf third","pipe":{"tool":"bind","description":"Keep third"}}
    ]"#,"");
    let joined = f.call("bind", r#"{"description":"Join in request order"}"#, &batch);
    let rows = items(&joined);
    assert_eq!(rows.len(), 3);
    for (row, expected) in rows.iter().zip(["first", "second", "third"]) {
        let text = row
            .children()
            .find(|c| c.key.expect("key").equals_str("text"))
            .expect("text");
        assert!(text.value.equals_str(expected), "{joined}");
    }

    let mixed = f
        .child(
            "run",
            r#"[
       {"tool":"follow","description":"Missing object","ref":"bad"},
       {"tool":"follow","description":"Still useful","ref":"bindings"}
    ]"#,
        )
        .output()
        .expect("partial batch");
    assert!(!mixed.status.success());
    let result = Value::parse(&mixed.stdout).expect("valid partial results");
    let mut lanes = result.children();
    assert!(
        lanes
            .next()
            .expect("failure")
            .value
            .children()
            .any(|c| c.key.expect("key").equals_str("error"))
    );
    assert!(
        lanes
            .next()
            .expect("success")
            .value
            .children()
            .any(|c| c.key.expect("key").equals_str("items"))
    );
}

#[test]
fn explicit_link_projection_is_followable() {
    let f = Fixture::new("project");
    let a = f.call(
        "shell",
        r#"{"description":"First","command":"printf alpha"}"#,
        "",
    );
    let b = f.call(
        "shell",
        r#"{"description":"Second","command":"printf beta"}"#,
        "",
    );
    let mark = f.call(
        "bind",
        &format!(
            r#"{{"description":"Shared","refs":["{}","{}"]}}"#,
            id(&a),
            id(&b)
        ),
        "",
    );
    let selected=f.call("shell",&format!(r#"{{"description":"Return one JSON reference array","command":"printf '[\"{}\"]'","pipe":{{"tool":"follow","description":"Reopen the binding"}}}}"#,id(&mark)),"");
    assert_eq!(items(&selected).len(), 1);
    assert!(
        selected.contains(id(&mark)) && selected.contains("member"),
        "{selected}"
    );
}
