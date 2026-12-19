//! The rewrite command path under long, fragmented, cut and cancelled
//! replies. Each case runs `ClaudeCommand` against a local shell stand-in
//! that makes no network call, under a real deadline.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use kks_reader::adapters::ClaudeCommand;
use kks_reader::document::{Document, Markdown};
use kks_reader::rendition::PromptMode;
use kks_reader::transform::{Model, Outcome, ScriptLine, Transformer};

const DEADLINE: Duration = Duration::from_secs(20);

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kks-longstream-{}-{name}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).expect("scratch");
    dir
}

fn stub(dir: &Path, body: &str) -> String {
    let path = dir.join("claude");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("stub");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
    path.display().to_string()
}

fn json_text(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn delta(text: &str) -> String {
    format!(
        "{{\"type\":\"stream_event\",\"event\":{{\"type\":\"content_block_delta\",\"index\":0,\"delta\":{{\"type\":\"text_delta\",\"text\":{}}}}}}}\n",
        json_text(text)
    )
}

fn stop(reason: &str) -> String {
    format!(
        "{{\"type\":\"stream_event\",\"event\":{{\"type\":\"message_delta\",\"delta\":{{\"stop_reason\":\"{reason}\"}}}}}}\n"
    )
}

fn result(subtype: &str, error: bool) -> String {
    format!("{{\"type\":\"result\",\"subtype\":\"{subtype}\",\"is_error\":{error}}}\n")
}

/// `n` tagged sentences cut every `cut` characters, so cuts land inside
/// tags, entities and words.
fn reply(n: usize, cut: usize) -> (String, Vec<String>) {
    let mut whole = String::new();
    let mut said = Vec::new();
    for i in 0..n {
        let s = format!("Sentence {i} keeps going &amp; ends.");
        write!(whole, "<s id=\"1\">{s}</s>").expect("write");
        said.push(s.replace("&amp;", "&"));
    }
    let chars: Vec<char> = whole.chars().collect();
    let out = chars
        .chunks(cut)
        .map(|c| delta(&c.iter().collect::<String>()))
        .collect();
    (out, said)
}

fn doc(bytes: usize) -> Document {
    let mut text = String::from("# Long\n\n");
    while text.len() < bytes {
        text.push_str("A plain paragraph sentence for the rewrite prompt. ");
    }
    text.push('\n');
    Document::new("t", text.into_bytes(), &Markdown)
}

type Run = (io::Result<Outcome>, Vec<ScriptLine>);

/// Run the transformer on another thread and fail if it misses the deadline.
fn run(
    program: String,
    document: Document,
    mut on_line: impl FnMut(&ScriptLine) -> io::Result<()> + Send + 'static,
) -> Run {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut model = Model(ClaudeCommand::new(&program));
        let mut lines = Vec::new();
        let outcome = model.transform(&document, PromptMode::Full, &mut |line| {
            let verdict = on_line(&line);
            lines.push(line);
            verdict
        });
        drop(tx.send((outcome, lines)));
    });
    rx.recv_timeout(DEADLINE)
        .unwrap_or_else(|_| panic!("rewrite did not finish within {DEADLINE:?}"))
}

fn spoken(lines: &[ScriptLine]) -> Vec<String> {
    lines.iter().map(|l| l.text.clone()).collect()
}

/// A reply far larger than a pipe, written before the stand-in reads a
/// prompt far larger than a pipe. Every sentence must arrive and the whole
/// prompt must reach the command.
#[test]
fn long_reply_and_long_prompt_cross_without_deadlock() {
    let dir = scratch("cross");
    let (deltas, said) = reply(4000, 7);
    assert!(deltas.len() > 1 << 20, "reply exceeds any pipe buffer");
    fs::write(dir.join("head.jsonl"), &deltas).expect("head");
    fs::write(
        dir.join("tail.jsonl"),
        stop("end_turn") + &result("success", false),
    )
    .expect("tail");
    let program = stub(
        &dir,
        &format!(
            "cd '{}'\ncat head.jsonl\nwc -c > stdin-bytes\ncat tail.jsonl",
            dir.display()
        ),
    );
    let document = doc(512 * 1024);
    let expected = kks_reader::transform::prompt(&document, PromptMode::Full)
        .user
        .len();
    let (outcome, lines) = run(program, document, |_| Ok(()));
    let outcome = outcome.expect("rewrite succeeds");
    assert!(outcome.complete, "{outcome:?}");
    assert_eq!(spoken(&lines), said, "every sentence, in order");
    let got: usize = fs::read_to_string(dir.join("stdin-bytes"))
        .expect("stdin count")
        .trim()
        .parse()
        .expect("number");
    assert_eq!(got, expected, "the whole prompt reached the command");
}

/// A clean exit after a closed tag, with no final result event, must not
/// count as a complete reply. Lines already produced stay.
#[test]
fn clean_exit_without_result_is_incomplete() {
    let dir = scratch("noresult");
    let (deltas, said) = reply(50, 11);
    fs::write(dir.join("reply.jsonl"), &deltas).expect("reply");
    let program = stub(
        &dir,
        &format!("cat > /dev/null\ncat '{}/reply.jsonl'", dir.display()),
    );
    let (outcome, lines) = run(program, doc(64), |_| Ok(()));
    let outcome = outcome.expect("an incomplete reply is an outcome, not an error");
    assert!(!outcome.complete, "{outcome:?}");
    assert!(
        outcome.flags.iter().any(|f| f.contains("final result")),
        "{outcome:?}"
    );
    assert_eq!(spoken(&lines), said);
}

