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
