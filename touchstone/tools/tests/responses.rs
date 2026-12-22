//! Only the transport is substituted. The CLI, SSE decoder, tool loop and Git are real.
#![cfg(all(target_os = "macos", feature = "responses-fixture"))]
use responses_sdk::Json;
use std::{
    fs, io,
    io::{BufRead, BufReader, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

struct Case(PathBuf);

impl Drop for Case {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove private history");
    }
}

impl Case {
    fn new(name: &str) -> io::Result<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .canonicalize()?
            .join(format!("responses-{name}-{}", std::process::id()));
        fs::create_dir(&root)?;
        let case = Self(root);
        let folder = case.0.join(".touchstone/chatgpt");
        fs::create_dir_all(&folder)?;
        let session = folder.join("session.json");
        fs::write(
            &session,
            r#"{"access":"fixture-access","scope":"chatgpt.tokens.use.direct","expires":4102444800}"#,
        )?;
        fs::set_permissions(&session, fs::Permissions::from_mode(0o600))?;
        fs::write(
            folder.join("models.json"),
            r#"[{"slug":"test","display_name":"Test","visibility":"list"}]"#,
        )?;
        let peer = case.0.join("peer");
        fs::write(
            &peer,
            r"#!/bin/sh
set -eu
n=1
while [ -f post.$n ]; do n=$((n+1)); done
cat >post.$n
exec cat reply.$n
",
        )?;
        fs::set_permissions(peer, fs::Permissions::from_mode(0o700))?;
        Ok(case)
    }

    fn post(&self, n: usize) -> Json {
        let bytes = fs::read(self.0.join(format!("post.{n}"))).expect("POST");
        Json::parse(&bytes).expect("request JSON")
    }

    fn reply(&self, n: usize, body: &str) -> io::Result<()> {
        fs::write(self.0.join(format!("reply.{n}")), body)
    }

    fn command(&self, select: bool) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ts"));
        cmd.env_clear()
            .current_dir(&self.0)
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &self.0)
            .env("TOUCHSTONE_RESPONSES_FIXTURE", self.0.join("peer"));
        if select {
            cmd.env("TOUCHSTONE_PROVIDER", "responses")
                .env("TOUCHSTONE_MODEL", "test");
        }
        cmd
    }

    // Only a fresh conversation sees the provider and model in its environment.
    // Optionally send a follow-up on the same connection after publication.
    fn exchange(
        &self,
        id: &str,
        request: &str,
        mut gate: Option<fs::File>,
        next: Option<&str>,
    ) -> io::Result<Vec<Json>> {
        let mut client = self
            .command(id.is_empty())
            .arg("--stdio")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut input = client.stdin.take().expect("client input");
        writeln!(input, r#"{{"thread":"{id}",{request}}}"#)?;
        let mut pending = next.map(|packet| (input, packet));
        let reader = BufReader::new(client.stdout.take().expect("client output"));
        let (tx, rx) = mpsc::sync_channel(1);
        let drain = thread::spawn(move || {
            for line in reader.lines() {
                tx.send(line).expect("client listening");
            }
        });
        let mut frames = Vec::new();
        loop {
            let line = match rx.recv_timeout(Duration::from_secs(15)) {
                Ok(line) => line?,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    drop(gate);
                    client.kill()?;
                    client.wait()?;
                    panic!("stalled client after {frames:?}");
                }
            };
            let row = Json::parse(line.as_bytes()).expect("client JSON");
            if matches!(field(&row, "event"), "done" | "error")
                && let Some((mut pipe, packet)) = pending.take()
                && field(&row, "event") == "done"
            {
                let id = field(frame(&frames, "session"), "thread");
                writeln!(pipe, r#"{{"thread":"{id}",{packet}}}"#)?;
            }
            if field(&row, "event") == "delta"
                && field(&row, "text") == "Measure"
                && let Some(mut pipe) = gate.take()
            {
                assert_eq!(field(&row, "id"), "answer");
                pipe.write_all(answer("plan", PLAN).as_bytes())?;
            }
            frames.push(row);
        }
        drain.join().expect("client reader");
        assert!(client.wait()?.success());
        assert!(gate.is_none(), "no preview before completion: {frames:?}");
        Ok(frames)
    }

    fn packet(&self, id: &str, request: &str) -> io::Result<Vec<Json>> {
        self.exchange(id, request, None, None)
    }

    fn restricted_child(&self, repo: &Path, binding: &str) -> io::Result<()> {
        let profiles = self.0.join(".touchstone/profiles");
        fs::create_dir_all(&profiles)?;
        fs::write(
            profiles.join("reader.md"),
            "---\ntools: []\n---\nPrivate instructions",
        )?;
        self.reply(2, &answer("child", "Private result"))?;
        let out = self.command(true)
            .env("TOUCHSTONE_HISTORY", repo)
            .arg("agent")
            .arg(format!(r#"{{"description":"Review","anchor":"{binding}","profile":"reader","prompt":"Check this word"}}"#))
            .output()?;
        assert!(out.status.success(), "{out:?}");
        let job = Json::parse(&out.stdout).expect("assignment");
        let key = format!("tool-{}", field(&job, "ref"));
        let history = touchstone_history::History::open(repo)?;
        let deadline = Instant::now() + Duration::from_secs(15);
        // The CLI returns a job ID. Only the published outcome proves completion.
        loop {
            if let Some((_, event)) = history.find_event(&key)? {
                assert!(event.contains("Private result"), "{event}");
                break;
            }
            assert!(Instant::now() < deadline, "no result for {key}");
            thread::sleep(Duration::from_millis(25));
        }
        let child = self.post(2);
        assert!(child.get("tools").is_none());
        let [user] = array(&child, "input") else {
            panic!("unexpected inherited messages")
        };
        let [selection, task] = array(user, "content") else {
            panic!("expected the selected row and task")
        };
        assert!(field(selection, "text").contains(r#""text":"memory""#));
        assert_eq!(
            field(task, "text"),
            "Private instructions\n\n---\n\nCheck this word"
        );
        let payload = child.to_text();
        assert!(!payload.contains(PLAN) && !payload.contains("Draft a plan"));
        assert_eq!(payload.matches("Private instructions").count(), 1);
        Ok(())
    }
}

fn field<'a>(item: &'a Json, key: &str) -> &'a str {
    item.get(key).and_then(Json::as_str).unwrap_or_default()
}

fn array<'a>(item: &'a Json, key: &str) -> &'a [Json] {
    item.get(key).and_then(Json::as_array).expect("array")
}