/// The command says the message stopped for a reason other than its end.
#[test]
fn reported_early_stop_is_incomplete() {
    let dir = scratch("early");
    let (deltas, _) = reply(20, 13);
    fs::write(
        dir.join("reply.jsonl"),
        deltas + &stop("max_tokens") + &result("success", false),
    )
    .expect("reply");
    let program = stub(
        &dir,
        &format!("cat > /dev/null\ncat '{}/reply.jsonl'", dir.display()),
    );
    let (outcome, lines) = run(program, doc(64), |_| Ok(()));
    let outcome = outcome.expect("outcome");
    assert!(!outcome.complete, "{outcome:?}");
    assert!(
        outcome.flags.iter().any(|f| f.contains("max_tokens")),
        "{outcome:?}"
    );
    assert_eq!(lines.len(), 20);
}

/// A result that reports an error is a failure even with exit status 0.
#[test]
fn error_result_with_clean_exit_fails() {
    let dir = scratch("errresult");
    let (deltas, _) = reply(3, 5);
    fs::write(
        dir.join("reply.jsonl"),
        deltas + &result("error_during_execution", true),
    )
    .expect("reply");
    let program = stub(
        &dir,
        &format!("cat > /dev/null\ncat '{}/reply.jsonl'", dir.display()),
    );
    let (outcome, lines) = run(program, doc(64), |_| Ok(()));
    let error = outcome.expect_err("an error result is not success");
    assert!(
        error.to_string().contains("error_during_execution"),
        "{error}"
    );
    assert_eq!(lines.len(), 3, "earlier lines stay");
}

/// An abrupt end: the command dies mid-reply.
#[test]
fn abrupt_exit_fails() {
    let dir = scratch("abrupt");
    let (deltas, _) = reply(10, 9);
    fs::write(dir.join("reply.jsonl"), deltas).expect("reply");
    let program = stub(
        &dir,
        &format!(
            "cat > /dev/null\ncat '{}/reply.jsonl'\nkill -9 $$",
            dir.display()
        ),
    );
    let (outcome, lines) = run(program, doc(64), |_| Ok(()));
    assert!(outcome.is_err(), "{outcome:?}");
    assert_eq!(lines.len(), 10);
}

/// The first sentence arrives while the command is still running: the
/// stand-in withholds the rest until the reader has seen that sentence.
#[test]
fn sentences_stream_before_the_reply_ends() {
    let dir = scratch("stream");
    let (first, _) = reply(1, 3);
    let (rest, _) = reply(5, 4);
    fs::write(dir.join("first.jsonl"), first).expect("first");
    fs::write(
        dir.join("rest.jsonl"),
        rest + &stop("end_turn") + &result("success", false),
    )
    .expect("rest");
    let program = stub(
        &dir,
        &format!(
            "cd '{}'\ncat > /dev/null\ncat first.jsonl\ni=0\nwhile [ ! -e go ]; do i=$((i+1)); [ $i -gt 400 ] && exit 3; sleep 0.025; done\ncat rest.jsonl",
            dir.display()
        ),
    );
    let go = dir.join("go");
    let (outcome, lines) = run(program, doc(64), move |_| {
        drop(fs::write(&go, b""));
        Ok(())
    });
    let outcome = outcome.expect("streamed rewrite succeeds");
    assert!(outcome.complete);
    assert_eq!(lines.len(), 6);
}

/// The consumer stops the reply part-way. The command is stopped promptly
/// even though it would otherwise keep running, and the prompt writer does
/// not hold the reader.
#[test]
fn cancellation_stops_a_running_command() {
    let dir = scratch("cancel");
    let (first, _) = reply(2, 6);
    fs::write(dir.join("first.jsonl"), first).expect("first");
    let program = stub(
        &dir,
        &format!("cat '{}/first.jsonl'\nexec sleep 30", dir.display()),
    );
    let started = Instant::now();
    // A prompt larger than a pipe that the stand-in never reads.
    let (outcome, lines) = run(program, doc(512 * 1024), |_| {
        Err(io::Error::other("listener stopped"))
    });
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    let error = outcome.expect_err("cancelled");
    assert!(error.to_string().contains("listener stopped"), "{error}");
    assert_eq!(lines.len(), 1);
}

/// Synthesis of the first sentence can take longer than the command
/// takes to produce a complete reply. It must not fill the provider pipe.
#[test]
fn drains_the_providers_final_record_while_the_first_sentence_is_busy() {
    let dir = scratch("drain");
    let (first, _) = reply(1, 100);
    fs::write(dir.join("first"), first).unwrap();
    let tail = format!(
        "{}{{\"type\":\"result\",\"subtype\":\"success\",\"result\":\"{}\"}}\n",
        stop("end_turn"),
        "x".repeat(512 * 1024)
    );
    fs::write(dir.join("tail"), tail).unwrap();
    let program = stub(
        &dir,
        &format!(
            "cd '{}'\ncat >/dev/null\ncat first\ncat tail && touch drained",
            dir.display()
        ),
    );
    let drained = dir.join("drained");
    let (result, lines) = run(program, doc(64), move |_| {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !drained.exists() {
            if Instant::now() > deadline {
                return Err(io::Error::other("reply blocked by synthesis"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    });
    assert!(result.expect("provider finished during synthesis").complete);
    assert_eq!(lines.len(), 1);
    fs::remove_dir_all(dir).unwrap();
}
