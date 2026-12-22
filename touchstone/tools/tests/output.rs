//! Nothing is too big. A command's output is kept as files and reached by
//! position, through the real executable and Git.
use lodestone_json::Value;
use std::{
    fs,
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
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
            .env("HOME", self.0.join("home"))
            .env("TOUCHSTONE_HOME", self.0.join("home"))
            .env("TOUCHSTONE_HISTORY", self.1.root())
            .args([tool, args])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }
    fn call(&self, tool: &str, args: &str) -> String {
        let out = self.child(tool, args).output().expect("ts");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("text")
    }
    fn piped(&self, tool: &str, args: &str, input: &str) -> String {
        use std::io::Write;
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
        let out = child.wait_with_output().expect("collect");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("text")
    }
    // The first item of a receipt, with its fields decoded on request.
    fn shell(&self, command: &str) -> String {
        let args = format!(r#"{{"description":"Print","command":{}}}"#, quoted(command));
        self.call("shell", &args)
    }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn get<'a>(value: Value<'a>, name: &str) -> Option<Value<'a>> {
    value
        .children()
        .find(|c| c.key.is_some_and(|k| k.equals_str(name)))
        .map(|c| c.value)
}

fn text(value: Value<'_>) -> String {
    let mut bytes = Vec::new();
    value
        .decode(|_, piece| bytes.extend_from_slice(piece))
        .expect("string");
    String::from_utf8(bytes).expect("UTF-8")
}

fn number(value: Value<'_>) -> u64 {
    std::str::from_utf8(value.raw())
        .expect("digits")
        .parse()
        .expect("number")
}

fn item(receipt: &str) -> Value<'_> {
    let receipt = Value::parse(receipt.as_bytes()).expect("JSON");
    get(receipt, "items")
        .expect("items")
        .children()
        .next()
        .expect("one item")
        .value
}

// Line N is N as eight digits, so any byte range has a known value.
fn expected(range: std::ops::Range<u64>) -> Vec<u8> {
    let first = range.start / 9;
    let last = range.end.div_ceil(9);
    let mut lines = Vec::new();
    for n in first..last {
        lines.extend_from_slice(format!("{:08}\n", n + 1).as_bytes());
    }
    let skip = usize::try_from(range.start - first * 9).expect("offset");
    let len = usize::try_from(range.end - range.start).expect("length");
    lines[skip..skip + len].to_vec()
}

const LINES: u64 = 1 << 20;
const BYTES: u64 = LINES * 9;