fn frame<'a>(frames: &'a [Json], event: &str) -> &'a Json {
    frames
        .iter()
        .find(|row| field(row, "event") == event)
        .unwrap_or_else(|| panic!("no {event} in {frames:?}"))
}

fn log(repo: &Path) -> io::Result<String> {
    let out = Command::new("git")
        .current_dir(repo)
        .args(["log", "--format=%B"])
        .output()?;
    assert!(out.status.success());
    String::from_utf8(out.stdout).map_err(io::Error::other)
}

const PROPOSAL: &str = r#"data: {"type":"response.output_item.added","output_index":0,"item":{"type":"function_call","id":"fc_7","call_id":"call_7","namespace":"touchstone","name":"follow","arguments":"","status":"in_progress"}}

"#;
const PLAN: &str = "Measure memory on open.";
const PREVIEW: &str = r#"data: {"type":"response.output_item.added","output_index":0,"item":{"type":"message","id":"msg","phase":"final_answer","role":"assistant","status":"in_progress","content":[]}}

data: {"type":"response.output_text.delta","output_index":0,"content_index":0,"item_id":"msg","delta":"Measure"}

"#;

fn completed(id: &str, output: &str) -> String {
    format!(
        r#"data: {{"type":"response.completed","response":{{"id":"resp_{id}","model":"test","status":"completed","output":[{output}],"usage":{{"input_tokens":41,"input_tokens_details":{{"cached_tokens":17}},"output_tokens":2,"total_tokens":43}}}}}}

"#
    )
}

fn answer(id: &str, text: &str) -> String {
    completed(
        id,
        &format!(
            r#"{{"type":"message","id":"msg","role":"assistant","phase":"final_answer","status":"completed","content":[{{"type":"output_text","text":"{text}","annotations":[]}}]}}"#
        ),
    )
}

