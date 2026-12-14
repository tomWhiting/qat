//! The live audio queue on a long answer, through the reader and the real
//! mpv with no audio device (`--ao=null`). Audio is a generated tone, fed a
//! sentence at a time as synthesis would. Every wait has a real deadline,
//! and the position asserted is always the one mpv reported.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command as Process;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use kks_reader::document::{Document, Markdown};
use kks_reader::native::Queue;
use kks_reader::reader::{Command, Reader};
use kks_reader::rendition::{PromptMode, Rendition, State, Word};
use kks_reader::speech::{Spoken, WavFormat};
use kks_reader::transform::{Outcome, Produced, ScriptLine};

/// Longest wait for playback to get somewhere it should reach in under a
/// second of audio.
const DEADLINE: Duration = Duration::from_secs(8);
/// Kokoro's sample rate.
const RATE: u32 = 24_000;
/// Where the reported session stopped: 4:51.
const REPORTED_MS: u64 = 291_000;
/// At this rate a 500 Hz tone repeats every 96 bytes, and mpv 0.42 left to
/// guess takes the file for an MPEG transport stream and will not play it.
const LOOKALIKE_HZ: f64 = 500.0;

/// One reader at a time: each owns an mpv and counts private directories.
static ONE: Mutex<()> = Mutex::new(());

/// A 16-bit mono tone, loud enough that nothing treats it as silence.
fn tone(ms: u64, hz: f64) -> Vec<u8> {
    let frames = ms * u64::from(RATE) / 1000;
    let mut pcm = Vec::with_capacity(frames as usize * 2);
    for n in 0..frames {
        let t = n as f64 / f64::from(RATE);
        let sample = (f64::sin(t * hz * std::f64::consts::TAU) * 12_000.0) as i16;
        pcm.extend_from_slice(&sample.to_le_bytes());
    }
    pcm
}

