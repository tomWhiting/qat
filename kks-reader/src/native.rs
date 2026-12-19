//! Local speech and playback, as they are used day to day: Kokoro's
//! timestamped model through `koko text`, and mpv playing one private WAV
//! file per sentence.
//!
//! `koko stream` reports no word times, so each sentence is one `koko text`
//! run that writes a mono WAV and a TSV of word times beside it. Files, and
//! not a pipe, keep every sentence seekable while later ones are still being
//! made, and let playback wait at the end of what exists without a clock of
//! its own: the position is always mpv's.

use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use crate::clock::PlaybackClock;
use crate::json::Json;
use crate::rendition::Word;
use crate::speech::{SpeechEngine, Spoken, WavFormat};

/// A directory only this user can read, removed when dropped.
struct Private(PathBuf);

impl Private {
    fn new() -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kks-reader-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Registry {
    closed: bool,
    running: Vec<Weak<Mutex<Child>>>,
}

static JOBS: Mutex<Registry> = Mutex::new(Registry {
    closed: false,
    running: Vec::new(),
});

/// A child process the reader must not outlive: a synthesis or a rewrite.
/// `cancel_jobs` kills every one that is still running, which also closes
/// its pipes, so a worker blocked on it returns and can be joined.
pub struct Job(Arc<Mutex<Child>>);

impl Job {
    /// # Errors
    /// The program could not be started, or the reader is already closing.
    pub fn start(command: &mut Command) -> io::Result<Self> {
        let mut jobs = locked(&JOBS);
        if jobs.closed {
            return Err(io::Error::other("the reader is closing"));
        }
        jobs.running.retain(|job| job.strong_count() > 0);
        let child = Arc::new(Mutex::new(command.spawn()?));
        jobs.running.push(Arc::downgrade(&child));
        Ok(Self(child))
    }

    #[must_use]
    pub fn take_pipes(&self) -> (Option<ChildStdin>, Option<ChildStdout>) {
        let mut child = locked(&self.0);
        (child.stdin.take(), child.stdout.take())
    }

