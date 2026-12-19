//! Checks against the supplied fixtures in `acceptance`, named by the
//! outcome they bear on. Each prints what it observed. Stand-in programs
//! from `tests/stubs` (clipboard, rewrite) and `tests/stubs2` (koko, mpv,
//! shared with `pass2.rs`) record what the reader's adapters send them: they
//! show the adapters' side of the contract, not that the real programs agree.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command as Proc, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kks_reader::adapters::ClaudeCommand;
use kks_reader::check;
use kks_reader::clock::{VirtualClock, WallClock};
use kks_reader::document::{BlockId, Document, Markdown};
use kks_reader::json::Json;
use kks_reader::native::{Kokoro, Queue};
use kks_reader::reader::{Command, Effect, Reader, View};
use kks_reader::render;
use kks_reader::rendition::{PromptMode, Rendition, State};
use kks_reader::source::{ClipboardCommand, FileSource, MemorySource, Source};
use kks_reader::speech::{SpeechEngine, Spoken, Synthetic, WordClock};
use kks_reader::store::{self, DirStore, MemoryStore, SessionStore};
use kks_reader::transform::{
    DeltaSource, Direct, Model, Prompt, ScriptBuilder, ScriptLine, Scripted, Transformer, produce,
};

const EXE: &str = env!("CARGO_BIN_EXE_kks-reader");

fn fix(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("acceptance")
        .join(name)
}

fn bytes(name: &str) -> Vec<u8> {
    fs::read(fix(name)).expect(name)
}

fn string(name: &str) -> String {
    fs::read_to_string(fix(name)).expect(name)
}

fn deltas(name: &str) -> Vec<String> {
    Scripted::from_jsonl(&string(name), name)
        .expect(name)
        .deltas
}

fn recorded(name: &str) -> Model<Scripted> {
    Model(Scripted {
        deltas: deltas(name),
        label: name.into(),
        ..Scripted::default()
    })
}

/// source.md, full.jsonl and the legacy word clock, on a hand-driven clock.
fn full() -> (Reader, VirtualClock, usize) {
    check::build(
        &bytes("source.md"),
        deltas("full.jsonl"),
        PromptMode::Full,
        &string("legacy.json"),
        Some(&bytes("legacy.wav")),
    )
    .expect("fixture")
}

fn fixture(name: &str, mode: PromptMode) -> (Reader, VirtualClock) {
    let (reader, clock, _) = check::build(
        &bytes("source.md"),
        deltas(name),
        mode,
        &string("legacy.json"),
        None,
    )
    .expect("fixture");
    (reader, clock)
}

/// long.md read directly with estimated timing.
fn long() -> (Reader, VirtualClock) {
    let doc = Document::new("long.md", bytes("long.md"), &Markdown);
    let clock = VirtualClock::default();
    let mut reader = Reader::new(doc.clone(), Box::new(clock.clone()), 30, 100);
    let mut engine = Synthetic::new(false);
    let index = reader.begin(Rendition::new(
        PromptMode::Direct,
        Direct.describe(),
        engine.describe(),
    ));
    produce(
        &doc,
        PromptMode::Direct,
        &mut Direct,
        &mut engine,
        &mut |p| {
            reader.ingest(index, p);
        },
    );
    (reader, clock)
}

fn hold(reader: &mut Reader, clock: &VirtualClock, ms: u64) {
    clock.hold_at(ms);
    reader.tick();
}

fn rows(reader: &Reader) -> Vec<(String, String)> {
    let mut frame = Vec::new();
    render::frame(reader, &mut frame).expect("frame");
    render::rows_of(&frame, reader.rows)
}

fn body(reader: &Reader) -> Vec<String> {
    rows(reader)
        .into_iter()
        .take(render::body_rows(reader.rows))
        .map(|r| r.0)
        .collect()
}

fn marked(reader: &Reader) -> Vec<String> {
    body(reader)
        .iter()
        .filter(|r| r.trim_start().starts_with('▌'))
        .map(|r| r.trim().to_owned())
        .collect()
}

fn inverse(reader: &Reader) -> String {
    rows(reader).into_iter().map(|r| r.1).collect()
}

fn status(reader: &Reader) -> String {
    rows(reader).last().expect("status").0.clone()
}

/// The bottom row, checked against R06: a state icon, elapsed and total
/// time, then only the seek track. No words, labels, counts or notes.
fn footer(reader: &Reader) -> String {
    let row = status(reader);
    let mut chars = row.chars();
    let icon = chars.next().unwrap_or(' ');
    assert!("▶⏸…■✖".contains(icon), "footer icon {icon:?} in {row:?}");
    let rest: String = chars.collect();
    let clocks: Vec<char> = rest.chars().take(15).collect();
    let shape: String = clocks
        .iter()
        .map(|c| if c.is_ascii_digit() { '9' } else { *c })
        .collect();
    assert_eq!(shape, " 99:99 / 99:99 ", "footer clocks in {row:?}");
    let track: String = rest.chars().skip(15).collect();
    assert!(
        !track.is_empty() && track.chars().all(|c| "━─●·".contains(c)),
        "only the track follows the clocks: {row:?}"
    );
    assert_eq!(
        row.chars().count(),
        reader.cols,
        "the track fills the row: {row:?}"
    );
    row
}

fn info(reader: &Reader) -> String {
    rows(reader)[reader.rows - 2].0.clone()
}

fn top(reader: &Reader) -> usize {
    let now = reader.now();
    let lay = render::layout(reader, reader.view, &now);
    render::top(reader, reader.view, &lay)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kks-accept-{}-{name}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).expect("scratch");
    dir
}

/// Copy a stand-in program into `dir`. It records beside itself.
fn stub(dir: &Path, name: &str) -> String {
    let to = dir.join(name);
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/stubs")
            .join(name),
        &to,
    )
    .expect("stub");
    to.to_string_lossy().into_owned()
}

/// Copy a stand-in for the reader's own speech and player adapters, from
/// `tests/stubs2`, shared with the pass-2 PCM checks.
fn native_stub(dir: &Path, name: &str) -> String {
    let to = dir.join(name);
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/stubs2")
            .join(name),
        &to,
    )
    .expect("stub");
    to.to_string_lossy().into_owned()
}

fn lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .map(|s| s.lines().map(str::to_owned).collect())
        .unwrap_or_default()
}

fn script(parts: &[&str], known: &[BlockId]) -> (Vec<(String, Vec<BlockId>)>, bool) {
    let mut builder = ScriptBuilder::new(known.to_vec(), true);
    let mut out = Vec::new();
    let mut emit = |line: ScriptLine| {
        out.push((line.text, line.refs));
        Ok(())
    };
    for part in parts {
        builder.feed(part, &mut emit).expect("feed");
    }
    let complete = builder.finish(&mut emit).expect("finish").complete;
    (out, complete)
}

fn ids(list: &[u32]) -> Vec<BlockId> {
    list.iter().copied().map(BlockId).collect()
}

