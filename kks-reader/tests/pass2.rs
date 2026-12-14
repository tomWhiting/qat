//! Second pass, SP07 only: the audio the player receives is decoded and
//! compared sample for sample with what synthesis produced, through the
//! adapters the reader runs: `native::Kokoro` (one koko run per sentence,
//! float WAV and word-time TSV) and `native::Queue` (mpv driven over its
//! standard input, one 16-bit WAV per sentence). The stand-ins are in
//! `tests/stubs2`. They are local programs, not koko or mpv.

use std::fs;
use std::io::Write as _;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command as Proc, Stdio};
use std::time::{Duration, Instant};

use kks_reader::adapters::ClaudeCommand;
use kks_reader::document::{Document, Markdown};
use kks_reader::json::Json;
use kks_reader::native::{Kokoro, Queue};
use kks_reader::reader::Reader;
use kks_reader::rendition::{PromptMode, Rendition};
use kks_reader::speech::SpeechEngine;
use kks_reader::transform::{Model, Transformer, produce};

/// Whitespace words in the six tagged sentences of full.jsonl, counted
/// from the fixture outside the reader and checked against what koko heard.
const WORDS: usize = 34;
const PER_WORD: usize = 6000;
const FRAMES: usize = WORDS * PER_WORD;
const DEADLINE: Duration = Duration::from_secs(5);

fn fix(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("acceptance")
        .join(name)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kks-pass2-{}-{name}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).expect("scratch");
    for stub in ["claude", "koko", "mpv"] {
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/stubs2")
                .join(stub),
            dir.join(stub),
        )
        .expect("stub");
    }
    fs::copy(fix("full.jsonl"), dir.join("reply.jsonl")).expect("reply");
    dir
}

/// The samples the synthesis stand-in emits, as the reader keeps them:
/// little-endian 16-bit.
fn known_pcm() -> Vec<u8> {
    (0..FRAMES)
        .flat_map(|i| ((((i * 31 + 7) % 65535) as i32 - 32767) as i16).to_le_bytes())
        .collect()
}

fn decoded(dir: &Path) -> Option<Json> {
    Json::parse(&fs::read_to_string(dir.join("mpv-decoded.json")).ok()?).ok()
}

/// The oracle: what the player decoded must be exactly the known audio.
fn player_decoded_known_audio(dir: &Path) -> Result<String, String> {
    let report = decoded(dir).ok_or("the player reported nothing")?;
    if let Some(error) = report.get("error").and_then(Json::str) {
        return Err(format!("the player refused the stream: {error}"));
    }
    let field = |name: &str| report.get(name).and_then(Json::u64).unwrap_or(u64::MAX);
    if (field("rate"), field("channels"), field("bits")) != (24000, 1, 16) {
        return Err(format!(
            "format {}/{}/{}",
            field("rate"),
            field("channels"),
            field("bits")
        ));
    }
    if field("frames") != FRAMES as u64 {
        return Err(format!(
            "decoded {} frames, expected {FRAMES}",
            field("frames")
        ));
    }
    let captured = fs::read(dir.join("mpv-captured.pcm")).map_err(|e| e.to_string())?;
    let known = known_pcm();
    if captured.len() != known.len() {
        return Err(format!(
            "captured {} bytes, expected {}",
            captured.len(),
            known.len()
        ));
    }
    if let Some(at) = captured.iter().zip(&known).position(|(a, b)| a != b) {
        return Err(format!("sample differs at frame {}", at / 2));
    }
    Ok(format!(
        "rate 24000, mono, 16-bit, {FRAMES} frames in {} files, {} bytes equal to the known \
         samples",
        field("files"),
        captured.len()
    ))
}

/// Run rewrite, synthesis and player stand-ins through the reader's own
/// adapters.
fn run(dir: &Path) -> Reader {
    let at = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let doc = Document::new(
        "source.md",
        fs::read(fix("source.md")).expect("source"),
        &Markdown,
    );
    let mut model = Model(ClaudeCommand::new(&at("claude")));
    let mut engine = Kokoro::new(&at("koko"), dir.join("kokoro"), "af_test.7", "1.1");
    let player = Queue::new(&at("mpv"), Vec::new());
    let mut reader = Reader::new(doc.clone(), Box::new(player), 30, 100);
    let index = reader.begin(Rendition::new(
        PromptMode::Full,
        model.describe(),
        engine.describe(),
    ));
    produce(&doc, PromptMode::Full, &mut model, &mut engine, &mut |p| {
        reader.ingest(index, p);
    });
    reader
}