#[test]
fn follow_a_kept_passage_after_an_editor_save_and_restart() -> io::Result<()> {
    let case = Case::new("follow")?;
    // Feed just the preview through a FIFO. The client releases the final
    // message only after reading the corresponding delta on its own stdout.
    let path = case.0.join("reply.1");
    assert!(Command::new("mkfifo").arg(&path).status()?.success());
    let mut pipe = fs::File::options().read(true).write(true).open(path)?;
    pipe.write_all(PREVIEW.as_bytes())?;
    let first = case.exchange(
        "",
        r#""op":"send","run":"one","text":"Draft a plan""#,
        Some(pipe),
        None,
    )?;
    assert_eq!(field(frame(&first, "item"), "text"), PLAN);
    frame(&first, "done");
    let id = field(frame(&first, "session"), "thread");
    let repo = case.0.join(".touchstone/sessions").join(id).join("prime");
    let request = case.post(1);
    assert_eq!(request.get("stream"), Some(&Json::Bool(true)));
    assert_eq!(request.get("store"), Some(&Json::Bool(false)));
    let namespaces = array(&request, "tools");
    assert_eq!(namespaces.len(), 1);
    assert_eq!(field(&namespaces[0], "type"), "namespace");
    assert_eq!(field(&namespaces[0], "name"), "touchstone");
    let mut tools = array(&namespaces[0], "tools")
        .iter()
        .map(|t| field(t, "name"))
        .collect::<Vec<_>>();
    tools.sort_unstable();
    assert_eq!(tools, ["agent", "bind", "follow", "shell"]);
    let selection = r#""op":"reference","run":"keep","action":"keep","argument":"","selection":[{"run":"one","id":"answer","text":"Measure memory on open.","start":8,"end":14}]"#;
    let kept = case.packet(id, selection)?;
    let binding = field(frame(&kept, "control"), "result")
        .strip_prefix("Kept ")
        .expect("binding");
    let history = log(&repo)?;
    let passage = history
        .lines()
        .find_map(|s| s.strip_prefix("Members: "))
        .expect("kept member");
    let file = history
        .lines()
        .find_map(|s| s.strip_prefix("Body: "))
        .expect("answer path");
    assert_eq!(fs::read_to_string(repo.join(file))?, PLAN);
    fs::write(repo.join(file), "Measure startup on open.")?;
    case.restricted_child(&repo, binding)?;
    let call = format!(
        r#"{{"type":"function_call","id":"fc_7","call_id":"call_7","namespace":"touchstone","name":"follow","arguments":"{{\"description\":\"Read the passage\",\"ref\":\"{passage}\"}}","status":"completed"}}"#
    );
    case.reply(3, &format!("{PROPOSAL}{}", completed("inspect", &call)))?;
    case.reply(4, &answer("found", "It was memory."))?;
    case.reply(5, &answer("warm", "Yes."))?;
    let second = case.exchange(
        id,
        r#""op":"send","run":"two","text":"Recall the passage""#,
        None,
        Some(r#""op":"send","run":"three","text":"Was it measured?""#),
    )?;
    frame(&second, "done");
    assert_eq!(field(frame(&second, "item"), "text"), "It was memory.");
    let stages = second
        .iter()
        .filter(|row| field(row, "id") == "call_7")
        .map(|row| field(row, "status"))
        .collect::<Vec<_>>();
    assert_eq!(stages, ["proposed", "running", "completed"]);
    let resumed = case.post(3);
    assert_eq!(field(&resumed, "model"), "test");
    assert_eq!(resumed.get("instructions"), request.get("instructions"));
    assert!(resumed.to_text().contains(PLAN));
    assert!(!resumed.to_text().contains("Measure startup"));
    assert!(!resumed.to_text().contains("Private"));
    let continuation = case.post(4);
    let result = array(&continuation, "input").last().expect("tool result");
    assert_eq!(field(result, "type"), "function_call_output");
    assert_eq!(field(result, "call_id"), "call_7");
    let receipt = Json::parse(field(result, "output").as_bytes()).expect("Follow receipt");
    let [item] = array(&receipt, "items") else {
        panic!("expected one passage")
    };
    assert_eq!(field(item, "ref"), passage);
    assert_eq!(field(item, "text"), "memory");
    warm_turn(&case, &second, &continuation);
    let history = log(&repo)?;
    assert!(history.contains("Event: save"));
    let receipts = history
        .lines()
        .filter_map(|line| line.strip_prefix("Responses: "))
        .collect::<Vec<_>>();
    for id in ["resp_plan", "resp_inspect", "resp_found", "resp_warm"] {
        let matching = receipts
            .iter()
            .filter(|row| row.contains(id))
            .collect::<Vec<_>>();
        let [row] = matching.as_slice() else {
            panic!("expected one {id} in {receipts:?}")
        };
        assert!(row.contains("req_fixture") && row.contains(r#""cached_tokens":17"#));
    }
    assert_eq!(history.matches("Responses-Call: \"call_7\"").count(), 1);
    Ok(())
}

fn warm_turn(case: &Case, frames: &[Json], continuation: &Json) {
    assert_eq!(field(frames.last().expect("publication"), "event"), "done");
    assert!(
        frames
            .iter()
            .any(|row| field(row, "run") == "three" && field(row, "text") == "Yes.")
    );
    let post = case.post(5);
    assert!(post.get("previous_response_id").is_none());
    let previous = array(continuation, "input");
    let input = array(&post, "input");
    assert!(input.starts_with(previous));
    let [answer, next] = &input[previous.len()..] else {
        panic!("expected the completed answer and new prompt")
    };
    assert_eq!(field(answer, "role"), "assistant");
    assert_eq!(field(answer, "phase"), "final_answer");
    assert!(answer.to_text().contains("It was memory."));
    assert_eq!(field(next, "role"), "user");
    assert_eq!(
        field(&array(next, "content")[0], "text"),
        "Was it measured?"
    );
}

#[test]
fn interrupted_preview_is_neither_an_answer_nor_a_reason_to_retry() -> io::Result<()> {
    let case = Case::new("lost")?;
    let created = "data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_lost\",\"status\":\"in_progress\"}}\n\n";
    case.reply(1, &format!("{created}{PREVIEW}{PROPOSAL}"))?;
    let send = r#""op":"send","run":"lost","text":"uncertain prompt""#;
    let failed = case.packet("", send)?;
    let id = field(frame(&failed, "session"), "thread");
    let repo = case.0.join(".touchstone/sessions").join(id).join("prime");
    frame(&failed, "delta");
    frame(&failed, "error");
    assert_eq!(field(frame(&failed, "tool"), "status"), "proposed");
    assert!(!log(&repo)?.contains("Responses-Call:"));
    assert!(!failed.iter().any(|row| field(row, "event") == "done"));
    let history = log(&repo)?;
    assert!(history.contains("Delivery: unknown"));
    assert!(history.contains("resp_lost") && history.contains("req_fixture"));
    let keep = case.packet(
        id,
        r#""op":"reference","run":"keep","action":"keep","argument":"","latest":"lost""#,
    )?;
    assert!(field(frame(&keep, "control"), "error").contains("nothing kept"));
    let replay = case.packet(id, send)?;
    frame(&replay, "error");
    assert!(!case.0.join("post.2").exists());
    case.reply(2, &answer("new", "Fresh answer"))?;
    let next = case.packet(id, r#""op":"send","run":"new","text":"explicit attempt""#)?;
    assert_eq!(field(frame(&next, "item"), "text"), "Fresh answer");
    frame(&next, "done");
    let body = case.post(2).to_text();
    assert!(body.contains("explicit attempt") && !body.contains("uncertain prompt"));
    assert!(!case.0.join("post.3").exists());
    Ok(())
}

#[test]
fn websocket_streams_and_keeps_the_previous_answer() -> io::Result<()> {
    let case = Case::new("websocket")?;
    fs::write(
        case.0.join(".touchstone/settings.json"),
        r#"{"responses_transport":"websocket"}"#,
    )?;
    case.reply(1, &format!("{PREVIEW}{}", answer("first", "First answer")))?;
    case.reply(2, &answer("second", "Second answer"))?;
    let events = case.exchange(
        "",
        r#""op":"send","run":"first","text":"First""#,
        None,
        Some(r#""op":"send","run":"second","text":"Second""#),
    )?;
    frame(&events, "delta");
    assert_eq!(
        field(frame(&events, "usage"), "text"),
        "41 in · 17 cached · 2 out"
    );
    assert!(
        events
            .iter()
            .any(|row| field(row, "text") == "Second answer")
    );
    let post = case.post(2);
    assert_eq!(field(&post, "type"), "response.create");
    assert!(post.get("stream").is_none());
    assert!(post.to_text().contains("First answer"));
    Ok(())
}

#[test]
fn preflight_failures_never_send_or_downgrade() -> io::Result<()> {
    let case = Case::new("invalid")?;
    for (setting, value, expected) in [
        (
            "TOUCHSTONE_RESPONSES_TRANSPORT",
            "other",
            "responses_transport",
        ),
        ("TOUCHSTONE_RESPONSES_INPUT_BYTES", "2", "INPUT_BYTES"),
        ("TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS", "0", "TIMEOUT"),
        (
            "TOUCHSTONE_RESPONSES_URL",
            "http://127.0.0.1.example/v1",
            "URL",
        ),
        ("settings", r#"{"responses_store":true}"#, "responses_store"),
        (
            "settings",
            r#"{"responses_previous_response_id":true}"#,
            "WebSocket",
        ),
        ("grant", "wrong-scope", "longhand login"),
        ("grant", "expired", "longhand login"),
        ("grant", "missing", "longhand login"),
    ] {
        let mut command = case.command(true);
        let session = case.0.join(".touchstone/chatgpt/session.json");
        let settings = case.0.join(".touchstone/settings.json");
        if settings.exists() {
            fs::remove_file(&settings)?;
        }
        match (setting, value) {
            ("settings", text) => fs::write(settings, text)?,
            ("grant", "wrong-scope") => fs::write(
                &session,
                r#"{"access":"fixture-access","scope":"openid","expires":4102444800}"#,
            )?,
            ("grant", "expired") => fs::write(
                &session,
                r#"{"access":"fixture-access","scope":"chatgpt.tokens.use.direct","expires":1}"#,
            )?,
            ("grant", "missing") => fs::remove_file(session)?,
            _ => {
                command.env(setting, value);
            }
        }
        let mut child = command
            .arg("--stdio")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        writeln!(
            child.stdin.take().expect("input"),
            r#"{{"op":"send","run":"test","thread":"","text":"check"}} "#
        )?;
        let out = child.wait_with_output()?;
        assert!(out.status.success());
        let frames = String::from_utf8(out.stdout).expect("JSON");
        let rows = frames
            .lines()
            .map(|line| Json::parse(line.as_bytes()).expect("frame"))
            .collect::<Vec<_>>();
        let id = field(frame(&rows, "session"), "thread");
        let repo = case.0.join(".touchstone/sessions").join(id).join("prime");
        assert!(
            field(frame(&rows, "error"), "text").contains(expected),
            "{frames}"
        );
        assert!(!frames.contains("fixture-access"));
        assert!(log(&repo)?.contains("Delivery: rejected"));
        assert!(!case.0.join("post.1").exists());
    }
    Ok(())
}

#[test]
fn websocket_batch_joins_each_result_and_keeps_the_grant_out_of_shell() -> io::Result<()> {
    let case = Case::new("batch")?;
    fs::write(
        case.0.join(".touchstone/settings.json"),
        r#"{"responses_transport":"websocket"}"#,
    )?;
    case.reply(1, &answer("source", "Original words"))?;
    let first = case.packet("", r#""op":"send","run":"one","text":"Begin""#)?;
    let id = field(frame(&first, "session"), "thread");
    let repo = case.0.join(".touchstone/sessions").join(id).join("prime");
    let history = touchstone_history::History::open(&repo)?;
    let pin = history.tip("main")?;
    let calls = format!(
        r#"{{"type":"function_call","id":"fc_a","call_id":"a","name":"shell","arguments":"{{\"description\":\"Check environment\",\"command\":\"if ! env | grep -q 'fixture-access'; then printf public; fi\"}}","status":"completed"}},
        {{"type":"function_call","id":"fc_b","call_id":"b","name":"bind","arguments":"{{\"description\":\"Keep source\",\"refs\":[\"{pin}\"]}}","status":"completed"}}"#
    );
    case.reply(2, &completed("tools", &calls.replace('\n', "")))?;
    case.reply(3, &answer("bound", "Kept"))?;
    let frames = case.packet(id, r#""op":"send","run":"two","text":"Check and bind""#)?;
    frame(&frames, "done");
    let request = case.post(3);
    let input = array(&request, "input");
    let [a, b] = &input[input.len() - 2..] else {
        panic!("two results")
    };
    assert_eq!(field(a, "call_id"), "a");
    assert_eq!(field(b, "call_id"), "b");
    let shell = Json::parse(field(a, "output").as_bytes()).expect("Shell receipt");
    assert_eq!(field(&array(&shell, "items")[0], "text"), "public");
    let binding = Json::parse(field(b, "output").as_bytes()).expect("Bind receipt");
    assert_eq!(field(&array(&binding, "items")[0], "ref"), pin);
    assert!(log(&repo)?.contains(r#""transport":"websocket""#));
    Ok(())
}

fn function_call(id: &str, name: &str, arguments: String) -> String {
    let args = Json::String(arguments).to_text();
    format!(
        r#"{{"type":"function_call","id":"fc_{id}","call_id":"{id}","name":"{name}","arguments":{args},"status":"completed"}}"#
    )
}

#[test]
fn receipt_choice_reaches_the_next_model_input_without_changing_other_calls() -> io::Result<()> {
    let case = Case::new("receipts")?;
    // Identical pairs in one turn. Measure what the peer actually receives,
    // not the terminal preview or the amount stored in the Git checkout.
    let shell = |id, command, option| {
        function_call(
            id,
            "shell",
            format!(r#"{{"description":"Compare receipts","command":"{command}"{option}}}"#),
        )
    };
    let large = "printf '%49152s' X; printf warned >&2";
    let calls = [
        shell("s1", "printf hello", ""),
        shell("s2", "printf hello", r#","brief":true"#),
        shell("s3", large, ""),
        shell("s4", large, r#","refs_only":true"#),
    ]
    .join(",");
    case.reply(1, &completed("tools", &calls))?;
    case.reply(2, &answer("end", "Checked"))?;
    let frames = case.packet("", r#""op":"send","run":"one","text":"Receipts""#)?;
    frame(&frames, "done");
    let request = case.post(2);
    check_receipt_options(&request);
    let results = array(&request, "input");
    let [normal, brief, preview, refs] = ["s1", "s2", "s3", "s4"].map(|id| {
        results
            .iter()
            .find(|v| field(v, "type") == "function_call_output" && field(v, "call_id") == id)
            .expect("paired result")
    });
    for (full, opted) in [(normal, brief), (preview, refs)] {
        let sizes = [full, opted].map(|v| v.to_text().len());
        eprintln!(
            "{} vs {}: {} -> {} serialized bytes",
            field(full, "call_id"),
            field(opted, "call_id"),
            sizes[0],
            sizes[1]
        );
        assert!(sizes[1] * 2 < sizes[0]);
    }
    assert!(field(normal, "output").contains("retry:"));
    assert!(field(brief, "output").contains("hello") && !field(brief, "output").contains("retry:"));
    assert!(field(preview, "output").contains("warned"));
    let raw = field(refs, "output");
    assert!(!raw.contains("warned") && raw.len() < 640);
    let result = Json::parse(raw.as_bytes()).expect("receipt");
    let output = array(&result, "items")[0].get("output").expect("output");
    let stderr = field(output.get("stderr").expect("stderr"), "ref");
    let pin = field(&result, "result");
    let more = [
        function_call(
            "b",
            "bind",
            format!(r#"{{"description":"Pin","refs":["{pin}"],"brief":true}}"#),
        ),
        function_call(
            "f",
            "follow",
            format!(r#"{{"description":"Passage","ref":"{stderr}:1..4"}}"#),
        ),
    ]
    .join(",");
    case.reply(3, &completed("more", &more))?;
    case.reply(4, &answer("end2", "Read"))?;
    let id = field(frame(&frames, "session"), "thread");
    frame(
        &case.packet(id, r#""op":"send","run":"two","text":"Read""#)?,
        "done",
    );
    let request = case.post(4);
    let input = array(&request, "input");
    let [bind, follow] = &input[input.len() - 2..] else {
        panic!("two calls")
    };
    let binding = Json::parse(field(bind, "output").as_bytes()).expect("binding");
    assert_eq!(array(&binding, "items"), &[] as &[Json]);
    assert_eq!(field(&array(&binding, "links")[0], "ref"), pin);
    let read = Json::parse(field(follow, "output").as_bytes()).expect("passage");
    assert_eq!(field(&array(&read, "items")[0], "text"), "arn");
    Ok(())
}

fn check_receipt_options(request: &Json) {
    let tools = array(&array(request, "tools")[0], "tools");
    for (tool, name) in [
        ("shell", "brief"),
        ("shell", "refs_only"),
        ("bind", "brief"),
    ] {
        let schema = tools
            .iter()
            .find(|t| field(t, "name") == tool)
            .expect("declared")
            .get("parameters")
            .expect("parameters");
        let arg = schema
            .get("properties")
            .expect("properties")
            .get(name)
            .expect("argument");
        assert_eq!(field(arg, "type"), "boolean");
        assert!(
            !array(schema, "required")
                .iter()
                .any(|v| v.as_str() == Some(name))
        );
    }
}