#[test]
fn in02_path_and_stdin_keep_identical_bytes() {
    let original = bytes("source.md");
    let path = fix("source.md");
    let by_path = Proc::new(EXE)
        .arg("source")
        .arg(&path)
        .output()
        .expect("run");
    let mut child = Proc::new(EXE)
        .args(["source", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("run");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(&original)
        .expect("pipe");
    let by_stdin = child.wait_with_output().expect("wait");
    assert_eq!(by_path.stdout, original);
    assert_eq!(by_stdin.stdout, original);
    assert!(original.windows(3).any(|w| w == "’".as_bytes()));
    assert!(original.windows(2).any(|w| w == b"\n\n"));
    assert!(original.ends_with(b"again.\n"));
    println!(
        "IN02 path {} bytes, stdin {} bytes, both equal to source.md ({} bytes); curly \
         apostrophe, blank lines and final newline present",
        by_path.stdout.len(),
        by_stdin.stdout.len(),
        original.len()
    );
}

#[test]
fn in03_clipboard_read_once_only_when_asked() {
    let dir = scratch("in03");
    let paste = stub(&dir, "pbpaste");
    let model = stub(&dir, "claude");
    fs::write(dir.join("clipboard-content"), "First copy.\n").expect("write");
    let runs = || lines(&dir.join("pbpaste-runs")).len();

    let mut source = ClipboardCommand {
        program: paste.clone(),
    };
    let doc = Document::new(
        &source.origin(),
        source.read().expect("clipboard"),
        &Markdown,
    );
    assert_eq!(runs(), 1);
    fs::write(dir.join("clipboard-content"), "Second copy.\n").expect("write");
    let reader = Reader::new(doc, Box::new(VirtualClock::default()), 30, 100);
    let mut session = DirStore {
        dir: dir.join("session"),
    };
    session.save(&store::snapshot(&reader)).expect("save");
    let replay = session.load().expect("replay");
    assert_eq!(replay.doc.bytes, b"First copy.\n");
    assert_eq!(runs(), 1, "replay must not read the clipboard");

    let file = Proc::new(EXE)
        .arg("source")
        .arg(fix("source.md"))
        .args(["--clipboard-cmd", &paste])
        .output()
        .expect("run");
    assert!(file.status.success());
    let mut piped = Proc::new(EXE)
        .args(["source", "-", "--clipboard-cmd", &paste])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .expect("run");
    piped
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"piped\n")
        .expect("pipe");
    assert!(piped.wait().expect("wait").success());
    assert_eq!(runs(), 1, "file and stdin must not read the clipboard");

    fs::write(dir.join("clipboard-content"), "").expect("write");
    let empty = Proc::new(EXE)
        .args(["read", "--clipboard", "--clipboard-cmd", &paste])
        .args([
            "--mode",
            "full",
            "--rewrite-cmd",
            &model,
            "--consent",
            "yes",
        ])
        .output()
        .expect("run");
    let said = String::from_utf8_lossy(&empty.stderr);
    assert_eq!(empty.status.code(), Some(2));
    assert!(
        said.contains("the clipboard is empty: copy the text first"),
        "{said}"
    );
    assert!(
        !dir.join("claude-args-0").exists(),
        "no model call on an empty clipboard"
    );
    println!(
        "IN03 explicit read ran the paste command once; snapshot {:?} kept after the clipboard \
         changed; file, stdin and replay ran it 0 times; empty clipboard: exit 2, {:?}, model \
         stand-in calls 0",
        String::from_utf8_lossy(&replay.doc.bytes),
        said.trim()
    );
    drop(fs::remove_dir_all(dir));
}

/// IN04, corrected 14 December: bare invocation and `--mode full|summary|
/// key-points` are the owner's explicit rewrite action and send once with no
/// question. That positive path needs a terminal, so it is proven in a real
/// PTY by `tests/native_pty.py bare`, `bare-summary`, `bare-key-points` and
/// `bare-direct`. Here, without a terminal, no mode may forward the text or
/// ask a question. Supersedes the earlier question-first test.
#[test]
fn in04_no_question_and_nothing_forwarded_without_a_terminal() {
    let dir = scratch("in04");
    let model = stub(&dir, "claude");
    fs::copy(fix("full.jsonl"), dir.join("reply.jsonl")).expect("reply");
    let source = fs::read_to_string(fix("source.md")).expect("source");
    for mode in ["full", "summary", "key-points", "direct"] {
        let run = Proc::new(EXE)
            .arg("read")
            .arg(fix("source.md"))
            .args(["--mode", mode, "--rewrite-cmd", &model])
            .output()
            .expect("run");
        let said = String::from_utf8_lossy(&run.stderr).into_owned();
        assert!(
            !said.contains("[y/N]") && !said.contains("Send it?"),
            "{mode}: asked a question: {said}"
        );
        assert!(
            !dir.join("claude-args-0").exists(),
            "{mode}: forwarded the text with no terminal to read it in"
        );
    }
    assert_eq!(
        fs::read_to_string(fix("source.md")).expect("source"),
        source
    );
    println!("IN04 without a terminal: no question and 0 rewrite calls in all four modes");
    drop(fs::remove_dir_all(dir));
}

#[test]
fn in05_six_blocks_no_block_from_code_and_stable_identities() {
    let (reader, _, _) = full();
    assert_eq!(reader.doc.blocks.len(), 6);
    let code = String::from_utf8_lossy(reader.doc.raw(&reader.doc.blocks[4])).into_owned();
    assert!(code.contains("<s id=\"999\">"));
    for s in &reader.renditions[0].sentences {
        assert!(
            s.refs.iter().all(|id| (1..=6).contains(&id.0)),
            "{:?}",
            s.refs
        );
    }
    let dir = scratch("in05");
    let mut session = DirStore { dir: dir.clone() };
    session.save(&store::snapshot(&reader)).expect("save");
    let again = session.load().expect("load");
    assert_eq!(again.doc.blocks, reader.doc.blocks);
    println!(
        "IN05 6 blocks; block 5 holds the literal tag text and is one code block; no \
         sentence references 999; reopened identities equal: {:?}",
        again
            .doc
            .blocks
            .iter()
            .map(|b| (b.id.0, b.span.clone()))
            .collect::<Vec<_>>()
    );
    drop(fs::remove_dir_all(dir));
}

#[test]
fn sp01_modes_send_distinct_instructions_and_direct_sends_none() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sp01-{}", std::process::id()));
    fs::create_dir(&dir).expect("create command recording directory");
    let model = stub(&dir, "claude");
    fs::copy(fix("full.jsonl"), dir.join("reply.jsonl")).expect("reply");
    let doc = Document::new("source.md", bytes("source.md"), &Markdown);
    for mode in [PromptMode::Full, PromptMode::Summary, PromptMode::KeyPoints] {
        Model(ClaudeCommand::new(&model))
            .transform(&doc, mode, &mut |_| Ok(()))
            .expect("stand-in model");
    }
    for i in 0..3 {
        let args = lines(&dir.join(format!("claude-args-{i}")));
        assert!(args.iter().any(|arg| arg == "--safe-mode"));
        assert!(
            args.windows(2)
                .any(|pair| pair[0] == "--setting-sources" && pair[1].is_empty())
        );
    }
    let sent: Vec<String> = (0..3)
        .map(|i| fs::read_to_string(dir.join(format!("claude-stdin-{i}"))).expect("recorded"))
        .collect();
    assert!(sent[0].starts_with("Mode: full reading."));
    assert!(sent[1].starts_with("Mode: summary."));
    assert!(sent[2].starts_with("Mode: key points."));
    assert!(sent[0] != sent[1] && sent[1] != sent[2] && sent[0] != sent[2]);
    let mut direct = Vec::new();
    Direct
        .transform(&doc, PromptMode::Direct, &mut |line| {
            direct.push(line);
            Ok(())
        })
        .expect("direct");
    assert!(
        !dir.join("claude-args-3").exists(),
        "direct called the model"
    );
    for line in &direct {
        let range = line.source.clone().expect("exact source");
        assert_eq!(
            String::from_utf8_lossy(&doc.bytes[range]).replace('\n', " "),
            line.text
        );
    }
    assert_eq!(doc.bytes, bytes("source.md"));
    println!(
        "SP01 three calls recorded, first lines: {:?}; direct produced {} lines of original \
         text with 0 model calls; original unchanged",
        sent.iter()
            .map(|s| s.lines().next().unwrap_or(""))
            .collect::<Vec<_>>(),
        direct.len()
    );
    drop(fs::remove_dir_all(dir));
}