fn private_dirs() -> Vec<PathBuf> {
    let prefix = format!("kks-reader-{}-", std::process::id());
    let mut found: Vec<PathBuf> = fs::read_dir(std::env::temp_dir())
        .expect("temporary directory")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

fn alive(pid: u32) -> bool {
    Process::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

struct Rig {
    _one: MutexGuard<'static, ()>,
    reader: Reader,
    scratch: PathBuf,
    index: usize,
    said: usize,
    before: Vec<PathBuf>,
}

impl Rig {
    /// A reader whose player is the real mpv behind a wrapper that only
    /// records the process ID and then becomes mpv.
    fn new(name: &str) -> Self {
        let one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let scratch =
            std::env::temp_dir().join(format!("kks-longplay-{}-{name}", std::process::id()));
        drop(fs::remove_dir_all(&scratch));
        fs::create_dir_all(&scratch).expect("scratch");
        let player = scratch.join("player");
        fs::write(
            &player,
            "#!/bin/sh\necho $$ >> \"$(dirname \"$0\")/pids\"\nexec mpv \"$@\"\n",
        )
        .expect("player wrapper");
        fs::set_permissions(&player, fs::Permissions::from_mode(0o755)).expect("chmod");
        let before = private_dirs();
        let queue = Queue::new(&player.display().to_string(), vec!["--ao=null".into()]);
        let doc = Document::new("longplay", b"A long answer.\n".to_vec(), &Markdown);
        let mut reader = Reader::new(doc, Box::new(queue), 24, 80);
        let index = reader.begin(Rendition::new(
            PromptMode::Untagged,
            "local".into(),
            "tone".into(),
        ));
        Self {
            _one: one,
            reader,
            scratch,
            index,
            said: 0,
            before,
        }
    }

    /// One sentence arrives as production delivers it: text, then audio
    /// with its word times.
    fn say(&mut self, ms: u64) {
        self.say_at(ms, 220.0 + (self.said % 12) as f64 * 40.0);
    }

    fn say_at(&mut self, ms: u64, hz: f64) {
        let text = format!("Sentence {} here.", self.said);
        let end = text.len();
        self.reader.ingest(
            self.index,
            Produced::Pending(ScriptLine {
                text,
                refs: Vec::new(),
                flags: Vec::new(),
                source: None,
            }),
        );
        self.reader.ingest(
            self.index,
            Produced::Spoken(
                self.said,
                Spoken {
                    duration_ms: ms,
                    words: Some(vec![
                        Word {
                            range: 0..8,
                            start_ms: 0,
                            end_ms: ms / 2,
                        },
                        Word {
                            range: 9..end,
                            start_ms: ms / 2,
                            end_ms: ms,
                        },
                    ]),
                    format: Some(WavFormat {
                        channels: 1,
                        rate: RATE,
                        bits: 16,
                    }),
                    audio: tone(ms, hz),
                },
            ),
        );
        self.said += 1;
        assert_eq!(self.reader.failure, None, "after sentence {}", self.said);
    }

    fn pos(&mut self) -> u64 {
        self.reader.tick();
        assert_eq!(self.reader.failure, None, "the player was lost");
        self.reader.pos_ms
    }

    /// Read the player, as the host does at each deadline, until `done`.
    /// Panics with `what` and the last position once the deadline passes.
    fn until(&mut self, what: &str, done: impl Fn(u64) -> bool) -> u64 {
        let deadline = Instant::now() + DEADLINE;
        loop {
            let pos = self.pos();
            if done(pos) {
                return pos;
            }
            assert!(
                Instant::now() < deadline,
                "{what}: still at {pos} ms of {} ms after {DEADLINE:?}",
                self.reader.generated_ms()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn pids(&self) -> Vec<u32> {
        fs::read_to_string(self.scratch.join("pids"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.trim().parse().ok())
            .collect()
    }

    /// Close as the host does on the way out, and check independently that
    /// the player process and its private audio are gone.
    fn close(mut self) {
        let pids = self.pids();
        assert_eq!(pids.len(), 1, "one player was started");
        assert!(alive(pids[0]), "the player ran until it was closed");
        assert_eq!(
            private_dirs().len(),
            self.before.len() + 1,
            "one private audio directory while open"
        );
        let started = Instant::now();
        self.reader.close();
        let took = started.elapsed();
        assert!(took < Duration::from_secs(2), "closing took {took:?}");
        assert!(!alive(pids[0]), "mpv {} outlived the reader", pids[0]);
        assert_eq!(private_dirs(), self.before, "private audio was left behind");
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        // A failed case leaves no wrapper behind either.
        drop(fs::remove_dir_all(&self.scratch));
    }
}

/// The start of each sentence on the rendition's clock.
fn starts(reader: &Reader) -> Vec<u64> {
    reader.renditions[reader.active]
        .sentences
        .iter()
        .filter_map(|s| s.timing.as_ref().map(|t| t.start_ms))
        .collect()
}

/// Short sentences where boundaries are crossed by playing, so a crossing
/// costs about a second. Elsewhere they run from two to six seconds.
fn length(at: u64, n: u64) -> u64 {
    let crossed = [
        0..3000,
        148_000..152_000,
        284_000..298_000,
        448_000..452_000,
    ];
    if crossed.iter().any(|window| window.contains(&at)) || at >= 597_000 {
        1200
    } else {
        2000 + (n * 700) % 4300
    }
}

/// Use the bar for distance, then five-second and sentence keys for precision.
/// A ten-minute jump by keys alone would time 120 file opens against the
/// same deadline. Keep the whole gesture bounded even on a busy machine.
fn go_to(rig: &mut Rig, want: usize) {
    let starts = starts(&rig.reader);
    let deadline = Instant::now() + DEADLINE;
    let target = starts[want];
    let pos = rig.reader.pos_ms;
    if pos.abs_diff(target) > 45_000 {
        let bar = kks_reader::render::bar(&rig.reader, &rig.reader.now());
        let near = if pos < target {
            target - 22_000
        } else {
            target + 22_000
        };
        let cell = near * bar.span as u64 / rig.reader.generated_ms();
        rig.reader.apply(Command::Click {
            row: rig.reader.rows,
            col: bar.col + cell as usize + 1,
        });
        assert_eq!(rig.reader.failure, None, "click toward sentence {want}");
        assert!(rig.reader.pos_ms.abs_diff(near) <= rig.reader.generated_ms() / bar.span as u64);
    }
    loop {
        let here = rig.reader.now().sentence.unwrap_or(0);
        if here == want {
            rig.reader.apply(Command::ReplaySentence);
            assert_eq!(rig.reader.failure, None, "replaying sentence {want}");
            assert!(
                rig.reader.pos_ms.abs_diff(target) < 300,
                "missed the sentence start"
            );
            assert!(Instant::now() < deadline, "slow seek to sentence {want}");
            return;
        }
        let pos = rig.reader.pos_ms;
        let command = if starts[want] > pos + 15_000 {
            Command::ScrubForward
        } else if pos > starts[want] + 15_000 {
            Command::ScrubBack
        } else if here < want {
            Command::NextSentence
        } else {
            Command::PreviousSentence
        };
        rig.reader.apply(command);
        assert_eq!(rig.reader.failure, None, "seeking to sentence {want}");
        assert!(Instant::now() < deadline, "could not reach sentence {want}");
    }
}

/// Play from the start of sentence `from` into sentence `to` with no key
/// in between. The position never goes back, no sentence is passed over,
/// and it moves on inside `to`: the next file is playing, not just current.
fn play_through(rig: &mut Rig, from: usize, to: usize) -> Duration {
    let starts = starts(&rig.reader);
    go_to(rig, from);
    let began = Instant::now();
    let deadline = began + DEADLINE + Duration::from_millis(starts[to] - starts[from]);
    let (mut last, mut heard) = (rig.pos(), from);
    while last < starts[to] + 300 {
        let pos = rig.pos();
        assert!(pos >= last, "position went back from {last} to {pos}");
        last = pos;
        let now = rig.reader.now().sentence.expect("a sentence is heard");
        assert!(
            now == heard || now == heard + 1,
            "went from sentence {heard} to {now} at {pos} ms"
        );
        heard = now;
        assert!(
            rig.reader.next_deadline_ms().is_some(),
            "the host would block"
        );
        assert!(
            Instant::now() < deadline,
            "stalled at {pos} ms before {} ms",
            starts[to] + 300
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(heard, to);
    began.elapsed()
}

#[test]
fn playback_runs_on_across_sentence_files_well_past_the_reported_stop() {
    let mut rig = Rig::new("long");
    // A little over ten minutes, a sentence to a file as synthesis makes it.
    while rig.reader.generated_ms() < 603_000 {
        let at = rig.reader.generated_ms();
        rig.say(length(at, rig.said as u64));
    }
    let total = rig.reader.generated_ms();
    let starts = starts(&rig.reader);
    let sentence = |ms: u64| starts.partition_point(|&s| s <= ms) - 1;
    assert!(starts.len() > 120, "{} sentences", starts.len());
    // It has been playing since the first sentence arrived.
    assert!(rig.pos() < 30_000, "started at {}", rig.reader.pos_ms);

    // From the very start, across the first boundaries.
    play_through(&mut rig, 0, 2);
    // Straight through 4:51: five seconds of audio and four boundaries,
    // none of them helped by a seek.
    let (from, to) = (sentence(288_500), sentence(293_500));
    assert!(starts[from] < REPORTED_MS && REPORTED_MS < starts[to]);
    assert!(to - from >= 4, "boundaries around 4:51");
    let took = play_through(&mut rig, from, to);
    let media = Duration::from_millis(starts[to] + 300 - starts[from]);
    // Audio that plays is heard at about its own pace. A position that
    // leapt to the end, or crawled, would not be playback.
    assert!(
        took + Duration::from_millis(1500) > media && took < media + Duration::from_secs(3),
        "{media:?} of audio took {took:?}"
    );
    // Earlier and later boundaries, reached by seeking over long sentences.
    for ms in [150_000, 450_000, 294_000, 599_000] {
        let from = sentence(ms);
        play_through(&mut rig, from, from + 1);
    }
    // Back across the whole timeline and forward again.
    go_to(&mut rig, 1);
    go_to(&mut rig, sentence(REPORTED_MS));
    assert!(rig.pos() >= starts[sentence(REPORTED_MS)]);

    // The true end, where it waits, and speech arriving after ten minutes.
    go_to(&mut rig, starts.len() - 1);
    assert_eq!(rig.until("reaching the end", |pos| pos >= total), total);
    assert_eq!(
        rig.reader.next_deadline_ms(),
        None,
        "nothing left to wait on"
    );
    std::thread::sleep(Duration::from_millis(600));
    rig.say(1200);
    let late = rig.until("speech after ten minutes", |pos| pos >= total + 300);
    assert!(late < total + 1200, "read {late} inside the late sentence");
    assert_eq!(
        rig.until("its end", |pos| pos >= total + 1200),
        total + 1200
    );
    rig.close();
}

#[test]
fn speech_that_arrives_after_the_end_is_played_without_a_key() {
    let mut rig = Rig::new("gap");
    rig.say(600);
    rig.say(600);
    let first_end = rig.reader.generated_ms();
    assert_eq!(first_end, 1200);
    assert_eq!(
        rig.until("playing what exists", |pos| pos >= first_end),
        1200
    );
    // The host now blocks: nothing is moving until production says more.
    assert_eq!(rig.reader.next_deadline_ms(), None);
    assert!(!rig.reader.paused());
    for gap in [50_u64, 400, 1500] {
        let end = rig.reader.generated_ms();
        std::thread::sleep(Duration::from_millis(gap));
        assert_eq!(rig.pos(), end, "waits at the end through a {gap} ms gap");
        rig.say(700);
        // Only the reads the host makes after hearing from production.
        assert!(
            rig.reader.next_deadline_ms().is_some() || rig.pos() > end,
            "the host would block for ever after a {gap} ms gap"
        );
        let heard = rig.until("playing late speech", |pos| pos >= end + 700);
        assert_eq!(heard, end + 700);
        let said = rig.said;
        assert_eq!(rig.reader.now().sentence, Some(said - 1));
    }
    // A gap the host sleeps through entirely: no read between the end of
    // one sentence and the arrival of the next.
    let end = rig.reader.generated_ms();
    std::thread::sleep(Duration::from_millis(900));
    rig.say(500);
    rig.say(500);
    assert_eq!(
        rig.until("after an unwatched gap", |pos| pos >= end + 1000),
        end + 1000
    );
    rig.reader.ingest(
        rig.index,
        Produced::Done(Outcome {
            complete: true,
            flags: Vec::new(),
        }),
    );
    assert_eq!(rig.reader.renditions[rig.index].state, State::Complete);
    rig.close();
}

#[test]
fn a_pause_holds_through_late_speech_and_quit_releases_the_player() {
    let mut rig = Rig::new("pause");
    rig.say(800);
    rig.until("starting", |pos| pos >= 200);
    rig.reader.apply(Command::TogglePause);
    assert!(rig.reader.paused());
    let held = rig.pos();
    rig.say(800);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.pos(), held, "a pause holds while speech arrives");
    rig.reader.apply(Command::TogglePause);
    rig.until("resuming into late speech", |pos| pos >= 1200);

    // Paused exactly at the end of what exists, then more arrives.
    assert_eq!(rig.until("the end", |pos| pos >= 1600), 1600);
    rig.reader.apply(Command::TogglePause);
    rig.say(800);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.pos(), 1600, "paused at the end, it stays there");
    assert_eq!(
        rig.reader.next_deadline_ms(),
        None,
        "paused: nothing to wait for"
    );
    rig.reader.apply(Command::TogglePause);
    rig.until("resuming from the end", |pos| pos >= 2000);
    // Quit while paused, mid-sentence, with more audio queued.
    rig.say(800);
    rig.reader.apply(Command::TogglePause);
    rig.close();
}

#[test]
fn quit_while_waiting_for_speech_releases_the_player() {
    let mut rig = Rig::new("waiting");
    rig.say(400);
    assert_eq!(rig.until("the end", |pos| pos >= 400), 400);
    assert_eq!(rig.reader.next_deadline_ms(), None);
    rig.close();
}

#[test]
fn a_sentence_whose_samples_resemble_another_format_is_played_as_audio() {
    let mut rig = Rig::new("lookalike");
    rig.say_at(600, 220.0);
    assert_eq!(rig.until("the first sentence", |pos| pos >= 600), 600);
    // It arrives while the player waits at the end, as late speech does.
    rig.say_at(1500, LOOKALIKE_HZ);
    let inside = rig.until("the lookalike sentence", |pos| pos > 700);
    assert!(inside < 2100, "read {inside} inside the second sentence");
    assert_eq!(rig.reader.now().sentence, Some(1));
    assert_eq!(rig.until("its end", |pos| pos >= 2100), 2100);
    rig.say_at(600, 260.0);
    assert_eq!(rig.until("speech after it", |pos| pos >= 2700), 2700);
    // Between two others with no wait, it is heard and not passed over.
    rig.say_at(1500, LOOKALIKE_HZ);
    rig.say_at(600, 300.0);
    let inside = rig.until("the second lookalike", |pos| pos > 2800);
    assert!(inside < 4200, "read {inside}: the sentence was passed over");
    assert_eq!(rig.reader.now().sentence, Some(3));
    assert_eq!(rig.until("the end", |pos| pos >= 4800), 4800);
    rig.close();
}

#[test]
fn a_queued_file_the_player_cannot_open_is_reported_and_not_waited_on() {
    let mut rig = Rig::new("unplayable");
    rig.reader.apply(Command::TogglePause);
    rig.say(500);
    rig.say(500);
    let dirs: Vec<PathBuf> = private_dirs()
        .into_iter()
        .filter(|dir| !rig.before.contains(dir))
        .collect();
    assert_eq!(dirs.len(), 1, "the queue's private directory");
    fs::remove_file(dirs[0].join("1.wav")).expect("the second sentence file");
    rig.reader.apply(Command::TogglePause);
    // Playback cannot pass 500 ms. The reader must say why within the
    // deadline, where it used to show a playing icon for ever.
    let deadline = Instant::now() + DEADLINE;
    while rig.reader.failure.is_none() {
        rig.reader.tick();
        assert!(
            Instant::now() < deadline,
            "silent stall at {} of {} ms: playing={} next wake {:?}",
            rig.reader.pos_ms,
            rig.reader.generated_ms(),
            !rig.reader.paused(),
            rig.reader.next_deadline_ms()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let (stage, reason) = rig.reader.failure.clone().expect("a failure");
    assert_eq!(stage, "player");
    assert!(reason.contains("could not play"), "{reason}");
    assert!(rig.reader.pos_ms <= 500, "claimed {} ms", rig.reader.pos_ms);
    assert!(rig.reader.paused(), "a lost player is not shown as playing");
    assert_eq!(
        rig.reader.next_deadline_ms(),
        None,
        "and the host can block"
    );
    rig.close();
}