/// Keep the reader turning until the player has taken `bytes`, or the
/// reader has failed, or the deadline passes.
fn settle(reader: &mut Reader, dir: &Path, bytes: u64) {
    let end = Instant::now() + DEADLINE;
    while Instant::now() < end {
        reader.tick();
        let got = decoded(dir).and_then(|d| d.get("bytes").and_then(Json::u64));
        if got == Some(bytes) || reader.failure.is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whitespace words in the sentences koko was asked to speak.
fn heard_words(dir: &Path) -> usize {
    fs::read_to_string(dir.join("koko-sentences"))
        .unwrap_or_default()
        .split_whitespace()
        .count()
}

#[test]
fn pass2_sp07_player_decodes_exactly_the_synthesised_samples() {
    let dir = scratch("good");
    let mut reader = run(&dir);
    settle(&mut reader, &dir, (FRAMES * 2) as u64);
    let verdict = player_decoded_known_audio(&dir);
    reader.close();
    println!(
        "PASS2 SP07 good stream: {verdict:?}; reader failure {:?}",
        reader.failure
    );
    assert_eq!(heard_words(&dir), WORDS, "koko was given {WORDS} words");
    assert_eq!(
        reader.renditions[0].pcm,
        known_pcm(),
        "the session keeps the same samples"
    );
    verdict.expect("the player must decode the known audio");
    assert_eq!(reader.failure, None);
    // Word times are koko's own rows, 250 ms each, not a share of the
    // sentence length.
    let first = reader.renditions[0]
        .sentences
        .iter()
        .find_map(|s| s.timing.as_ref())
        .expect("timed sentence");
    assert!(first.exact_words, "word times come from koko's TSV");
    let spans: Vec<(u64, u64)> = first
        .words
        .iter()
        .map(|w| (w.start_ms - first.start_ms, w.end_ms - first.start_ms))
        .collect();
    assert!(
        spans
            .iter()
            .all(|&(s, e)| e - s == 250 && s % 250 == 0 && e <= first.end_ms - first.start_ms),
        "{spans:?}"
    );
    drop(fs::remove_dir_all(dir));
}

#[test]
fn pass2_sp07_equal_length_bad_header_is_rejected_at_synthesis() {
    let dir = scratch("bad-header");
    fs::write(dir.join("koko-mode"), "bad-header").expect("mode");
    let mut reader = run(&dir);
    settle(&mut reader, &dir, 0);
    reader.close();
    let failure = reader.failure.clone();
    println!("PASS2 SP07 bad header from synthesis: {failure:?}");
    let (stage, reason) = failure.expect("a bad header must fail");
    assert_eq!(stage, "synthesis");
    assert!(reason.contains("mono 32-bit float WAV"), "{reason}");
    assert!(
        reader.renditions[0].pcm.is_empty(),
        "no audio may be kept from a bad stream"
    );
    assert!(
        !dir.join("mpv-captured.pcm").exists(),
        "the player was given nothing"
    );
    assert!(player_decoded_known_audio(&dir).is_err());
    drop(fs::remove_dir_all(dir));
}

#[test]
fn pass2_sp07_equal_length_bad_payload_is_rejected_by_the_oracle() {
    let dir = scratch("bad-payload");
    fs::write(dir.join("koko-mode"), "bad-payload").expect("mode");
    let started = Instant::now();
    let mut reader = run(&dir);
    settle(&mut reader, &dir, (FRAMES * 2) as u64);
    let verdict = player_decoded_known_audio(&dir);
    reader.close();
    let captured = fs::read(dir.join("mpv-captured.pcm"))
        .map(|b| b.len())
        .unwrap_or(0);
    println!(
        "PASS2 SP07 bad payload, {captured} bytes captured in {:?}: {verdict:?}",
        started.elapsed()
    );
    assert_eq!(reader.failure, None, "a valid format is not refused");
    assert_eq!(
        captured,
        FRAMES * 2,
        "the damaged stream has the same length"
    );
    assert_eq!(verdict, Err("sample differs at frame 0".into()));
    assert!(started.elapsed() < 2 * DEADLINE, "bounded");
    drop(fs::remove_dir_all(dir));
}

#[test]
fn pass2_sp07_decoding_player_refuses_an_equal_length_bad_header() {
    let dir = scratch("player-header");
    // A 16-bit WAV of the reader's own shape, then its rate zeroed: same
    // length, same magic, an impossible format.
    let pcm = known_pcm()[..3200].to_vec();
    let mut header = Vec::new();
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt ");
    header.extend_from_slice(&16_u32.to_le_bytes());
    header.extend_from_slice(&[1, 0, 1, 0]);
    header.extend_from_slice(&0_u32.to_le_bytes());
    header.extend_from_slice(&48000_u32.to_le_bytes());
    header.extend_from_slice(&[2, 0, 16, 0]);
    header.extend_from_slice(b"data");
    header.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    assert_eq!(header.len(), 44);
    let file = dir.join("0.wav");
    fs::write(&file, [header, pcm].concat()).expect("wav");

    let (mut ours, theirs) = UnixStream::pair().expect("pair");
    let mut player = Proc::new(dir.join("mpv"))
        .args(["--no-config", "--idle=yes", "--pause=yes"])
        .arg("--input-ipc-client=fd://0")
        .stdin(Stdio::from(OwnedFd::from(theirs)))
        .stdout(Stdio::null())
        .spawn()
        .expect("player");
    let line = format!(
        "{{\"command\":[\"loadfile\",\"{}\",\"replace\"],\"request_id\":1}}\n",
        file.display()
    );
    ours.write_all(line.as_bytes()).expect("command");
    let end = Instant::now() + DEADLINE;
    let status = loop {
        if let Some(status) = player.try_wait().expect("poll") {
            break Some(status);
        }
        if Instant::now() > end {
            drop(player.kill());
            drop(player.wait());
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let verdict = player_decoded_known_audio(&dir);
    println!(
        "PASS2 SP07 player given a zero sample rate in a 44-byte header: status {status:?}, \
         {verdict:?}"
    );
    let status = status.expect("the player must leave within the deadline");
    assert_eq!(status.code(), Some(2));
    assert!(verdict.is_err_and(|e| e.contains("refused the stream")));
    assert!(
        !dir.join("mpv-captured.pcm").exists(),
        "nothing decoded from a refused file"
    );
    drop(fs::remove_dir_all(dir));
}