struct Held {
    deltas: Vec<String>,
    spoken: Arc<Mutex<Vec<String>>>,
    after_third: Arc<Mutex<Vec<String>>>,
}

impl DeltaSource for Held {
    fn describe(&self) -> String {
        "held reply".into()
    }
    fn provider(&self) -> Option<String> {
        None
    }
    fn deltas(
        &mut self,
        _: &Prompt,
        emit: &mut dyn FnMut(&str) -> io::Result<()>,
    ) -> io::Result<()> {
        for (i, delta) in self.deltas.iter().enumerate() {
            emit(delta)?;
            if i == 2 {
                // The reply is held here: this is what synthesis already has.
                *self.after_third.lock().expect("lock") = self.spoken.lock().expect("lock").clone();
            }
        }
        Ok(())
    }
}

struct Recording {
    inner: WordClock,
    spoken: Arc<Mutex<Vec<String>>>,
}

impl SpeechEngine for Recording {
    fn describe(&self) -> String {
        "recording engine".into()
    }
    fn speak(&mut self, sentence: &str) -> io::Result<Spoken> {
        self.spoken.lock().expect("lock").push(sentence.into());
        self.inner.speak(sentence)
    }
    fn calls(&self) -> usize {
        self.inner.calls()
    }
}

#[test]
fn sp02_first_sentences_reach_synthesis_before_the_reply_ends() {
    let doc = Document::new("source.md", bytes("source.md"), &Markdown);
    let spoken = Arc::new(Mutex::new(Vec::new()));
    let after_third = Arc::new(Mutex::new(Vec::new()));
    let mut model = Model(Held {
        deltas: deltas("full.jsonl"),
        spoken: spoken.clone(),
        after_third: after_third.clone(),
    });
    let mut engine = Recording {
        inner: WordClock::from_legacy(&string("legacy.json"), None).expect("clock"),
        spoken: spoken.clone(),
    };
    produce(&doc, PromptMode::Full, &mut model, &mut engine, &mut |_| {});
    let early = after_third.lock().expect("lock").clone();
    let all = spoken.lock().expect("lock").clone();
    assert_eq!(early, ["A short retry guide.", "Keep this page open."]);
    assert_eq!(all.len(), 7);
    assert!(
        all.iter().all(|s| s.split_whitespace().count() >= 3),
        "{all:?}"
    );
    println!("SP02 held after delta 3 of 8, synthesis already had {early:?}; all 7: {all:?}");
}

#[test]
fn sp03_any_single_cut_gives_the_same_script() {
    let known = ids(&[1, 2, 3, 4, 5, 6]);
    let whole: String = deltas("full.jsonl").concat();
    let (reference, complete) = script(&[&whole], &known);
    assert!(complete);
    let texts: Vec<&str> = reference.iter().map(|l| l.0.as_str()).collect();
    assert_eq!(
        texts,
        [
            "A short retry guide.",
            "Keep this page open.",
            "I’ll explain why.",
            "Set max retries to three before starting.",
            "Keep the original log.",
            "The example contains code & data.",
            "Read the error and try again."
        ]
    );
    let refs: Vec<Vec<u32>> = reference
        .iter()
        .map(|l| l.1.iter().map(|b| b.0).collect())
        .collect();
    assert_eq!(
        refs,
        [
            vec![1],
            vec![2],
            vec![2],
            vec![3],
            vec![4],
            vec![5],
            vec![6]
        ]
    );
    let mut cuts = 0;
    for (at, _) in whole.char_indices().skip(1) {
        assert_eq!(
            script(&[&whole[..at], &whole[at..]], &known).0,
            reference,
            "cut at {at}"
        );
        cuts += 1;
    }
    let singles: Vec<String> = whole.chars().map(String::from).collect();
    let singles: Vec<&str> = singles.iter().map(String::as_str).collect();
    assert_eq!(
        script(&singles, &known).0,
        reference,
        "one character per delta"
    );
    assert!(
        texts
            .iter()
            .all(|t| !t.contains('<') && !t.contains('>') && !t.contains("&amp"))
    );
    println!(
        "SP03 {cuts} two-part cuts and {} one-character deltas all gave {texts:?} with refs \
         {refs:?}",
        singles.len()
    );
}

#[test]
fn sp04_one_summary_utterance_maps_to_blocks_three_and_four() {
    let (mut reader, clock) = fixture("summary.jsonl", PromptMode::Summary);
    let sentences = &reader.renditions[0].sentences;
    assert_eq!(sentences.len(), 1);
    assert_eq!(sentences[0].refs, ids(&[3, 4]));
    hold(&mut reader, &clock, 500);
    reader.apply(Command::ToggleView);
    let shown = marked(&reader);
    assert_eq!(
        shown,
        [
            "▌ 1. Set `MAX_RETRIES = 3` before starting.",
            "▌ 2. Keep the original log."
        ]
    );
    println!(
        "SP04 utterance {:?} refs [3, 4]; original marks exactly {shown:?}",
        reader.renditions[0].sentences[0].text
    );
}

#[test]
fn sp05_unknown_and_broken_replies_claim_no_block() {
    for (name, text, flag) in [
        ("unknown.jsonl", "Unknown.", "unknown reference 999"),
        ("broken.jsonl", "No closing tag", "reply ended inside"),
    ] {
        let (mut reader, clock) = fixture(name, PromptMode::Full);
        let rendition = reader.renditions[0].clone();
        assert_eq!(rendition.sentences.len(), 1, "{name}");
        let sentence = &rendition.sentences[0];
        assert_eq!(sentence.text, text);
        assert!(
            sentence.refs.is_empty(),
            "{name} assigned {:?}",
            sentence.refs
        );
        assert!(
            sentence.flags.iter().any(|f| f.contains(flag)),
            "{:?}",
            sentence.flags
        );
        hold(&mut reader, &clock, 1);
        let spoken = body(&reader).join("\n");
        assert!(!spoken.contains('<') && !spoken.contains("id="), "{spoken}");
        let bottom = footer(&reader);
        assert!(
            !bottom.contains("unmapped"),
            "the footer stays fixed: {bottom}"
        );
        assert!(
            info(&reader).contains("mapping problem"),
            "{}",
            info(&reader)
        );
        reader.apply(Command::ToggleView);
        assert!(
            marked(&reader).is_empty(),
            "{name} marked {:?}",
            marked(&reader)
        );
        if name == "broken.jsonl" {
            assert!(
                matches!(rendition.state, State::Interrupted(_)),
                "{:?}",
                rendition.state
            );
            assert!(info(&reader).contains("incomplete"), "{}", info(&reader));
        } else {
            assert_eq!(rendition.state, State::Complete);
        }
        println!(
            "SP05 {name}: spoke {text:?}, refs none, flags {:?}, state {:?}, info {:?}, \
             footer fixed, original marks none",
            sentence.flags,
            rendition.state,
            info(&reader).trim()
        );
    }
}