    /// Wait without holding the child, so `cancel_jobs` can reach it from
    /// another thread. The short sleep only runs while the child does.
    ///
    /// # Errors
    /// The child could not be waited for.
    pub fn wait(&self) -> io::Result<ExitStatus> {
        loop {
            if let Some(status) = locked(&self.0).try_wait()? {
                return Ok(status);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    /// Kill and reap. Harmless when the child has already gone.
    pub fn stop(&self) {
        let mut child = locked(&self.0);
        drop(child.kill());
        drop(child.wait());
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Stop every running job and refuse new ones. Called once, on the way out.
pub fn cancel_jobs() {
    let mut jobs = locked(&JOBS);
    jobs.closed = true;
    for job in jobs.running.drain(..).filter_map(|job| job.upgrade()) {
        Job(job).stop();
    }
}

/// A network engine also has to stop when the reader closes.
pub fn jobs_cancelled() -> bool {
    locked(&JOBS).closed
}

/// Kokoro's timestamped model through the `koko` command. One run per
/// sentence, so word times arrive with the audio they describe.
pub struct Kokoro {
    pub program: String,
    pub home: PathBuf,
    pub voice: String,
    pub speed: String,
    calls: usize,
}

impl Kokoro {
    #[must_use]
    pub fn new(program: &str, home: PathBuf, voice: &str, speed: &str) -> Self {
        Self {
            program: program.into(),
            home,
            voice: voice.into(),
            speed: speed.into(),
            calls: 0,
        }
    }

    #[must_use]
    pub fn model(&self) -> PathBuf {
        self.home.join("models/kokoro-v1.0-timestamped.onnx")
    }

    #[must_use]
    pub fn voices(&self) -> PathBuf {
        self.home.join("models/voices-v1.0.bin")
    }
}

/// Markdown marks a voice would stumble over, blanked one byte for one byte
/// so that every word keeps its place in the sentence.
#[must_use]
pub fn speakable(sentence: &str) -> String {
    sentence
        .chars()
        .map(|c| match c {
            '`' | '*' | '_' | '#' | '|' | '~' => ' ',
            other => other,
        })
        .collect()
}

fn word_ms(field: Option<&str>) -> io::Result<u64> {
    let seconds = field
        .and_then(|text| text.trim().parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s >= 0.0)
        .ok_or_else(|| io::Error::other("Kokoro word timing row has no valid time"))?;
    Ok((seconds * 1000.0).round() as u64)
}

/// How far past the previous word a spelling may be looked for. Kokoro
/// respells some punctuation, so a row can be missing from the sentence. A
/// bounded search then skips that row without running away down the text.
const REACH: usize = 48;
/// Rounding between the audio length and the last word time, in ms.
const SLACK_MS: u64 = 50;

/// Place Kokoro's word rows in the sentence they were made from. Rows that
/// are only punctuation carry no word. A row whose spelling is not found
/// next in the sentence is left out. No time is ever shared out by guess.
///
/// # Errors
/// A missing header, a malformed row, or times that run backwards or past
/// the audio: the sidecar does not describe this audio.
pub fn word_times(sentence: &str, tsv: &str, duration_ms: u64) -> io::Result<Vec<Word>> {
    let mut rows = tsv.lines();
    if rows.next().map(str::trim_end) != Some("word\tstart_sec\tend_sec") {
        return Err(io::Error::other("Kokoro word timing header is missing"));
    }
    align_words(
        sentence,
        rows.filter(|row| !row.trim().is_empty()).map(|row| {
            let mut fields = row.rsplitn(3, '\t');
            let end = word_ms(fields.next())?;
            let start = word_ms(fields.next())?;
            Ok((fields.next().unwrap_or(""), start, end))
        }),
        duration_ms,
    )
}

/// Match timestamped tokens to the exact spoken sentence, in source order.
/// # Errors
/// Reject reversed or out-of-bounds times.
pub fn align_words<'a>(
    sentence: &str,
    rows: impl Iterator<Item = io::Result<(&'a str, u64, u64)>>,
    duration_ms: u64,
) -> io::Result<Vec<Word>> {
    let mut at = 0;
    let mut clock = 0;
    let mut words = Vec::new();
    for row in rows {
        let (spelling, start, end) = row?;
        let spelling = spelling.trim();
        if start < clock || end < start || end > duration_ms + SLACK_MS {
            return Err(io::Error::other(
                "Word times do not fit the audio they came with",
            ));
        }
        clock = start;
        if !spelling.chars().any(char::is_alphanumeric) {
            continue;
        }
        let window =
            sentence.floor_char_boundary((at + spelling.len() + REACH).min(sentence.len()));
        let Some(offset) = sentence[at..window].find(spelling) else {
            continue;
        };
        let begin = at + offset;
        at = begin + spelling.len();
        words.push(Word {
            range: begin..at,
            start_ms: start.min(duration_ms),
            end_ms: end.min(duration_ms),
        });
    }
    Ok(words)
}

/// Read the WAV koko wrote: mono 32-bit float behind a 44-byte header.
/// Returns the format the reader keeps (16-bit) and its samples.
///
/// # Errors
/// Anything else. A truncated or mislabelled file is not played.
pub fn decode_float_wav(bytes: &[u8]) -> io::Result<(WavFormat, Vec<u8>)> {
    let le32 =
        |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let plain = bytes.len() > 44
        && &bytes[..4] == b"RIFF"
        && &bytes[8..16] == b"WAVEfmt "
        && &bytes[36..40] == b"data"
        // IEEE float, one channel, 32 bits.
        && bytes[20..24] == [3, 0, 1, 0]
        && bytes[34..36] == [32, 0]
        && (bytes.len() - 44) % 4 == 0
        && le32(40) as usize == bytes.len() - 44
        && le32(24) != 0;
    if !plain {
        return Err(io::Error::other(
            "koko did not write the expected mono 32-bit float WAV",
        ));
    }
    let mut pcm = Vec::with_capacity((bytes.len() - 44) / 2);
    for sample in bytes[44..].chunks_exact(4) {
        let value = f32::from_le_bytes([sample[0], sample[1], sample[2], sample[3]]);
        if !value.is_finite() {
            return Err(io::Error::other("koko wrote a sample that is not a number"));
        }
        pcm.extend_from_slice(&((value.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    let format = WavFormat {
        channels: 1,
        rate: le32(24),
        bits: 16,
    };
    Ok((format, pcm))
}

/// The last thing a failed program said, for the failure line.
fn last_line(log: &Path) -> String {
    let text = fs::read(log).unwrap_or_default();
    String::from_utf8_lossy(&text)
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(|line| line.trim().chars().take(160).collect())
        .unwrap_or_default()
}

impl SpeechEngine for Kokoro {
    fn describe(&self) -> String {
        format!("Kokoro {} at {}×", self.voice, self.speed)
    }

    fn speak(&mut self, sentence: &str) -> io::Result<Spoken> {
        self.calls += 1;
        let say = speakable(sentence);
        if !say.chars().any(char::is_alphanumeric) {
            // A code fence or a rule: nothing to pronounce, so no audio.
            return Ok(Spoken {
                duration_ms: 0,
                words: Some(Vec::new()),
                format: None,
                audio: Vec::new(),
            });
        }
        let dir = Private::new()?;
        let wav = dir.0.join("speech.wav");
        let log = dir.0.join("koko.log");
        let mut koko = Command::new(&self.program);
        koko.env_remove("KKS_MOUTH_TOKEN");
        koko.env("PIPER_ESPEAKNG_DATA_DIRECTORY", &self.home)
            .env("RUST_LOG", "off")
            .arg("--model")
            .arg(self.model())
            .arg("--data")
            .arg(self.voices())
            .args(["--style", &self.voice, "--speed", &self.speed])
            .args(["--mono", "--timestamps", "text", "-o"])
            .arg(&wav)
            .arg("--")
            .arg(&say)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(fs::File::create(&log)?);
        let status = Job::start(&mut koko)
            .map_err(|e| io::Error::new(e.kind(), format!("could not run {}: {e}", self.program)))?
            .wait()?;
        if !status.success() {
            // koko's own last words first: the failure line is one row.
            return Err(io::Error::other(format!(
                "{} ({} ended with {status}, model in {})",
                last_line(&log),
                self.program,
                self.home.display()
            )));
        }
        timed_audio(&wav, &say)
    }

    fn calls(&self) -> usize {
        self.calls
    }
}

/// The audio and word times a speech program left at `wav` and beside it.
fn timed_audio(wav: &Path, say: &str) -> io::Result<Spoken> {
    let (format, audio) = decode_float_wav(&fs::read(wav)?)?;
    let duration_ms = (audio.len() as u64 / format.align() * 1000 + u64::from(format.rate) / 2)
        / u64::from(format.rate);
    let tsv = fs::read_to_string(wav.with_extension("tsv"))
        .map_err(|e| io::Error::new(e.kind(), format!("no word times beside the audio: {e}")))?;
    Ok(Spoken {
        duration_ms,
        words: Some(word_times(say, &tsv, duration_ms)?),
        format: Some(format),
        audio,
    })
}

/// Any speech program, with no model of its own named here. It is run once
/// per sentence as `PROGRAM OUT.wav`, with the sentence on standard input.
/// It must write `OUT.wav` (mono 32-bit float, 44-byte header) and
/// `OUT.tsv` (`word`, `start_sec`, `end_sec`, tab separated, with that
/// header row), and exit 0.
pub struct ExecSpeech {
    pub program: String,
    calls: usize,
}

impl ExecSpeech {
    #[must_use]
    pub fn new(program: &str) -> Self {
        Self {
            program: program.into(),
            calls: 0,
        }
    }
}

impl SpeechEngine for ExecSpeech {
    fn describe(&self) -> String {
        format!("speech command {}", self.program)
    }

    fn speak(&mut self, sentence: &str) -> io::Result<Spoken> {
        self.calls += 1;
        let dir = Private::new()?;
        let wav = dir.0.join("speech.wav");
        let log = dir.0.join("speech.log");
        let mut program = Command::new(&self.program);
        program.env_remove("KKS_MOUTH_TOKEN");
        program
            .arg(&wav)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(fs::File::create(&log)?);
        let job = Job::start(&mut program).map_err(|e| {
            io::Error::new(e.kind(), format!("could not run {}: {e}", self.program))
        })?;
        if let (Some(mut input), _) = job.take_pipes() {
            // A program that does not read its input fails by its status.
            drop(input.write_all(sentence.as_bytes()));
        }
        let status = job.wait()?;
        if !status.success() {
            return Err(io::Error::other(format!(
                "{} ({} ended with {status})",
                last_line(&log),
                self.program
            )));
        }
        timed_audio(&wav, sentence)
    }

    fn calls(&self) -> usize {
        self.calls
    }
}

/// mpv playing a growing list of files. Its control connection is mpv's own
/// standard input, one end of a socket pair, so mpv quits by itself if the
/// reader disappears for any reason. The reader keeps no second clock.
pub struct Queue {
    program: String,
    extra: Vec<String>,
    dir: Option<Private>,
    running: Option<(Child, UnixStream)>,
    buffer: Vec<u8>,
    request: u64,
    paused: bool,
    /// Where the last seek was asked to land, until playback moves on.
    /// A paused mpv reports the packet it sought from, not the target.
    sought: Option<u64>,
    limit: u64,
    position: u64,
    format: Option<WavFormat>,
    /// Start and end of each file on the rendition's clock, in ms.
    chunks: Vec<(u64, u64)>,
    /// mpv's reason for giving up on a queued file. It then passes over
    /// the file, or stops with nothing playing, and says so only once.
    refused: Option<String>,
}

/// Longest wait for one answer from mpv, or for a file to become current.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long mpv gets to leave by itself when the reader closes it.
const GRACE: Duration = Duration::from_millis(400);

impl Queue {
    /// `extra` arguments follow the reader's own, as `KKS_MPV_ARGS` does for
    /// kks-play: a different audio output, for instance.
    #[must_use]
    pub fn new(program: &str, extra: Vec<String>) -> Self {
        Self {
            program: program.into(),
            extra,
            dir: None,
            running: None,
            buffer: Vec::new(),
            request: 0,
            paused: false,
            sought: None,
            limit: 0,
            position: 0,
            format: None,
            chunks: Vec::new(),
            refused: None,
        }
    }

    fn start(&mut self) -> Result<(), String> {
        let dir = Private::new().map_err(|e| format!("no private audio directory: {e}"))?;
        let (ours, theirs) = UnixStream::pair().map_err(|e| e.to_string())?;
        drop(ours.set_read_timeout(Some(PATIENCE)));
        drop(ours.set_write_timeout(Some(PATIENCE)));
        let child = Command::new(&self.program)
            .env_remove("KKS_MOUTH_TOKEN")
            // The user's mpv scripts and settings stay out of this player.
            .args(["--no-config", "--idle=yes", "--no-video", "--no-terminal"])
            // Wait at the end of what exists and carry on when more arrives.
            .args(["--keep-open=yes", "--keep-open-pause=no"])
            .args(["--gapless-audio=yes", "--pause=yes"])
            // Every file is a WAV this reader wrote. Left to guess from the
            // samples, mpv can take speech for another format and refuse it.
            .args(["--demuxer=lavf", "--demuxer-lavf-format=wav"])
            .arg("--input-ipc-client=fd://0")
            .args(&self.extra)
            .stdin(Stdio::from(OwnedFd::from(theirs)))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("could not start {}: {e}", self.program))?;
        self.running = Some((child, ours));
        self.dir = Some(dir);
        // The first answer shows the player is up and listening.
        self.prop("idle-active").map(drop).map_err(|e| {
            self.close();
            format!("{} did not answer: {e}", self.program)
        })
    }

    fn command(&mut self, args: Vec<Json>) -> Result<Json, String> {
        let Some((_, socket)) = self.running.as_mut() else {
            return Err("the player is not running".into());
        };
        self.request += 1;
        let mut line = String::new();
        Json::obj(vec![
            ("command", Json::Arr(args)),
            ("request_id", Json::int(self.request)),
        ])
        .write(&mut line);
        line.push('\n');
        socket
            .write_all(line.as_bytes())
            .map_err(|e| format!("player disconnected: {e}"))?;
        loop {
            // Event lines arrive between answers and are passed over.
            while let Some(n) = self.buffer.iter().position(|&b| b == b'\n') {
                let reply: Vec<u8> = self.buffer.drain(..=n).collect();
                let Ok(json) = Json::parse(String::from_utf8_lossy(&reply).trim()) else {
                    continue;
                };
                if json.get("event").and_then(Json::str) == Some("end-file")
                    && json.get("reason").and_then(Json::str) == Some("error")
                {
                    let why = json.get("file_error").and_then(Json::str);
                    self.refused
                        .get_or_insert_with(|| why.unwrap_or("no reason given").into());
                }
                if json.get("request_id").and_then(Json::u64) == Some(self.request) {
                    return match json.get("error").and_then(Json::str) {
                        Some("success") | None => {
                            Ok(json.get("data").cloned().unwrap_or(Json::Null))
                        }
                        Some(error) => Err(format!("player refused: {error}")),
                    };
                }
            }
            let mut chunk = [0; 4096];
            match socket.read(&mut chunk) {
                Ok(0) => return Err("player disconnected".into()),
                Ok(n) => self.buffer.extend_from_slice(&chunk[..n]),
                Err(e) => return Err(format!("player disconnected: {e}")),
            }
        }
    }

    /// A property, or null while mpv has no value for it.
    fn prop(&mut self, name: &str) -> Result<Json, String> {
        match self.command(vec![Json::text("get_property"), Json::text(name)]) {
            Err(e) if e.ends_with("property unavailable") => Ok(Json::Null),
            other => other,
        }
    }

    /// Fails once mpv has given up on a queued file. It has then passed
    /// over a sentence or stopped altogether, so the listener is told
    /// instead of being left to wait on a position that cannot be trusted.
    fn playable(&self) -> Result<(), String> {
        match &self.refused {
            Some(why) => Err(format!("{} could not play the audio: {why}", self.program)),
            None => Ok(()),
        }
    }

    fn set_pause(&mut self, paused: bool) -> Result<(), String> {
        self.command(vec![
            Json::text("set_property"),
            Json::text("pause"),
            Json::Bool(paused),
        ])
        .map(drop)
    }

    fn file(&self, index: usize) -> String {
        let dir = self.dir.as_ref().map_or_else(PathBuf::new, |d| d.0.clone());
        dir.join(format!("{index}.wav")).display().to_string()
    }

    // mpv can still report a packet before the target on the first polls
    // after unpausing. A new seek, including a backward one, sets its own
    // target. EOF below remains authoritative even for a short final word.
    fn observe_position(&mut self, ms: u64) {
        if self.sought.is_some_and(|target| ms < target) {
            return;
        }
        self.sought = None;
        self.position = ms;
    }

    /// Make file `index` current at rendition time `ms`, keeping the pause
    /// state the listener chose.
    fn jump(&mut self, index: usize, ms: u64) -> Result<(), String> {
        self.set_pause(true)?;
        let file = self.file(index);
        if self.prop("path")?.str() != Some(&file) {
            self.command(vec![
                Json::text("playlist-play-index"),
                Json::int(index as u64),
            ])?;
        }
        let until = Instant::now() + PATIENCE;
        while self.prop("path")?.str() != Some(&file) || self.prop("time-pos")?.num().is_none() {
            self.playable()?;
            if Instant::now() > until {
                return Err("mpv could not open the audio".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let within = ms.saturating_sub(self.chunks[index].0);
        self.command(vec![
            Json::text("seek"),
            Json::Num(within as f64 / 1000.0),
            Json::text("absolute+exact"),
        ])?;
        // The command returns before the seek has landed. Until it has,
        // mpv reports the packet it started from, which can be a word early.
        let until = Instant::now() + PATIENCE;
        while self.prop("seeking")? == Json::Bool(true) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        self.position = ms;
        self.sought = Some(ms);
        self.set_pause(self.paused)
    }
}

impl PlaybackClock for Queue {
    fn name(&self) -> String {
        format!("{} (audio)", self.program)
    }

    fn simulated(&self) -> bool {
        false
    }

    fn position_ms(&mut self) -> Result<u64, String> {
        if self.running.is_none() {
            return Ok(self.position);
        }
        if let (true, Some(ms)) = (self.paused, self.sought) {
            return Ok(ms);
        }
        let index = self.prop("playlist-pos")?.u64().map(|i| i as usize);
        self.playable()?;
        let Some((index, (base, end))) = index.and_then(|i| Some((i, *self.chunks.get(i)?))) else {
            // No file is current. Between two files that passes. Idle with
            // audio queued, mpv would never play again by itself.
            if !self.chunks.is_empty() && self.prop("idle-active")? == Json::Bool(true) {
                self.refused
                    .get_or_insert_with(|| "it stopped with audio still queued".into());
                self.playable()?;
            }
            return Ok(self.position);
        };
        let Some(seconds) = self.prop("time-pos")?.num() else {
            return Ok(self.position);
        };
        // A change of file between the two answers would mix their times,
        // and a seek still in flight reports where it started from.
        if self.prop("playlist-pos")?.u64() != Some(index as u64)
            || self.prop("seeking")? == Json::Bool(true)
        {
            return Ok(self.position);
        }
        self.observe_position((base + (seconds.max(0.0) * 1000.0).round() as u64).min(end));
        if self.prop("eof-reached")? == Json::Bool(true) {
            self.sought = None;
            self.position = end;
            // mpv moves on by itself when a file is appended. This covers
            // the append that lands just as it reaches the end.
            if !self.paused && index + 1 < self.chunks.len() {
                self.jump(index + 1, end)?;
            }
        }
        Ok(self.position)
    }

    fn paused(&self) -> bool {
        self.paused
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), String> {
        self.paused = paused;
        if self.running.is_some() {
            self.set_pause(paused)?;
        }
        Ok(())
    }

    fn seek_ms(&mut self, ms: u64) -> Result<(), String> {
        if self.chunks.is_empty() {
            return Ok(());
        }
        let target = ms.min(self.limit.saturating_sub(1));
        let index = self
            .chunks
            .partition_point(|&(start, _)| start <= target)
            .saturating_sub(1);
        self.jump(index, target)
    }

    fn set_limit_ms(&mut self, ms: u64) {
        self.limit = ms;
    }

    fn feed(&mut self, header: Option<&[u8]>, pcm: &[u8]) -> Result<(), String> {
        if let Some(header) = header {
            self.close();
            self.format = Some(WavFormat::parse(header)?.0);
            self.start()?;
        }
        let format = self.format.ok_or("audio arrived before its format")?;
        if pcm.is_empty() || pcm.len() as u64 % format.align() != 0 {
            return Err("audio did not arrive in whole frames".into());
        }
        let index = self.chunks.len();
        let file = self.file(index);
        fs::write(&file, format.file(pcm)).map_err(|e| format!("could not keep audio: {e}"))?;
        let base = self.chunks.last().map_or(0, |chunk| chunk.1);
        self.chunks.push((base, self.limit.max(base)));
        self.command(vec![
            Json::text("loadfile"),
            Json::text(&file),
            Json::text(if index == 0 { "replace" } else { "append" }),
        ])?;
        if index == 0 {
            self.jump(0, 0)?;
        }
        Ok(())
    }

    fn close(&mut self) {
        if self.running.is_some() {
            // Asked to quit, mpv stops the sound at once and finishes what
            // it was writing. Killed if it has not gone within the grace.
            drop(self.command(vec![Json::text("quit")]));
        }
        if let Some((mut child, socket)) = self.running.take() {
            let until = Instant::now() + GRACE;
            while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(5));
            }
            drop(socket);
            drop(child.kill());
            drop(child.wait());
        }
        self.dir = None;
        self.chunks.clear();
        self.buffer.clear();
        self.refused = None;
        self.sought = None;
        self.position = 0;
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_does_not_publish_the_old_packet_after_a_seek() {
        let mut queue = Queue::new("unused", Vec::new());
        queue.position = 2_540;
        queue.sought = Some(queue.position);
        queue.observe_position(9);
        assert_eq!(queue.position, 2_540);
        queue.observe_position(2_551);
        assert_eq!(queue.position, 2_551);
        assert_eq!(queue.sought, None);
        queue.position = 100;
        queue.sought = Some(100);
        queue.observe_position(101);
        assert_eq!(queue.position, 101);
    }

    // Rows as the local koko 0.1 wrote them for these sentences.
    const LIST: &str = "word\tstart_sec\tend_sec\n1\t0.000\t0.293\n.\t0.293\t0.522\nSet\t0.522\t0.714\n\
        MAX\t0.714\t1.000\nRETRIES\t1.000\t1.374\n=\t1.374\t1.752\n3\t1.752\t2.027\n\
        before\t2.027\t2.260\nstarting\t2.260\t3.121\n.\t3.121\t3.350\n";

    #[test]
    fn words_keep_their_place_through_marks_and_punctuation() {
        let shown = "1. Set `MAX_RETRIES = 3` before starting.";
        let say = speakable(shown);
        assert_eq!(say, "1. Set  MAX RETRIES = 3  before starting.");
        assert_eq!(say.len(), shown.len());
        let words = word_times(&say, LIST, 3350).unwrap();
        let spelled: Vec<_> = words.iter().map(|w| &shown[w.range.clone()]).collect();
        assert_eq!(
            spelled,
            ["1", "Set", "MAX", "RETRIES", "3", "before", "starting"]
        );
        assert_eq!((words[4].start_ms, words[4].end_ms), (1752, 2027));
        assert!(words.windows(2).all(|w| w[0].range.end <= w[1].range.start));
    }

    #[test]
    fn a_respelled_mark_does_not_carry_later_words_away() {
        // koko turned the "?" into "." and split the address around it.
        let say = "the URL https://example.com/a b?c=1 — it's \"fine\".";
        let tsv = "word\tstart_sec\tend_sec\nthe\t0.0\t0.1\nURL\t0.1\t0.5\nhttps://example\t0.5\t2.0\n\
            .\t2.0\t2.2\ncom/a\t2.2\t2.8\nb\t2.8\t3.0\n.\t3.0\t3.2\nc=1\t3.2\t4.0\n—\t4.0\t4.1\n\
            it's\t4.1\t4.3\n\"fine\"\t4.3\t5.0\n.\t5.0\t5.2\n";
        let words = word_times(say, tsv, 5200).unwrap();
        let spelled: Vec<_> = words.iter().map(|w| &say[w.range.clone()]).collect();
        assert_eq!(
            spelled,
            [
                "the",
                "URL",
                "https://example",
                "com/a",
                "b",
                "c=1",
                "it's",
                "\"fine\""
            ]
        );
        // A spelling that is not in the sentence is left out, and the next
        // one is still found where it stands.
        let odd = word_times(
            "Read the log.",
            "word\tstart_sec\tend_sec\nRead\t0\t0.2\nthee\t0.2\t0.4\nlog\t0.4\t0.9\n",
            900,
        )
        .unwrap();
        assert_eq!(odd.len(), 2);
        assert_eq!(odd[1].range, 9..12);
    }

    #[test]
    fn a_sidecar_for_other_audio_is_refused() {
        let head = "word\tstart_sec\tend_sec\n";
        assert!(word_times("a b", "a\t0\t1\n", 1000).is_err());
        assert!(word_times("a b", &format!("{head}a\t0\t9\n"), 1000).is_err());
        assert!(word_times("a b", &format!("{head}a\t0.5\t0.6\nb\t0.1\t0.7\n"), 1000).is_err());
        assert!(word_times("a b", &format!("{head}a\tsoon\t0.6\n"), 1000).is_err());
        assert_eq!(word_times("a b", head, 1000).unwrap(), []);
    }

    fn float_wav(samples: &[f32], rate: u32) -> Vec<u8> {
        let data = samples.len() as u32 * 4;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(data + 36).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16_u32.to_le_bytes());
        out.extend_from_slice(&[3, 0, 1, 0]);
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 4).to_le_bytes());
        out.extend_from_slice(&[4, 0, 32, 0]);
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data.to_le_bytes());
        for s in samples {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    #[test]
    fn float_audio_becomes_the_kept_format_or_is_refused() {
        let good = float_wav(&[0.0, 0.5, -1.0, 2.0], 24000);
        let (format, pcm) = decode_float_wav(&good).unwrap();
        assert_eq!((format.rate, format.channels, format.bits), (24000, 1, 16));
        let samples: Vec<i16> = pcm
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect();
        assert_eq!(samples, [0, 16384, -32767, 32767]);
        let mut short = good.clone();
        short.truncate(good.len() - 4);
        assert!(
            decode_float_wav(&short).is_err(),
            "declared length must match"
        );
        let mut pcm16 = good.clone();
        pcm16[20] = 1;
        assert!(decode_float_wav(&pcm16).is_err(), "only float is expected");
        assert!(decode_float_wav(&float_wav(&[f32::NAN], 24000)).is_err());
        assert!(decode_float_wav(&float_wav(&[0.0], 0)).is_err());
        assert!(decode_float_wav(b"RIFF").is_err());
    }

    #[test]
    fn nothing_pronounceable_makes_no_audio_and_runs_nothing() {
        let mut engine = Kokoro::new("/nonexistent/koko", PathBuf::from("/nonexistent"), "v", "1");
        let fence = engine.speak("```").unwrap();
        assert_eq!((fence.duration_ms, fence.audio.len()), (0, 0));
        assert_eq!(fence.words, Some(Vec::new()));
        let failed = engine.speak("Words.").unwrap_err().to_string();
        assert!(
            failed.contains("could not run /nonexistent/koko"),
            "{failed}"
        );
        assert_eq!(engine.calls(), 2);
    }
}