#[test]
fn a_large_output_is_kept_whole_and_read_by_reference() {
    let fixture = Fixture::new("large-output");
    let receipt = fixture.shell(&format!("seq -f %08.0f 1 {LINES}; printf 'warned\\n' >&2"));
    // The receipt is bounded and says plainly how much there is.
    assert!(receipt.len() < 64 * 1024, "{} byte receipt", receipt.len());
    let row = item(&receipt);
    let head = text(get(row, "text").expect("text"));
    let tail = text(get(row, "tail").expect("tail"));
    assert!(head.starts_with("00000001\n00000002\n"), "{head:.40}");
    assert!(head.ends_with('\n') && head.len() <= 16 * 1024);
    assert!(tail.ends_with(&format!("{LINES:08}\n")), "{tail:.40}");
    assert_eq!(text(get(row, "stderr").expect("stderr")), "warned\n");
    let note = text(get(row, "note").expect("note"));
    assert!(note.contains(&format!("stdout is {BYTES} bytes")), "{note}");
    assert!(note.contains("Nothing was discarded"), "{note}");

    // The commit message holds a summary, never the output.
    let result = text(get(row, "ref").expect("result"));
    assert!(fixture.1.description(&result).expect("event").len() < 1024);

    let output = get(row, "output").expect("output");
    let stdout = get(output, "stdout").expect("stdout");
    let reference = text(get(stdout, "ref").expect("ref"));
    assert_eq!(number(get(stdout, "bytes").expect("bytes")), BYTES);

    // Any byte range, by reference, as exact bytes.
    for range in [0..100, 4_000_003..4_000_103, BYTES - 100..BYTES] {
        let out = fixture
            .child(
                "read",
                &format!("{reference}:{}..{}", range.start, range.end),
            )
            .output()
            .expect("read");
        assert!(out.status.success());
        assert_eq!(out.stdout, expected(range.clone()), "{range:?}");
        // Follow returns the same passage and names the whole.
        let followed = fixture.call(
            "follow",
            &format!(
                r#"{{"description":"Read a range","ref":"{reference}:{}..{}"}}"#,
                range.start, range.end
            ),
        );
        let passage = item(&followed);
        assert_eq!(
            text(get(passage, "text").expect("text")).into_bytes(),
            expected(range)
        );
        assert_eq!(number(get(passage, "bytes").expect("bytes")), BYTES);
    }
    // Follow of everything is bounded and names where to continue.
    let followed = fixture.call(
        "follow",
        &format!(r#"{{"description":"Read it all","ref":"{reference}"}}"#),
    );
    assert!(followed.len() < 64 * 1024);
    let next = text(get(item(&followed), "next").expect("next"));
    assert_eq!(next, format!("{reference}:32768..{BYTES}"));
    for refused in [
        format!("{reference}:5..5"),
        format!("{reference}:9..{}", BYTES + 1),
        format!("{reference}:9"),
        reference.replace("stdout", "stdin"),
    ] {
        let out = fixture.child("read", &refused).output().expect("read");
        assert!(!out.status.success() && out.stdout.is_empty(), "{refused}");
    }

    // All of it piped into another command, byte for byte, from inside a
    // Shell call. The digest is compared with one made of the same bytes.
    let piped = fixture.shell(&format!(
        "\"$TOUCHSTONE_TOOLS\" read {reference} | cksum; seq -f %08.0f 1 {LINES} | cksum"
    ));
    let sums = text(get(item(&piped), "text").expect("text"));
    let mut sums = sums.lines();
    let (first, second) = (sums.next().expect("sum"), sums.next().expect("sum"));
    assert_eq!(first, second);
    assert!(first.ends_with(&format!(" {BYTES}")), "{first}");

    // The plain copy is exactly the output. Opening it is enough.
    let file = PathBuf::from(text(get(stdout, "file").expect("file")));
    assert_eq!(fs::metadata(&file).expect("copy").len(), BYTES);
    assert!(fs::metadata(&file).expect("copy").permissions().readonly());

    // Without the copy the same bytes come from Git, still by reference.
    let mut mode = fs::metadata(&file).expect("copy").permissions();
    #[expect(clippy::permissions_set_readonly_false, reason = "Remove a test copy")]
    mode.set_readonly(false);
    fs::set_permissions(&file, mode).expect("writable");
    fs::remove_dir_all(file.parent().expect("output directory")).expect("drop copy");
    let range = 4_000_003..4_000_103;
    let mut child = fixture
        .child(
            "read",
            &format!("{reference}:{}..{}", range.start, range.end),
        )
        .spawn()
        .expect("read");
    let mut bytes = Vec::new();
    child
        .stdout
        .take()
        .expect("pipe")
        .read_to_end(&mut bytes)
        .expect("read");
    assert!(child.wait().expect("exit").success());
    assert_eq!(bytes, expected(range));
    let again = fixture.call(
        "follow",
        &format!(r#"{{"description":"Reopen","ref":"{result}"}}"#),
    );
    let row = item(&again);
    assert!(text(get(row, "text").expect("text")).starts_with("00000001\n"));
    assert!(text(get(row, "tail").expect("tail")).ends_with(&format!("{LINES:08}\n")));
}

#[test]
fn stray_bytes_and_cut_characters_survive_exactly() {
    let fixture = Fixture::new("exact-output");
    // No newline anywhere, a multibyte character across every cut, and a
    // byte that is not UTF-8 in the middle.
    let receipt = fixture.shell(
        "for i in $(seq 1 9000); do printf 'h\\xc3\\xa9llo'; done; printf '\\xff'; for i in $(seq 1 9000); do printf 'h\\xc3\\xa9llo'; done",
    );
    let row = item(&receipt);
    let head = text(get(row, "text").expect("text"));
    let tail = text(get(row, "tail").expect("tail"));
    assert!(!head.contains('\u{fffd}') && !tail.contains('\u{fffd}'));
    assert!(head.starts_with("héllo") && tail.ends_with("héllo"));
    let stdout = get(get(row, "output").expect("output"), "stdout").expect("stdout");
    let reference = text(get(stdout, "ref").expect("ref"));
    let out = fixture.child("read", &reference).output().expect("read");
    let mut whole = "héllo".repeat(9000).into_bytes();
    whole.push(0xff);
    whole.extend_from_slice("héllo".repeat(9000).as_bytes());
    assert_eq!(out.stdout, whole);
}

#[test]
fn text_that_fits_is_recorded_with_the_event_and_larger_is_committed() {
    let fixture = Fixture::new("inline-output");
    // Short text reaches the model whole and costs no further Git objects.
    let receipt = fixture.shell("printf 'hello\\n'; printf 'warned\\n' >&2; exit 3");
    let row = item(&receipt);
    assert_eq!(text(get(row, "status").expect("status")), "failed");
    assert_eq!(text(get(row, "text").expect("text")), "hello\n");
    assert_eq!(text(get(row, "stderr").expect("stderr")), "warned\n");
    assert!(get(row, "tail").is_none() && get(row, "note").is_none());
    let event = fixture
        .1
        .description(&text(get(row, "ref").expect("result")))
        .expect("event");
    assert!(event.contains(r#""text":"hello\n""#), "{event}");
    // The display can still open a file holding exactly that text.
    let output = get(row, "output").expect("output");
    for (name, expected) in [("stdout", "hello\n"), ("stderr", "warned\n")] {
        let stream = get(output, name).expect("stream");
        assert!(get(stream, "ref").is_none());
        assert_eq!(
            number(get(stream, "bytes").expect("bytes")),
            expected.len() as u64
        );
        let file = PathBuf::from(text(get(stream, "file").expect("file")));
        assert_eq!(fs::read(file).expect("copy"), expected.as_bytes());
    }

    // The limit is exact. One byte more is committed and shown in part.
    let fits = fixture.shell("head -c 32768 /dev/zero | tr '\\0' x");
    let row = item(&fits);
    assert_eq!(text(get(row, "text").expect("text")), "x".repeat(32768));
    assert!(get(row, "tail").is_none());
    let over = fixture.shell("head -c 32769 /dev/zero | tr '\\0' x");
    let row = item(&over);
    let stdout = get(get(row, "output").expect("output"), "stdout").expect("stdout");
    assert_eq!(number(get(stdout, "bytes").expect("bytes")), 32769);
    assert_eq!(text(get(row, "text").expect("text")), "x".repeat(16384));
    assert_eq!(text(get(row, "tail").expect("tail")), "x".repeat(8192));
    let reference = text(get(stdout, "ref").expect("ref"));
    let out = fixture.child("read", &reference).output().expect("read");
    assert!(out.stdout == "x".repeat(32769).as_bytes());

    // Short output that is not UTF-8 is committed, so no byte is replaced.
    let stray = fixture.shell("printf 'a\\377b'");
    let row = item(&stray);
    assert_eq!(text(get(row, "text").expect("text")), "a\u{fffd}b");
    let stdout = get(get(row, "output").expect("output"), "stdout").expect("stdout");
    let reference = text(get(stdout, "ref").expect("ref"));
    let out = fixture.child("read", &reference).output().expect("read");
    assert_eq!(out.stdout, b"a\xffb");
}

fn rows(receipt: &str) -> Vec<String> {
    let receipt = Value::parse(receipt.as_bytes()).expect("JSON");
    get(receipt, "items")
        .expect("items")
        .children()
        .map(|row| text(get(row.value, "ref").expect("ref")))
        .collect()
}

#[test]
fn a_prefix_never_stands_in_for_the_whole_result() {
    let fixture = Fixture::new("filter-output");
    // Twenty rows of about 2 KiB each, well past what is shown inline.
    let calls = (0..20)
        .map(|n| {
            format!(
                r#"{{"tool":"shell","description":"Row {n}","command":"printf '%02000d' {n}"}}"#
            )
        })
        .collect::<Vec<_>>();
    let batch = fixture.call("run", &format!("[{}]", calls.join(",")));
    let sources = Value::parse(batch.as_bytes())
        .expect("JSON")
        .children()
        .map(|receipt| text(get(receipt.value, "result").expect("result")))
        .collect::<Vec<_>>();
    assert_eq!(sources.len(), 20);

    // A filter passes every row through. Its stderr alone is too large to
    // record with the event, which must not cost the result any row.
    for noise in [
        "head -c 40000 /dev/zero | tr '\\\\0' e >&2",
        "printf '\\\\377' >&2",
    ] {
        let filtered = fixture.piped(
            "shell",
            &format!(r#"{{"description":"Pass every row","command":"cat; {noise}"}}"#),
            &batch,
        );
        assert_eq!(rows(&filtered), sources, "{noise}");
    }

    // A reference array is taken from complete output only. Here the first
    // line alone would parse as one, and the rest says otherwise.
    let partial = fixture.shell(&format!(
        "printf '[\"{}\"]\\n'; head -c 40000 /dev/zero | tr '\\0' x",
        sources[0]
    ));
    let followed = fixture.piped(
        "follow",
        r#"{"description":"Follow what was printed"}"#,
        &partial,
    );
    let partial = Value::parse(partial.as_bytes()).expect("JSON");
    assert_eq!(
        rows(&followed),
        [text(get(partial, "result").expect("result"))]
    );
}

// The peak resident size of the largest process in the tree, in bytes.
fn peak(report: &str) -> Option<u64> {
    report.lines().find_map(|line| {
        let line = line.trim();
        if let Some(bytes) = line.strip_suffix("maximum resident set size") {
            return bytes.trim().parse().ok();
        }
        line.strip_prefix("Maximum resident set size (kbytes):")
            .and_then(|kib| kib.trim().parse::<u64>().ok())
            .map(|kib| kib * 1024)
    })
}

#[test]
fn a_command_prints_a_hundred_times_the_peak_memory() {
    const SIZE: u64 = 1 << 30;
    let flag = if cfg!(target_os = "macos") {
        "-l"
    } else {
        "-v"
    };
    let fixture = Fixture::new("memory");
    let args =
        format!(r#"{{"description":"Print a gibibyte","command":"head -c {SIZE} /dev/zero"}}"#);
    let mut timed = Command::new("/usr/bin/time");
    timed
        .arg(flag)
        .arg(env!("CARGO_BIN_EXE_ts"))
        .args(["shell", &args])
        .current_dir(&fixture.0)
        .env("HOME", fixture.0.join("home"))
        .env("TOUCHSTONE_HOME", fixture.0.join("home"))
        .env("TOUCHSTONE_HISTORY", fixture.1.root())
        .stdin(Stdio::null());
    let out = timed
        .output()
        .expect("/usr/bin/time is required to measure");
    let report = String::from_utf8_lossy(&out.stderr);
    let peak = peak(&report).unwrap_or_else(|| panic!("no peak in {report}"));
    assert!(
        peak * 100 <= SIZE,
        "{SIZE} bytes printed with a peak of {peak}"
    );
    assert!(out.status.success(), "{report}");

    let receipt = String::from_utf8(out.stdout).expect("receipt");
    let stdout = get(get(item(&receipt), "output").expect("output"), "stdout").expect("stdout");
    assert_eq!(number(get(stdout, "bytes").expect("bytes")), SIZE);
    let reference = text(get(stdout, "ref").expect("ref"));
    // Reading a range and counting all of it stay as small.
    let range = format!("{reference}:{}..{}", SIZE - 100, SIZE);
    let out = fixture.child("read", &range).output().expect("read");
    assert_eq!(out.stdout, [0; 100]);
    let counted = fixture.shell(&format!("\"$TOUCHSTONE_TOOLS\" read {reference} | wc -c"));
    let count = text(get(item(&counted), "text").expect("text"));
    assert_eq!(count.trim(), SIZE.to_string());
}

#[test]
fn tap_keeps_bytes_before_a_filter_without_hiding_producer_failure() {
    let f = Fixture::new("tap");
    let got =
        f.shell(r#"set -o pipefail; (printf 'a\000b'; exit 7) | "$TOUCHSTONE_TOOLS" tap | wc -c"#);
    let row = item(&got);
    assert_eq!(text(get(row, "text").expect("text")).trim(), "3");
    assert_eq!(text(get(row, "exit").expect("exit")), "exit status: 7");
    let notice = text(get(row, "stderr").expect("stderr"));
    let reference = notice.split_whitespace().last().expect("stream reference");
    let out = f.child("read", reference).output().expect("read");
    assert!(out.status.success());
    assert_eq!(out.stdout, b"a\0b");
    let taps = f.call(
        "follow",
        r#"{"description":"Recover pipeline references","ref":"taps"}"#,
    );
    assert!(taps.contains(reference), "{taps}");
    let output = reference.strip_suffix(":stdout").expect("output commit");
    let file =
        f.1.output_file(output, "stdout")
            .expect("find copy")
            .expect("plain copy");
    fs::remove_dir_all(file.parent().expect("cache path")).expect("remove cache");
    let replay = f
        .child("read", &format!("{reference}:1..3"))
        .output()
        .expect("read range");
    assert!(replay.status.success());
    assert_eq!(replay.stdout, b"\0b");
}

#[test]
fn tap_drains_only_when_asked_and_reports_a_partial_stream_otherwise() {
    let f = Fixture::new("tap-head");
    for flag in ["--drain", ""] {
        let got = f.shell(&format!(r#"set -o pipefail; head -c 1500000 /dev/zero | "$TOUCHSTONE_TOOLS" tap {flag} | head -c 1 | wc -c"#));
        let row = item(&got);
        assert_eq!(text(get(row, "text").expect("text")).trim(), "1");
        let notice = text(get(row, "stderr").expect("stderr"));
        let reference = notice.split_whitespace().last().expect("stream reference");
        let out = f.child("read", reference).output().expect("read");
        assert!(out.status.success() && !out.stdout.is_empty());
        if flag.is_empty() {
            assert!(notice.contains("incomplete") && out.stdout.len() < 1_500_000);
            assert_eq!(text(get(row, "status").expect("status")), "failed");
        } else {
            assert_eq!(out.stdout.len(), 1_500_000);
            assert_eq!(text(get(row, "status").expect("status")), "done");
        }
    }
}

#[test]
fn brief_receipts_keep_full_pipe_input_and_feedback_finds_its_evidence() {
    let f = Fixture::new("brief");
    let got = f.call(
        "shell",
        r#"{"description":"Check","command":"printf 'ok\\n'; printf warning >&2","brief":true}"#,
    );
    assert!(got.len() < 400, "{got}");
    let row = item(&got);
    assert_eq!(text(get(row, "text").expect("text")), "ok\n");
    assert_eq!(text(get(row, "stderr").expect("stderr")), "warning");
    let result = text(get(row, "ref").expect("result"));
    let bound = f.piped("bind", r#"{"description":"Note rough edge","name":"feedback: warning needs a source","brief":true}"#, &got);
    assert!(
        bound.contains(&result) && !bound.contains("stderr"),
        "{bound}"
    );
    let piped = f.piped(
        "shell",
        r#"{"description":"Read evidence","command":"cat"}"#,
        &bound,
    );
    assert_eq!(
        text(get(item(&piped), "stderr").expect("stderr")),
        "warning"
    );
    let notes = f.call("follow", r#"{"description":"Find notes","ref":"feedback"}"#);
    assert!(notes.contains(&result) && notes.contains("feedback: warning needs a source"));
    let action = text(get(Value::parse(got.as_bytes()).expect("JSON"), "ref").expect("action"));
    let full = f.call(
        "follow",
        &format!(r#"{{"description":"Reopen","ref":"{action}"}}"#),
    );
    assert!(full.contains("retry:") && full.contains("\"file\""));
    let default = f.shell("printf 'ok\\n'; printf warning >&2");
    assert!(
        got.len() * 2 < default.len(),
        "brief {} bytes; default {} bytes",
        got.len(),
        default.len()
    );
}

#[test]
fn brief_never_hides_a_failure_or_output_reference() {
    let f = Fixture::new("brief-fail");
    for command in ["exit 7", "head -c 40000 /dev/zero"] {
        let out = f.call(
            "shell",
            &format!(r#"{{"description":"Check","command":"{command}","brief":true}}"#),
        );
        assert!(out.contains("retry:") && get(item(&out), "output").is_some());
    }
    let out = f
        .child(
            "shell",
            r#"{"description":"Bad","command":"touch dispatched","brief":"no"}"#,
        )
        .output()
        .expect("bad call");
    assert!(!out.status.success() && !f.0.join("dispatched").exists());
}

fn refs_only(f: &Fixture, command: &str) -> String {
    f.call(
        "shell",
        &format!(
            r#"{{"description":"Save bytes","command":{},"refs_only":true}}"#,
            quoted(command)
        ),
    )
}

fn stream_ref(row: Value<'_>, name: &str, bytes: usize) -> String {
    let stream = get(get(row, "output").expect("streams"), name).expect("stream");
    assert_eq!(number(get(stream, "bytes").expect("length")), bytes as u64);
    assert!(get(stream, "file").is_none());
    text(get(stream, "ref").expect("immutable stream"))
}

#[test]
fn refs_only_survives_cache_loss_for_small_large_and_failed_commands() {
    let f = Fixture::new("refs");
    for (command, stdout, stderr, status, exit) in [
        ("printf 'short\\n'", b"short\n".to_vec(), vec![], "done", 0),
        (
            "printf '\\377\\000'; printf 'warned\\n' >&2; exit 7",
            vec![255, 0],
            b"warned\n".to_vec(),
            "failed",
            7,
        ),
        (
            "printf '%49152s' X; printf '%49152s' Y >&2",
            format!("{:>49152}", 'X').into_bytes(),
            format!("{:>49152}", 'Y').into_bytes(),
            "done",
            0,
        ),
    ] {
        let got = refs_only(&f, command);
        let receipt = Value::parse(got.as_bytes()).expect("receipt");
        let row = item(&got);
        assert!(got.len() < 640, "{} bytes", got.len());
        assert_eq!(text(get(receipt, "status").expect("status")), status);
        assert_eq!(
            text(get(row, "exit").expect("exit")),
            format!("exit status: {exit}")
        );
        assert_eq!(
            text(get(row, "ref").expect("result")),
            text(get(receipt, "result").expect("id"))
        );
        for field in ["text", "tail", "stderr", "stderr_tail", "note"] {
            assert!(get(row, field).is_none(), "unexpected {field}");
        }
        for (name, bytes) in [("stdout", stdout), ("stderr", stderr)] {
            let stream = stream_ref(row, name, bytes.len());
            let (commit, _) = stream.split_once(':').expect("commit");
            let path =
                f.1.output_file(commit, name)
                    .expect("lookup")
                    .expect("cache");
            fs::remove_file(path).expect("drop cache");
            let read = f.child("read", &stream).output().expect("read");
            assert!(read.status.success());
            assert_eq!(read.stdout, bytes);
            if !bytes.is_empty() && bytes.is_ascii() {
                let range = format!("{stream}:{}..{}", bytes.len() - 1, bytes.len());
                let part = f.call(
                    "follow",
                    &format!(r#"{{"description":"Last byte","ref":"{range}"}}"#),
                );
                assert_eq!(
                    text(get(item(&part), "text").expect("last byte")).as_bytes(),
                    &bytes[bytes.len() - 1..]
                );
            }
        }
        let action = text(get(receipt, "ref").expect("action"));
        let reopened = f.call(
            "follow",
            &format!(r#"{{"description":"Reopen","ref":"{action}"}}"#),
        );
        assert!(reopened.contains("retry:") && get(item(&reopened), "text").is_some());
    }
}

#[test]
fn refs_only_does_not_rewrite_pipes_or_execute_on_invalid_options() {
    let f = Fixture::new("refs-pipe");
    for options in [
        r#""refs_only":null"#,
        r#""refs_only":"true""#,
        r#""refs_only":true,"refs_only":false"#,
        r#""refs_only":true,"brief":true"#,
    ] {
        let args = format!(r#"{{"description":"Reject","command":"touch dispatched",{options}}}"#);
        let result = f.child("shell", &args).output().expect("invalid");
        assert!(!result.status.success() && !f.0.join("dispatched").exists());
    }
    let got = refs_only(&f, "printf x >> count; printf original; printf warning >&2");
    let pin = text(get(item(&got), "ref").expect("result"));
    let echo = f.piped(
        "shell",
        r#"{"description":"Unchanged filter","command":"cat","refs_only":true}"#,
        &got,
    );
    assert_eq!(
        get(item(&echo), "filtered").expect("filtered").raw(),
        b"true"
    );
    let replay = f.piped("shell", r#"{"description":"Open","command":"cat"}"#, &echo);
    assert_eq!(text(get(item(&replay), "ref").expect("result")), pin);
    assert_eq!(text(get(item(&replay), "text").expect("out")), "original");
    assert_eq!(text(get(item(&replay), "stderr").expect("err")), "warning");
    assert_eq!(fs::read(f.0.join("count")).expect("one invocation"), b"x");
    let full = f.call(
        "shell",
        r#"{"description":"Default","command":"printf original","refs_only":false,"brief":false}"#,
    );
    assert!(full.contains("retry:") && full.contains("original"));
}

#[test]
fn a_separate_range_must_not_silently_read_the_whole_stream() {
    let f = Fixture::new("read-arguments");
    let receipt = f.shell("printf 'a\\377b'");
    let stream = get(get(item(&receipt), "output").expect("output"), "stdout").expect("stdout");
    let id = text(get(stream, "ref").expect("ref"));
    let out = f.child("read", &id).arg("1..2").output().expect("read");
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"");
    let selected = f
        .child("read", &format!("{id}:1..2"))
        .output()
        .expect("read");
    assert!(selected.status.success());
    assert_eq!(selected.stdout, b"\xff");
}