#[test]
fn sp06_untagged_rendition_shows_no_highlight_even_after_an_aligned_one() {
    let (mut reader, clock, _) = full();
    hold(&mut reader, &clock, 5750);
    reader.apply(Command::ToggleView);
    assert_eq!(
        marked(&reader).len(),
        1,
        "the aligned rendition marks block 3 first"
    );
    let doc = reader.doc.clone();
    let mut model = recorded("untagged.jsonl");
    let mut engine = Synthetic::new(false);
    let index = reader.begin(Rendition::new(
        PromptMode::Untagged,
        model.describe(),
        engine.describe(),
    ));
    produce(
        &doc,
        PromptMode::Untagged,
        &mut model,
        &mut engine,
        &mut |p| {
            reader.ingest(index, p);
        },
    );
    hold(&mut reader, &clock, 300);
    assert_eq!(reader.view, View::Original);
    assert!(reader.now().blocks.is_empty());
    assert!(
        marked(&reader).is_empty(),
        "leftover or guessed mark: {:?}",
        marked(&reader)
    );
    assert!(inverse(&reader).is_empty());
    assert!(info(&reader).contains("unaligned"), "{}", info(&reader));
    reader.apply(Command::ToggleView);
    assert!(info(&reader).contains("unaligned"), "{}", info(&reader));
    footer(&reader);
    let spoken = body(&reader).join(" ");
    assert!(spoken.contains("An overview without a source reference."));
    reader.apply(Command::ToggleView);
    assert!(marked(&reader).is_empty());
    println!(
        "SP06 untagged plays {:?}; info {:?}; original shows 0 marks and 0 inverted cells \
         after the aligned rendition had marked block 3",
        reader.renditions[1].sentences[0].text,
        info(&reader).trim()
    );
}

