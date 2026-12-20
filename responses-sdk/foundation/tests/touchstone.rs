//! Runs the built worker the way Touchstone runs a launcher: the assignment
//! as the only argument, selected rows on standard input and settings in the
//! environment. The peer is a listener on 127.0.0.1 inside this process, and
//! the key is a dummy. Nothing leaves the machine.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test fixtures own one small request and reply each"
)]

use responses_sdk::Json;
use std::{
    io::{ErrorKind, Read as _, Write as _},
    net::{TcpListener, TcpStream},
    process::{Command, Output, Stdio},
    sync::mpsc::{self, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const KEY: &str = "sk-dummy-0123456789";
const SYSTEM: &str = "Read history at $TOUCHSTONE_HISTORY.\nQuote \"exactly\".";

/// What the peer does once it has read a request.
enum Reply {
    Send(u16, &'static str),
    /// Keep the connection open and silent until the test has finished.
    Hold,
}

struct Peer {
    url: String,
    listener: TcpListener,
    /// Yields the bytes of the one request served.
    served: JoinHandle<Vec<u8>>,
    /// Dropping this releases a held connection.
    release: Sender<()>,
}

impl Peer {
    fn start(reply: Reply) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let url = format!("http://{}/v1", listener.local_addr().expect("address"));
        let accepting = listener.try_clone().expect("clone listener");
        let (release, held) = mpsc::channel::<()>();
        let served = thread::spawn(move || {
            let (mut stream, _) = accepting.accept().expect("accept");
            let request = read_request(&mut stream);
            match reply {
                Reply::Send(status, body) => {
                    let head = format!(
                        "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nX-Request-Id: req_fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    stream.write_all(head.as_bytes()).expect("write head");
                    stream.write_all(body.as_bytes()).expect("write body");
                }
                Reply::Hold => {
                    let _ = held.recv();
                }
            }
            request
        });
        Self {
            url,
            listener,
            served,
            release,
        }
    }

    /// The request served, after checking that no second connection came.
    fn finish(self) -> Vec<u8> {
        drop(self.release);
        let request = self.served.join().expect("peer thread");
        self.listener.set_nonblocking(true).expect("nonblocking");
        match self.listener.accept() {
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            other => panic!("a second connection was made: {other:?}"),
        }
        request
    }
}

fn read_request(stream: &mut TcpStream) -> Vec<u8> {
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .expect("read timeout");
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
            let length: usize = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .map_or(0, |value| value.trim().parse().expect("content length"));
            if bytes.len() >= end + 4 + length {
                return bytes;
            }
        }
        let read = stream.read(&mut chunk).expect("read request");
        assert_ne!(read, 0, "the request ended early");
        bytes.extend_from_slice(&chunk[..read]);
    }
}

fn worker(url: &str, seconds: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_touchstone-responses"));
    command
        .env("OPENAI_API_KEY", KEY)
        .env("TOUCHSTONE_MODEL", "model-x")
        .env("TOUCHSTONE_SYSTEM_PROMPT", SYSTEM)
        .env("TOUCHSTONE_RESPONSES_URL", url)
        .env("TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS", seconds)
        .env("TOUCHSTONE_PROFILE_TOOLS", "[]")
        .env_remove("TOUCHSTONE_TOOLS")
        .env_remove("TOUCHSTONE_RESPONSES_INPUT_BYTES")
        .env_remove("TOUCHSTONE_RESPONSES_REPLY_BYTES")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn run(mut command: Command, rows: &[u8]) -> Output {
    if rows.is_empty() {
        return command.output().expect("run worker");
    }
    let mut child = command.stdin(Stdio::piped()).spawn().expect("run worker");
    child
        .stdin
        .take()
        .expect("pipe")
        .write_all(rows)
        .expect("write rows");
    child.wait_with_output().expect("collect")
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("UTF-8")
}

#[test]
#[ignore = "needs loopback sockets; run with -- --ignored"]
fn one_assignment_is_sent_once_and_only_the_answer_reaches_stdout() {
    let peer = Peer::start(Reply::Send(
        200,
        r##"{"id":"resp_1","model":"model-x-2026","status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"# Title\n\n- caf\u00e9\n"}]}],"usage":{"input_tokens":40,"input_tokens_details":{"cached_tokens":32},"output_tokens":9,"output_tokens_details":{"reasoning_tokens":3},"total_tokens":49}}"##,
    ));
    let rows = "{\"ref\":\"a1\",\"text\":\"rowmark caf\u{e9} \\\"x\\\"\"}\n{\"ref\":\"b2\"}\n";
    let prompt = "Profile body\n\n---\n\nSummarise promptmark \"these\".\t";
    let mut command = worker(&peer.url, "20");
    command.arg(prompt);
    let output = run(command, rows.as_bytes());

    assert_eq!(text(&output.stdout), "# Title\n\n- caf\u{e9}\n");
    assert_eq!(
        text(&output.stderr),
        "touchstone-responses: receipt response=resp_1 request=req_fixture model=model-x-2026 status=completed input_tokens=40 cached_tokens=32 output_tokens=9 reasoning_tokens=3 total_tokens=49\n"
    );
    assert!(output.status.success());

    let request = peer.finish();
    let end = request
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("head");
    let head = text(&request[..end]);
    let mut lines = head.lines();
    assert_eq!(lines.next(), Some("POST /v1/responses HTTP/1.1"));
    let header = |name: &str| {
        head.lines()
            .filter_map(|line| line.split_once(": "))
            .filter(|(candidate, _)| candidate.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
            .collect::<Vec<_>>()
    };
    assert_eq!(header("authorization"), ["Bearer sk-dummy-0123456789"]);
    assert_eq!(header("content-type"), ["application/json"]);
    assert_eq!(header("accept"), ["application/json"]);

    let body = &request[end + 4..];
    let raw = text(body);
    for mark in ["rowmark", "promptmark", "$TOUCHSTONE_HISTORY"] {
        assert_eq!(raw.matches(mark).count(), 1, "{mark} in {raw}");
    }
    let string = |value: &str| Json::String(value.to_owned());
    let part = |value: &str| {
        Json::Object(vec![
            ("type".to_owned(), string("input_text")),
            ("text".to_owned(), string(value)),
        ])
    };
    let expected = Json::Object(vec![
        ("model".to_owned(), string("model-x")),
        ("instructions".to_owned(), string(SYSTEM)),
        (
            "input".to_owned(),
            Json::Array(vec![Json::Object(vec![
                ("role".to_owned(), string("user")),
                (
                    "content".to_owned(),
                    Json::Array(vec![part(rows), part(prompt)]),
                ),
            ])]),
        ),
        ("store".to_owned(), Json::Bool(false)),
    ]);
    assert_eq!(Json::parse(body).expect("JSON body"), expected);
}

#[test]
#[ignore = "needs loopback sockets; run with -- --ignored"]
fn a_failed_request_is_not_repeated_and_prints_no_answer_or_secret() {
    let peer = Peer::start(Reply::Send(
        500,
        r#"{"error":{"message":"Incorrect API key provided: sk-dummy-0123456789","type":"server_error","code":null}}"#,
    ));
    let mut command = worker(&peer.url, "20");
    command.arg("Try once");
    let output = run(command, b"");
    assert_eq!(text(&output.stdout), "");
    assert_eq!(
        text(&output.stderr),
        "touchstone-responses: HTTP 500 type=server_error request=req_fixture\n"
    );
    assert_eq!(output.status.code(), Some(1));
    peer.finish();
}

#[test]
#[ignore = "needs loopback sockets; run with -- --ignored"]
fn a_silent_peer_ends_at_the_deadline() {
    let peer = Peer::start(Reply::Hold);
    let mut command = worker(&peer.url, "1");
    command.arg("Wait for nothing");
    let started = Instant::now();
    let output = run(command, b"");
    let elapsed = started.elapsed();
    assert_eq!(text(&output.stdout), "");
    assert_eq!(
        text(&output.stderr),
        "touchstone-responses: no reply within 1 s\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    peer.finish();
}

/// No socket is opened, so these run everywhere.
#[test]
fn bad_settings_or_inputs_stop_the_worker_before_any_connection() {
    // Nothing listens here. A connection attempt would fail with exit 1.
    let url = "http://127.0.0.1:9/v1";
    let refused = |command: &mut Command, rows: &[u8], why: &str| {
        let mut owned = Command::new(command.get_program());
        owned.args(command.get_args());
        for (name, value) in command.get_envs() {
            match value {
                Some(value) => owned.env(name, value),
                None => owned.env_remove(name),
            };
        }
        owned.stdout(Stdio::piped()).stderr(Stdio::piped());
        let output = run(owned, rows);
        assert_eq!(text(&output.stdout), "");
        assert_eq!(
            text(&output.stderr),
            format!("touchstone-responses: {why}\n")
        );
        assert_eq!(output.status.code(), Some(2));
    };
    refused(
        &mut worker(url, "1"),
        b"",
        "expected the assignment as the only argument; see TOUCHSTONE.md",
    );
    refused(
        worker(url, "1").args(["one", "two"]),
        b"",
        "expected the assignment as the only argument; see TOUCHSTONE.md",
    );
    refused(
        worker(url, "1").arg("p").env_remove("OPENAI_API_KEY"),
        b"",
        "OPENAI_API_KEY is not set or not UTF-8",
    );
    refused(
        worker(url, "1").arg("p").env("OPENAI_API_KEY", "sk secret"),
        b"",
        "OPENAI_API_KEY must be visible ASCII without spaces",
    );
    refused(
        worker(url, "1")
            .arg("p")
            .env("TOUCHSTONE_RESPONSES_URL", "http://example.test/v1"),
        b"",
        "TOUCHSTONE_RESPONSES_URL must be https://HOST/PATH or http://127.0.0.1:PORT/PATH, without a query or credentials",
    );
    refused(
        worker(url, "1")
            .arg("12345")
            .env("TOUCHSTONE_RESPONSES_INPUT_BYTES", "60"),
        b"6789",
        "the assignment, selected rows and instructions hold 62 bytes, over the limit of 60",
    );
    // Rows far over the budget are cut off one byte past it, not held.
    refused(
        worker(url, "1")
            .arg("12345")
            .env("TOUCHSTONE_RESPONSES_INPUT_BYTES", "60"),
        &[b'x'; 4096],
        "selected rows exceed the input limit of 60 bytes",
    );
    refused(
        worker(url, "1").arg("p"),
        b"{\"text\":\"\xff\"}\n",
        "the selected rows are not UTF-8",
    );
}

/// The whole path: Touchstone's own `ts agent` launches the worker through
/// `TOUCHSTONE_AGENT` with a profile that asks for no tools, and records what
/// it prints. Set `TOUCHSTONE_TS` to a built `ts` executable.
#[test]
#[ignore = "needs loopback sockets, Git and TOUCHSTONE_TS; run with -- --ignored"]
fn touchstone_launches_the_worker_and_records_its_answer() {
    let peer = Peer::start(Reply::Send(
        200,
        r##"{"id":"resp_1","model":"model-x-2026","status":"completed","output":[{"type":"message","phase":"commentary","content":[{"type":"output_text","text":"Thinking aloud."}]},{"type":"message","phase":"final_answer","content":[{"type":"output_text","text":"# Answermark\n"}]}],"usage":{"input_tokens":40,"input_tokens_details":{"cached_tokens":32},"output_tokens":9,"total_tokens":49}}"##,
    ));
    let outcome = launch(Some(&peer.url));
    assert!(outcome.contains(r"# Answermark\n"), "{outcome}");
    assert!(!outcome.contains("Thinking aloud"), "{outcome}");
    assert!(
        outcome.contains("receipt response=resp_1 request=req_fixture model=model-x-2026 status=completed input_tokens=40 cached_tokens=32 output_tokens=9 total_tokens=49"),
        "{outcome}"
    );
    assert!(!outcome.contains(KEY), "{outcome}");

    let request = peer.finish();
    let end = request
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("head");
    let body = Json::parse(&request[end + 4..]).expect("JSON body");
    let instructions = body
        .get("instructions")
        .and_then(Json::as_str)
        .expect("instructions");
    assert_eq!(
        instructions.matches("$TOUCHSTONE_HISTORY").count(),
        1,
        "{instructions}"
    );
    let content = body.get("input").and_then(Json::as_array).expect("input")[0]
        .get("content")
        .and_then(Json::as_array)
        .expect("content");
    let assignment = content
        .last()
        .and_then(|part| part.get("text")?.as_str())
        .expect("text");
    assert_eq!(
        assignment,
        "Answer briefly.\n\n\n---\n\nSummarise promptmark"
    );
    assert!(body.get("tools").is_none() && body.get("store") == Some(&Json::Bool(false)));
    let [rows, _] = content else {
        panic!("rows and the assignment, not {} parts", content.len())
    };
    let rows = rows.get("text").and_then(Json::as_str).expect("rows");
    assert!(
        rows.ends_with('\n') && rows.matches("rowmark").count() == 1,
        "{rows}"
    );
}

#[test]
#[ignore = "needs Git and TOUCHSTONE_TS, opens no socket"]
fn touchstone_launches_and_records_a_preflight_refusal() {
    let outcome = launch(None);
    assert!(outcome.contains(r#""status":"failed""#), "{outcome}");
    assert!(
        outcome.contains("selected rows exceed the input limit of 16 bytes"),
        "{outcome}"
    );
    for private in ["Answer briefly.", KEY] {
        assert!(!outcome.contains(private), "{outcome}");
    }
}

fn launch(url: Option<&str>) -> String {
    use std::{fs, path::PathBuf};
    let ts = std::env::var_os("TOUCHSTONE_TS").expect("TOUCHSTONE_TS names a built ts");
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "ts-{}-{}",
        std::process::id(),
        url.is_some()
    ));
    fs::create_dir(&root).expect("exclusive fixture directory");
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).expect("remove fixture");
        }
    }
    let _cleanup = Cleanup(root.clone());
    let profiles = root.join("project/.touchstone/profiles");
    fs::create_dir_all(&profiles).expect("project");
    fs::write(
        profiles.join("quiet.md"),
        "---\nname: quiet\ntools: []\n---\nAnswer briefly.\n",
    )
    .expect("profile");
    let call = |tool: &str, args: &str, history: Option<&PathBuf>, input: &str| {
        let mut command = Command::new(&ts);
        command
            .current_dir(root.join("project"))
            .env("TOUCHSTONE_HOME", root.join("home"))
            .env(
                "TOUCHSTONE_AGENT",
                env!("CARGO_BIN_EXE_touchstone-responses"),
            )
            .env("OPENAI_API_KEY", KEY)
            .env("TOUCHSTONE_MODEL", "model-x")
            .env(
                "TOUCHSTONE_RESPONSES_URL",
                url.unwrap_or("http://127.0.0.1:9/v1"),
            )
            .env("TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS", "20")
            .env_remove("TOUCHSTONE_HISTORY")
            .env_remove("TOUCHSTONE_PROFILES")
            .env_remove("TOUCHSTONE_RESPONSES_INPUT_BYTES")
            .env_remove("TOUCHSTONE_RESPONSES_REPLY_BYTES")
            .arg(tool)
            .args((!args.is_empty()).then_some(args))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if url.is_none() {
            command.env("TOUCHSTONE_RESPONSES_INPUT_BYTES", "16");
        }
        if let Some(history) = history {
            command.env("TOUCHSTONE_HISTORY", history);
        }
        let output = run(command, input.as_bytes());
        assert!(output.status.success(), "{tool}: {}", text(&output.stderr));
        text(&output.stdout).to_owned()
    };
    let history = PathBuf::from(call("init", "", None, "").trim_end());
    // One recorded row is selected by piping its receipt into the call.
    let row = call(
        "shell",
        r#"{"description":"Make a row","command":"printf rowmark"}"#,
        Some(&history),
        "",
    );
    let receipt = call(
        "agent",
        r#"{"description":"Ask the worker","prompt":"Summarise promptmark","profile":"quiet"}"#,
        Some(&history),
        &row,
    );
    let id = Json::parse(receipt.as_bytes())
        .ok()
        .and_then(|json| json.get("ref")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| panic!("no reference in {receipt}"));
    let follow = format!(r#"{{"description":"Read the outcome","ref":"{id}"}}"#);
    let started = Instant::now();
    loop {
        let outcome = call("follow", &follow, Some(&history), "");
        if outcome.contains(r#""status":"done""#) || outcome.contains(r#""status":"failed""#) {
            break outcome;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "{outcome}");
        thread::sleep(Duration::from_millis(50));
    }
}