fn wait_for(what: &str, mut test: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !test() {
        assert!(Instant::now() < end, "never saw {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Markdown marks blanked one for one, as the voice must be given them:
/// written here from the README contract, not taken from the reader.
fn blanked(text: &str) -> String {
    text.chars()
        .map(|c| if "`*_#|~".contains(c) { ' ' } else { c })
        .collect()
}

#[test]
fn sp07_command_adapters_against_recording_stand_ins() {
    let dir = scratch("sp07");
    let claude = stub(&dir, "claude");
    let (koko, mpv) = (native_stub(&dir, "koko"), native_stub(&dir, "mpv"));
    fs::copy(fix("full.jsonl"), dir.join("reply.jsonl")).expect("reply");
    let doc = Document::new("source.md", bytes("source.md"), &Markdown);
    let home = dir.join("kokoro");
    let mut model = Model(ClaudeCommand::new(&claude));
    let mut engine = Kokoro::new(&koko, home.clone(), "af_test.7+bf_other.3", "1.7");
    let player = Queue::new(&mpv, vec!["--ao=null".into()]);
    let mut reader = Reader::new(doc.clone(), Box::new(player), 30, 100);
    let index = reader.begin(Rendition::new(
        PromptMode::Full,
        model.describe(),
        engine.describe(),
    ));
    produce(&doc, PromptMode::Full, &mut model, &mut engine, &mut |p| {
        reader.ingest(index, p);
    });
    assert_eq!(reader.failure, None);
    let rendition = reader.renditions[0].clone();
    assert_eq!(
        rendition.state,
        State::Complete,
        "the stand-in ends with end_turn and a successful result event"
    );

    let args = lines(&dir.join("claude-args-0"));
    for needed in [
        "-p",
        "haiku",
        "stream-json",
        "--include-partial-messages",
        "--no-session-persistence",
    ] {
        assert!(
            args.iter().any(|a| a == needed),
            "claude was not given {needed}: {args:?}"
        );
    }
    let prompt = fs::read_to_string(dir.join("claude-stdin-0")).expect("prompt");
    assert!(
        prompt.contains("<b id=\"3\" kind=\"item\">1. Set `MAX_RETRIES = 3` before starting.</b>")
    );
    assert!(prompt.contains("&lt;s id=\"999\"&gt;This is code &amp; data.&lt;/s&gt;"));

    // One koko run per sentence, the sentence as its last argument.
    let heard = lines(&dir.join("koko-sentences"));
    let wanted: Vec<String> = rendition
        .sentences
        .iter()
        .map(|s| blanked(&s.text))
        .filter(|s| s.chars().any(char::is_alphanumeric))
        .collect();
    assert_eq!(heard, wanted, "koko must get each whole sentence once");
    let runs = fs::read_dir(&dir)
        .expect("dir")
        .filter(|e| {
            e.as_ref()
                .is_ok_and(|e| e.file_name().to_string_lossy().starts_with("koko-args-"))
        })
        .count();
    assert_eq!(runs, heard.len(), "one run per sentence");
    let koko_args = lines(&dir.join("koko-args-0")).join(" ");
    let models = home.join("models");
    let expected = format!(
        "--model {} --data {} --style af_test.7+bf_other.3 --speed 1.7 --mono --timestamps text -o ",
        models.join("kokoro-v1.0-timestamped.onnx").display(),
        models.join("voices-v1.0.bin").display()
    );
    assert!(koko_args.starts_with(&expected), "{koko_args}");
    assert!(
        koko_args.ends_with(&format!(" -- {}", wanted[0])),
        "{koko_args}"
    );
    let words: usize = heard.iter().map(|s| s.split_whitespace().count()).sum();
    assert_eq!(
        rendition.pcm.len(),
        words * 6000 * 2,
        "16-bit audio from each float WAV, 250 ms a word"
    );
    assert_eq!(rendition.generated_ms(), words as u64 * 250);
    for sentence in &rendition.sentences {
        let timing = sentence.timing.as_ref().expect("timed");
        assert!(
            timing.exact_words,
            "{:?} has koko's word rows",
            sentence.text
        );
        assert!(
            timing
                .words
                .iter()
                .all(|w| (w.start_ms - timing.start_ms) % 250 == 0 && w.end_ms - w.start_ms == 250),
            "{:?}",
            timing.words
        );
    }

    // The stand-in plays on the wall clock from the first file, so the
    // place when paused is wherever playback had reached.
    reader.tick();
    reader.apply(Command::TogglePause);
    assert!(reader.paused());
    let paused_at = reader.pos_ms;
    reader.apply(Command::ScrubForward);
    let target = paused_at + 5000;
    assert_eq!(reader.pos_ms, target);
    let taken = || {
        fs::read_to_string(dir.join("mpv-decoded.json"))
            .ok()
            .and_then(|t| Json::parse(&t).ok())
            .and_then(|j| j.get("bytes").and_then(Json::u64))
    };
    wait_for("the player to decode all audio", || {
        taken() == Some(rendition.pcm.len() as u64)
    });
    reader.close();
    let commands: Vec<Json> = lines(&dir.join("mpv-commands"))
        .iter()
        .map(|c| Json::parse(c).expect("command"))
        .collect();
    let named = |c: &Json, name: &str, arg: Option<&Json>| match c {
        Json::Arr(parts) => {
            parts.first().and_then(Json::str) == Some(name)
                && arg.is_none_or(|a| parts.get(1) == Some(a))
        }
        _ => false,
    };
    let loads = commands
        .iter()
        .filter(|c| named(c, "loadfile", None))
        .count();
    assert_eq!(loads, heard.len(), "one file per spoken sentence");
    assert!(
        commands
            .iter()
            .any(|c| named(c, "get_property", Some(&Json::text("time-pos"))))
    );
    assert!(commands.iter().any(|c| matches!(c, Json::Arr(p)
        if p.first().and_then(Json::str) == Some("set_property")
            && p.get(1).and_then(Json::str) == Some("pause")
            && p.get(2) == Some(&Json::Bool(true)))));
    let base = rendition
        .sentences
        .iter()
        .filter_map(|s| s.timing.as_ref())
        .filter(|t| t.start_ms <= target)
        .map(|t| t.start_ms)
        .max()
        .expect("sentence at the target");
    let within = (target - base) as f64 / 1000.0;
    assert!(
        commands.iter().any(|c| matches!(c, Json::Arr(p)
            if p.first().and_then(Json::str) == Some("seek")
                && p.get(1).and_then(Json::num).is_some_and(|x| (x - within).abs() < 1e-9)
                && p.get(2).and_then(Json::str) == Some("absolute+exact"))),
        "no seek to {within} s within the file at {base} ms: {commands:?}"
    );
    assert!(
        commands.last().is_some_and(|c| named(c, "quit", None)),
        "closing asks mpv to quit"
    );
    let mpv_args = lines(&dir.join("mpv-args"));
    for needed in [
        "--no-config",
        "--no-video",
        "--pause=yes",
        "--input-ipc-client=fd://0",
    ] {
        assert!(mpv_args.iter().any(|a| a == needed), "{mpv_args:?}");
    }
    assert_eq!(
        mpv_args.last().map(String::as_str),
        Some("--ao=null"),
        "extra arguments follow"
    );

    let mut other = Kokoro::new(&koko, home, "bf_alice.1", "0.9");
    other.speak("A second voice.").expect("stand-in koko");
    let changed = lines(&dir.join("koko-args")).join(" ");
    assert!(
        changed.contains("--style bf_alice.1 --speed 0.9 --mono --timestamps text -o ")
            && changed.ends_with(" -- A second voice."),
        "{changed}"
    );

    // A run that exits cleanly without its result event is not complete.
    fs::write(dir.join("claude-no-result"), "").expect("write");
    let cut = Model(ClaudeCommand::new(&claude))
        .transform(&doc, PromptMode::Full, &mut |_| Ok(()))
        .expect("stand-in model");
    assert!(!cut.complete);
    assert!(
        cut.flags
            .iter()
            .any(|f| f.contains("without a final result event")),
        "{:?}",
        cut.flags
    );
    println!(
        "SP07 claude stand-in args {args:?}; koko stand-in ran once for each of {} sentences \
         with {koko_args:?}, then {changed:?}; mpv stand-in decoded {} bytes from {loads} files, \
         paused at {paused_at} ms, sought {within} s within the file at {base} ms; no result event gives {:?}",
        heard.len(),
        rendition.pcm.len(),
        cut.flags
    );
    drop(fs::remove_dir_all(dir));
}

#[test]
fn sp08_each_failed_stage_is_named_and_the_text_survives() {
    let original = bytes("source.md");
    let doc = Document::new("source.md", original.clone(), &Markdown);
    fn run(
        doc: &Document,
        model: &mut dyn Transformer,
        engine: &mut dyn SpeechEngine,
    ) -> (Reader, VirtualClock) {
        let clock = VirtualClock::default();
        let mut reader = Reader::new(doc.clone(), Box::new(clock.clone()), 30, 100);
        let index = reader.begin(Rendition::new(
            PromptMode::Full,
            model.describe(),
            engine.describe(),
        ));
        produce(doc, PromptMode::Full, model, engine, &mut |p| {
            reader.ingest(index, p)
        });
        (reader, clock)
    }
    let mut failing = recorded("full.jsonl");
    failing.0.fail_after = Some(4);
    let (mut reader, clock) = run(&doc, &mut failing, &mut Synthetic::new(false));
    assert_eq!(
        reader.failure.as_ref().map(|f| f.0.as_str()),
        Some("rewrite")
    );
    let made = reader.generated_ms();
    clock.advance(600_000);
    reader.tick();
    assert_eq!(
        reader.pos_ms, made,
        "the clock must stop at the audio that exists"
    );
    assert_eq!(reader.next_deadline_ms(), None);
    assert!(
        info(&reader).contains("rewrite failed"),
        "{}",
        info(&reader)
    );
    assert_eq!(reader.apply(Command::Quit), Effect::Quit);
    println!(
        "SP08 rewrite: {:?}; clock stopped at {made} ms; {:?}",
        reader.failure,
        info(&reader).trim()
    );

    let mut engine = Synthetic::new(false);
    engine.fail_at = Some(2);
    let (mut reader, _) = run(&doc, &mut recorded("full.jsonl"), &mut engine);
    assert_eq!(
        reader.failure.as_ref().map(|f| f.0.as_str()),
        Some("synthesis")
    );
    assert_eq!(
        reader.renditions[0].sentences.len(),
        3,
        "the unspoken sentence text is kept"
    );
    assert_eq!(reader.apply(Command::Quit), Effect::Quit);
    println!(
        "SP08 synthesis: {:?}; {:?}",
        reader.failure,
        info(&reader).trim()
    );

    let (mut reader, clock, _) = full();
    hold(&mut reader, &clock, 3000);
    clock.disconnect("player socket closed");
    reader.tick();
    clock.0.borrow_mut().pos = 9000;
    reader.tick();
    assert_eq!(
        reader.failure.as_ref().map(|f| f.0.as_str()),
        Some("player")
    );
    assert_eq!(
        reader.pos_ms, 3000,
        "no progress is claimed after the player is lost"
    );
    assert!(reader.paused());
    assert_eq!(reader.next_deadline_ms(), None);
    reader.apply(Command::ScrubForward);
    assert_eq!(reader.pos_ms, 3000);
    reader.apply(Command::ToggleView);
    assert!(
        body(&reader).join(" ").contains("MAX_RETRIES = 3"),
        "original still readable"
    );
    let dir = scratch("sp08");
    DirStore { dir: dir.clone() }
        .save(&store::snapshot(&reader))
        .expect("save after failure");
    assert_eq!(fs::read(dir.join("source.bin")).expect("source"), original);
    assert_eq!(reader.apply(Command::Quit), Effect::Quit);
    println!(
        "SP08 player: {:?}; position held at 3000 ms; original saved intact",
        reader.failure
    );

    let mpv = native_stub(&dir, "mpv");
    fs::write(dir.join("mpv-die-after"), "2").expect("write");
    let mut reader = Reader::new(doc.clone(), Box::new(Queue::new(&mpv, Vec::new())), 30, 100);
    let mut engine =
        WordClock::from_legacy(&string("legacy.json"), Some(&bytes("legacy.wav"))).expect("clock");
    let index = reader.begin(Rendition::new(
        PromptMode::Full,
        "recorded".into(),
        engine.describe(),
    ));
    produce(
        &doc,
        PromptMode::Full,
        &mut recorded("full.jsonl"),
        &mut engine,
        &mut |p| {
            reader.ingest(index, p);
        },
    );
    for _ in 0..4 {
        reader.tick();
    }
    assert_eq!(
        reader.failure.as_ref().map(|f| f.0.as_str()),
        Some("player"),
        "{:?}",
        reader.failure
    );
    reader.close();
    println!("SP08 mpv stand-in exited mid-session: {:?}", reader.failure);
    drop(fs::remove_dir_all(dir));
}

#[test]
fn rd01_rd02_toggle_keeps_the_word_and_never_touches_the_clock() {
    let (mut reader, clock, calls) = full();
    let seeks = clock.seeks();
    hold(&mut reader, &clock, 5750);
    assert_eq!(reader.view, View::Spoken);
    assert_eq!(inverse(&reader), "three");
    reader.apply(Command::ToggleView);
    assert_eq!(
        marked(&reader),
        ["▌ 1. Set `MAX_RETRIES = 3` before starting."]
    );
    assert_eq!(reader.pos_ms, 5750);
    reader.apply(Command::ToggleView);
    assert_eq!(inverse(&reader), "three");
    assert_eq!(
        (reader.pos_ms, clock.seeks(), clock.0.borrow().pause_calls),
        (5750, seeks.clone(), 0)
    );
    assert_eq!(calls, 7);
    // R04: word emphasis toggles by key; the section mark stays.
    reader.apply(Command::ToggleWord);
    assert!(inverse(&reader).is_empty(), "word emphasis off");
    assert_eq!(
        marked_after_toggle(&mut reader),
        ["▌ 1. Set `MAX_RETRIES = 3` before starting."],
        "the section stays marked without the word"
    );
    reader.apply(Command::ToggleWord);
    assert_eq!(inverse(&reader), "three", "word emphasis back");
    assert_eq!(
        (reader.pos_ms, clock.seeks(), clock.0.borrow().pause_calls),
        (5750, seeks.clone(), 0)
    );
    println!(
        "RD01 held at 5750: spoken inverts \"three\"; t marks {:?}; t again inverts \"three\"; seeks {:?}, pause calls 0, 7 sentences synthesised once",
        marked_after_toggle(&mut reader),
        clock.seeks()
    );

    hold(&mut reader, &clock, 5400);
    clock.advance(99);
    reader.tick();
    assert_eq!(
        (reader.pos_ms, reader.now().word_text.as_str()),
        (5499, "to")
    );
    reader.apply(Command::ToggleView);
    clock.advance(1);
    reader.tick();
    assert_eq!(
        (reader.pos_ms, reader.now().word_text.as_str()),
        (5500, "three")
    );
    assert_eq!(reader.now().blocks, ids(&[3]));
    reader.apply(Command::ToggleView);
    clock.advance(600);
    reader.tick();
    assert_eq!(
        (reader.pos_ms, reader.now().word_text.as_str()),
        (6100, "before")
    );
    assert!(!reader.paused());
    assert_eq!(clock.seeks(), seeks, "toggling while playing must not seek");
    assert!(reader.now().exact, "recorded word times are not estimates");
    footer(&reader);

    let doc = reader.doc.clone();
    let estimating = VirtualClock::default();
    let mut estimated = Reader::new(doc.clone(), Box::new(estimating.clone()), 30, 100);
    let mut engine = Synthetic::new(false);
    let index = estimated.begin(Rendition::new(
        PromptMode::Full,
        "recorded".into(),
        engine.describe(),
    ));
    produce(
        &doc,
        PromptMode::Full,
        &mut recorded("full.jsonl"),
        &mut engine,
        &mut |p| {
            estimated.ingest(index, p);
        },
    );
    hold(&mut estimated, &estimating, 700);
    assert!(
        !estimated.now().exact,
        "sentence-length word times are known as estimates"
    );
    let bottom = footer(&estimated);
    assert!(!bottom.contains("est."), "the footer stays fixed: {bottom}");
    println!(
        "RD02 advancing: 5499 \"to\", toggle, 5500 \"three\" block 3, toggle, 6100 \"before\"; \
         not paused; no seek. Sentence-timed engine: exact false, footer {:?}",
        status(&estimated).trim()
    );
}

fn marked_after_toggle(reader: &mut Reader) -> Vec<String> {
    reader.apply(Command::ToggleView);
    let shown = marked(reader);
    reader.apply(Command::ToggleView);
    shown
}

#[test]
fn rd03_audio_arriving_while_paused_moves_nothing() {
    let doc = Document::new("source.md", bytes("source.md"), &Markdown);
    let mut engine = WordClock::from_legacy(&string("legacy.json"), None).expect("clock");
    let mut events = Vec::new();
    produce(
        &doc,
        PromptMode::Full,
        &mut recorded("full.jsonl"),
        &mut engine,
        &mut |p| {
            events.push(p);
        },
    );
    let clock = VirtualClock::default();
    let mut reader = Reader::new(doc, Box::new(clock.clone()), 30, 100);
    let index = reader.begin(Rendition::new(
        PromptMode::Full,
        "recorded".into(),
        engine.describe(),
    ));
    let mut events = events.into_iter();
    while reader.generated_ms() < 7000 {
        reader.ingest(index, events.next().expect("more"));
    }
    clock.advance(5750);
    reader.apply(Command::TogglePause);
    let before = (reader.generated_ms(), reader.now());
    for event in events {
        reader.ingest(index, event);
    }
    reader.tick();
    let after = (reader.generated_ms(), reader.now());
    assert_eq!((before.0, after.0), (7000, 16000));
    assert_eq!(before.1, after.1);
    assert_eq!(
        (after.1.pos_ms, after.1.word_text.as_str()),
        (5750, "three")
    );
    reader.apply(Command::TogglePause);
    clock.advance(1250);
    reader.tick();
    assert_eq!((reader.pos_ms, reader.now().blocks), (7000, ids(&[4])));
    reader.apply(Command::ToggleView);
    assert_eq!(marked(&reader), ["▌ 2. Keep the original log."]);
    println!(
        "RD03 paused at 5750 with 7000 ms available, then 16000 ms: position, word and blocks unchanged ({:?}); at 7000 the original marks {:?}",
        after.1,
        marked(&reader)
    );
}

#[test]
fn rd05_long_document_travel_is_independent_of_playback() {
    let (mut reader, clock) = long();
    reader.apply(Command::ToggleView);
    clock.advance(2000);
    reader.tick();
    let seeks = clock.seeks();
    let start = top(&reader);
    let page = render::body_rows(reader.rows) - 1;
    reader.apply(Command::LineDown);
    assert_eq!(top(&reader), start + 1);
    reader.apply(Command::LineUp);
    assert_eq!(top(&reader), start);
    reader.apply(Command::PageDown);
    assert_eq!(top(&reader), start + page);
    reader.apply(Command::PageUp);
    assert_eq!(top(&reader), start);
    reader.apply(Command::PageDown);
    clock.advance(3000);
    reader.apply(Command::PageDown);
    let placed = (top(&reader), body(&reader));
    assert_eq!(placed.0, start + 2 * page);
    let heard = reader.pos_ms;
    clock.advance(4000);
    reader.tick();
    assert!(reader.pos_ms > heard, "time must keep advancing");
    assert_eq!(top(&reader), placed.0);
    let now_shown: Vec<String> = body(&reader).iter().map(|r| r.replace('▌', " ")).collect();
    let then_shown: Vec<String> = placed.1.iter().map(|r| r.replace('▌', " ")).collect();
    assert_eq!(now_shown, then_shown, "the same rows stay on screen");
    assert_eq!(clock.seeks(), seeks, "travel must not seek the player");
    assert!(
        marked(&reader).is_empty(),
        "two pages ahead, the voice is off screen"
    );
    reader.apply(Command::Follow);
    assert!(!marked(&reader).is_empty(), "one key returns to the voice");
    assert_eq!(clock.seeks(), seeks);
    println!(
        "RD05 long.md at 100x30: line +1/-1, page +{page}/-{page}, two pages ahead top {} held \
         while time went {heard} -> {} ms; player seeks {:?} (unchanged); f shows {:?}",
        placed.0,
        reader.pos_ms,
        clock.seeks(),
        marked(&reader)
    );
}

#[test]
fn rd06_each_view_keeps_its_own_place_across_toggles_and_resizes() {
    let (mut reader, clock) = long();
    clock.advance(4000);
    reader.tick();
    assert_eq!(reader.view, View::Spoken);
    reader.apply(Command::PageDown);
    let spoken = body(&reader);
    reader.apply(Command::ToggleView);
    reader.apply(Command::PageDown);
    reader.apply(Command::PageDown);
    reader.apply(Command::LineDown);
    let original = body(&reader);
    // The passage at the top: the first words of the first row with text.
    let first = |rows: &[String]| {
        let row = rows
            .iter()
            .find(|r| !r.trim().is_empty())
            .cloned()
            .unwrap_or_default();
        row.split_whitespace().take(3).collect::<Vec<_>>().join(" ")
    };
    assert_ne!(
        first(&spoken),
        first(&original),
        "the two views show different passages"
    );
    reader.apply(Command::ToggleView);
    assert_eq!(body(&reader), spoken);
    reader.apply(Command::ToggleView);
    assert_eq!(body(&reader), original);

    reader.apply(Command::Resize { rows: 16, cols: 60 });
    let small_original = body(&reader);
    assert_eq!(
        first(&small_original),
        first(&original),
        "original passage at 60x16"
    );
    reader.apply(Command::ToggleView);
    let small_spoken = body(&reader);
    assert_eq!(
        first(&small_spoken),
        first(&spoken),
        "spoken passage at 60x16"
    );
    reader.apply(Command::Resize {
        rows: 30,
        cols: 100,
    });
    assert_eq!(body(&reader), spoken, "spoken view back at 100x30");
    reader.apply(Command::ToggleView);
    assert_eq!(body(&reader), original, "original view back at 100x30");

    for view in [View::Original, View::Spoken] {
        reader.view = view;
        reader.apply(Command::Follow);
        for (rows, cols) in [(30, 100), (16, 60), (30, 100)] {
            reader.apply(Command::Resize { rows, cols });
            clock.advance(1500);
            reader.tick();
            assert!(
                !marked(&reader).is_empty(),
                "{} follow at {cols}x{rows}",
                view.name()
            );
        }
    }
    println!(
        "RD06 long.md detached: spoken top {:?}, original top {:?}; unchanged across two \
         toggles; at 60x16 tops {:?} and {:?}; identical again at 100x30; in follow the \
         active passage was on screen at all three sizes in both views",
        first(&spoken),
        first(&original),
        first(&small_spoken),
        first(&small_original)
    );
}

#[test]
fn rd07_pause_and_sentence_moves_land_on_recorded_boundaries() {
    let (mut reader, clock, calls) = full();
    hold(&mut reader, &clock, 5750);
    reader.apply(Command::TogglePause);
    clock.advance(1000);
    reader.tick();
    assert_eq!(reader.pos_ms, 5750, "pause freezes the position");
    reader.apply(Command::TogglePause);
    clock.advance(100);
    reader.tick();
    assert_eq!(reader.pos_ms, 5850, "resume continues from there");
    let mut landed = Vec::new();
    for command in [
        Command::ReplaySentence,
        Command::NextSentence,
        Command::PreviousSentence,
        Command::Restart,
    ] {
        reader.apply(command);
        landed.push(reader.pos_ms);
    }
    assert_eq!(landed, [4000, 7000, 4000, 0]);
    assert_eq!(
        reader.renditions[0].sentences.len(),
        calls,
        "nothing was synthesised again"
    );
    println!(
        "RD07 pause held 5750, resume reached 5850; replay, next, previous, start landed on {landed:?}; synthesis calls stayed {calls}"
    );
}

#[test]
fn rd08_seeking_by_key_bar_and_word_stays_inside_available_audio() {
    let (mut reader, clock, _) = full();
    hold(&mut reader, &clock, 8000);
    let mut landed = Vec::new();
    for command in [
        Command::ScrubBack,
        Command::ScrubForward,
        Command::ScrubForward,
        Command::ScrubForward,
        Command::ScrubForward,
    ] {
        reader.apply(command);
        landed.push(reader.pos_ms);
    }
    assert_eq!(landed, [3000, 8000, 13000, 16000, 16000]);
    hold(&mut reader, &clock, 2000);
    reader.apply(Command::ScrubBack);
    assert_eq!(reader.pos_ms, 0);

    let now = reader.now();
    let bar = render::bar(&reader, &now);
    let cell_ms = 16000 / bar.width as u64;
    reader.apply(Command::Click {
        row: reader.rows,
        col: bar.col + bar.width / 2 + 1,
    });
    let clicked = reader.pos_ms;
    assert!(
        clicked.abs_diff(8000) <= cell_ms,
        "{clicked} is not within {cell_ms} of 8000"
    );

    let now = reader.now();
    let lay = render::layout(&reader, View::Spoken, &now);
    let first = render::top(&reader, View::Spoken, &lay);
    let (item, tok) = lay
        .items
        .iter()
        .enumerate()
        .find_map(|(i, item)| {
            let tok = item
                .toks
                .iter()
                .find(|t| &item.bytes[t.out.clone()] == b"three")?;
            Some((i, tok.clone()))
        })
        .expect("three is on screen");
    reader.apply(Command::Click {
        row: lay.starts[item] + tok.row - first + 1,
        col: tok.cols.start + 1,
    });
    assert_eq!(
        reader.pos_ms, 5500,
        "a word click seeks to that word's start"
    );
    assert!(
        clock.seeks().iter().all(|s| *s <= 16000),
        "{:?}",
        clock.seeks()
    );
    println!(
        "RD08 keys landed {landed:?} then 0; bar is {} cells of {cell_ms} ms, a click at its \
         middle landed {clicked}; clicking \"three\" landed 5500; every seek sent: {:?}",
        bar.width,
        clock.seeks()
    );
}

#[test]
fn rd09_frames_keep_every_word_and_one_bar_at_both_sizes() {
    let (mut reader, clock, _) = full();
    hold(&mut reader, &clock, 5750);
    reader.apply(Command::ToggleView);
    let source = string("source.md");
    for (rows, cols) in [(30, 100), (16, 60)] {
        reader.apply(Command::Resize { rows, cols });
        reader.apply(Command::Top);
        let text = body(&reader);
        let shown: Vec<&str> = text.iter().flat_map(|r| r.split_whitespace()).collect();
        for word in source.split_whitespace() {
            assert!(shown.contains(&word), "{word} missing at {cols}x{rows}");
        }
        assert!(text.iter().all(|r| r.chars().count() <= cols));
        let line = footer(&reader);
        assert_eq!(line.matches('●').count(), 1, "one scrub bar: {line}");
        assert!(line.contains("00:05 / 00:16"), "{line}");
        let place = top(&reader);
        reader.apply(Command::Help);
        assert!(body(&reader).join("\n").contains("pause or resume"));
        reader.apply(Command::Help);
        assert_eq!(top(&reader), place);
        assert_eq!(body(&reader), text, "help left the place unchanged");
        println!(
            "RD09 {cols}x{rows}\n{}\n{}\n{line}",
            text.join("\n"),
            info(&reader)
        );
    }
}

#[test]
fn sv01_sv02_save_reopen_and_a_second_rendition() {
    let (mut reader, clock, _) = full();
    hold(&mut reader, &clock, 5750);
    let dir = scratch("sv01");
    let mut session = DirStore { dir: dir.clone() };
    session.save(&store::snapshot(&reader)).expect("save");
    let first = reader.renditions[0].clone();
    drop(reader);

    // Reopen. No transformer or engine exists in this scope at all.
    let saved = DirStore { dir: dir.clone() }.load().expect("reopen");
    assert_eq!(saved.doc.bytes, bytes("source.md"));
    assert_eq!(saved.renditions, vec![first.clone()]);
    assert_eq!(saved.renditions[0].mode, PromptMode::Full);
    assert_eq!(saved.positions, [5750]);
    assert_eq!(
        fs::read(dir.join("audio-1.wav")).expect("audio"),
        bytes("legacy.wav")
    );
    let clock = VirtualClock::default();
    let mut reader = store::reopen(saved, Box::new(clock.clone()), 30, 100);
    assert_eq!((reader.pos_ms, reader.paused()), (5750, true));
    assert_eq!(inverse(&reader), "three");
    reader.apply(Command::ToggleView);
    assert_eq!(
        marked(&reader),
        ["▌ 1. Set `MAX_RETRIES = 3` before starting."]
    );
    println!(
        "SV01 reopened from {}: original {} bytes equal, script/refs/timing equal, \
         audio-1.wav byte-identical to legacy.wav ({} bytes), mode full, position 5750, \
         original marks {:?}",
        dir.display(),
        reader.doc.bytes.len(),
        bytes("legacy.wav").len(),
        marked(&reader)
    );

    let doc = reader.doc.clone();
    let mut model = recorded("summary.jsonl");
    let mut engine = Synthetic::new(false);
    let index = reader.begin(Rendition::new(
        PromptMode::Summary,
        model.describe(),
        engine.describe(),
    ));
    produce(
        &doc,
        PromptMode::Summary,
        &mut model,
        &mut engine,
        &mut |p| {
            reader.ingest(index, p);
        },
    );
    hold(&mut reader, &clock, 400);
    session.save(&store::snapshot(&reader)).expect("save both");
    let both = DirStore { dir: dir.clone() }.load().expect("reopen both");
    assert_eq!(both.renditions.len(), 2);
    assert_eq!(
        both.renditions[0], first,
        "the first rendition is untouched"
    );
    assert_eq!(both.positions, [5750, 400]);
    assert_eq!(both.renditions[1].mode, PromptMode::Summary);
    assert_eq!(both.renditions[1].sentences[0].refs, ids(&[3, 4]));
    let clock = VirtualClock::default();
    let mut again = store::reopen(both, Box::new(clock), 30, 100);
    assert_eq!((again.active, again.pos_ms), (1, 400));
    again.apply(Command::NextRendition);
    assert_eq!(
        (again.active, again.pos_ms, again.now().word_text.as_str()),
        (0, 5750, "three")
    );
    println!(
        "SV02 two renditions reopened: first equal to before with position 5750, summary refs [3, 4] at 400; switching back lands on \"three\""
    );
    drop(fs::remove_dir_all(dir));
}

#[test]
fn sv03_legacy_pair_replays_without_an_original() {
    let saved = store::import_legacy("legacy.json", &string("legacy.json"), &bytes("legacy.wav"))
        .expect("legacy");
    assert!(!saved.doc.available);
    let clock = VirtualClock::default();
    let mut reader = store::reopen(saved, Box::new(clock.clone()), 30, 100);
    reader.apply(Command::TogglePause);
    hold(&mut reader, &clock, 5750);
    assert_eq!(inverse(&reader), "three");
    assert!(
        !reader.now().exact,
        "kept word times are kks-play estimates"
    );
    footer(&reader);
    reader.apply(Command::NextSentence);
    assert_eq!(reader.pos_ms, 7000);
    reader.apply(Command::ToggleView);
    let shown = body(&reader).join(" ");
    assert!(shown.contains("Original unavailable"), "{shown}");
    assert!(marked(&reader).is_empty());

    let missing = Proc::new(EXE)
        .arg("legacy")
        .arg(fix("legacy.json"))
        .args(["--audio", "/nonexistent/legacy.wav"])
        .output()
        .expect("run");
    let said = String::from_utf8_lossy(&missing.stderr).into_owned();
    assert_eq!(missing.status.code(), Some(2));
    assert!(
        said.contains("is needed to replay") && said.contains("Nothing was changed"),
        "{said}"
    );

    let (full_reader, _, _) = full();
    let dir = scratch("sv03");
    DirStore { dir: dir.clone() }
        .save(&store::snapshot(&full_reader))
        .expect("save");
    let index = fs::read(dir.join("session.json")).expect("index");
    fs::remove_file(dir.join("audio-1.wav")).expect("remove");
    let error = DirStore { dir: dir.clone() }
        .load()
        .expect_err("missing audio");
    assert!(
        error.to_string().contains("audio-1.wav is missing"),
        "{error}"
    );
    assert_eq!(
        fs::read(dir.join("session.json")).expect("index"),
        index,
        "session untouched"
    );
    println!(
        "SV03 legacy pair: \"three\" at 5750 (marked est.), next sentence seeks to 7000, \
         original view says {:?}; missing legacy audio: exit 2, {:?}; saved session with its \
         audio removed: {:?}, session.json unchanged",
        shown.trim(),
        said.trim(),
        error.to_string()
    );
    drop(fs::remove_dir_all(dir));
}

#[test]
fn api01_api02_headless_caller_and_swapped_parts() {
    // Load and segment.
    let mut source = FileSource(fix("source.md"));
    let doc = Document::new(&source.origin(), source.read().expect("read"), &Markdown);
    // Transform with a recorded reply and follow a clock.
    let clock = VirtualClock::default();
    let mut reader = Reader::new(doc.clone(), Box::new(clock.clone()), 30, 100);
    let mut engine = WordClock::from_legacy(&string("legacy.json"), None).expect("clock");
    let mut model = recorded("full.jsonl");
    let index = reader.begin(Rendition::new(
        PromptMode::Full,
        model.describe(),
        engine.describe(),
    ));
    produce(&doc, PromptMode::Full, &mut model, &mut engine, &mut |p| {
        reader.ingest(index, p)
    });
    hold(&mut reader, &clock, 5750);
    let followed = render::describe(&reader);
    // Save and reopen, in memory.
    let mut memory = MemoryStore::default();
    memory.save(&store::snapshot(&reader)).expect("save");
    let reopened = store::reopen(
        memory.load().expect("load"),
        Box::new(VirtualClock::default()),
        30,
        100,
    );
    assert_eq!(reopened.now().word_text, "three");
    assert_eq!(reopened.now().blocks, ids(&[3]));
    println!("API01 no terminal, no model: {followed}");

    // A second source, transformation and clock through the same reader and renderer.
    let mut second = MemorySource {
        origin: "memory".into(),
        bytes: b"# Other\n\nA second source. It is read directly.\n".to_vec(),
    };
    let other = Document::new(&second.origin(), second.read().expect("read"), &Markdown);
    let mut wall = Reader::new(other.clone(), Box::new(WallClock::new()), 16, 60);
    let mut synthetic = Synthetic::new(true);
    let index = wall.begin(Rendition::new(
        PromptMode::Direct,
        Direct.describe(),
        synthetic.describe(),
    ));
    produce(
        &other,
        PromptMode::Direct,
        &mut Direct,
        &mut synthetic,
        &mut |p| wall.ingest(index, p),
    );
    wall.tick();
    let frame = body(&wall).join("\n");
    assert!(frame.contains("A second source."), "{frame}");
    assert!(info(&wall).contains("simulated playback"));
    assert_eq!(wall.renditions[0].sentences[1].source, Some(9..25));
    println!(
        "API02 same Reader and render::frame with MemorySource + Direct + Synthetic(word \
         times) + WallClock: {}",
        render::describe(&wall)
    );
}

#[test]
fn api03_library_works_from_threads_without_forking() {
    let results: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..3)
            .map(|_| {
                scope.spawn(|| {
                    let (mut reader, clock, _) = full();
                    hold(&mut reader, &clock, 5750);
                    reader.apply(Command::ToggleView);
                    marked(&reader).join("|")
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|w| w.join().expect("thread"))
            .collect()
    });
    assert!(
        results
            .iter()
            .all(|r| r == "▌ 1. Set `MAX_RETRIES = 3` before starting.")
    );
    println!("API03 three host threads each built, drove and rendered a reader: {results:?}");
}
