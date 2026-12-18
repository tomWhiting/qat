//! One connection per bounded item. Only the pane owns the mic and clock.
//! Each socket has its own output queue, so a late item cannot cross takes.
use std::io::{self, Write};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc};
use std::time::{Duration, Instant};

use kks_reader::json::Json;
use kks_reader::speech::WavFormat;
use voicecore::audio::{Resampler, SampleRate, sample_to_i16};
use voicecore::realtime_client::Socket;

use crate::timeline::{History, RATE};

#[derive(Clone, Copy, PartialEq)]
pub enum Backend { Local, Offline, Remote }

impl Backend {
    pub fn configured() -> io::Result<Self> {
        match std::env::var("KKS_DICTATION").as_deref() {
            Ok("local") => Ok(Self::Local),
            Ok("remote") => Ok(Self::Remote),
            Ok("offline") => Ok(Self::Offline),
            Err(std::env::VarError::NotPresent) if std::env::var_os("KKS_EARS_MODEL").is_some() =>
                Ok(Self::Offline),
            Err(std::env::VarError::NotPresent) => Ok(Self::Local),
            _ => Err(io::Error::other("KKS_DICTATION needs local, offline or remote")),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Local => "Local",
            Self::Offline => "Offline",
            Self::Remote => "REMOTE",
        }
    }
}

const CHUNK: u64 = RATE / 10;
const CHANNELS: &str = "text activity words pitch prosody rhythm turns energy rate scores sounds mood annotations emotions diarization speakers voice_tracks";

pub(crate) fn encode(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let n = (usize::from(group[0]) << 16)
            | (usize::from(*group.get(1).unwrap_or(&0)) << 8)
            | usize::from(*group.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i > group.len() { '=' } else { TABLE[(n >> (18 - 6*i)) & 63] as char });
        }
    }
    out
}

fn send(socket: &mut Socket, msg: Json) -> io::Result<()> {
    let mut text = String::new();
    msg.write(&mut text);
    socket.send(&text)
}

fn read(socket: &mut Socket, wait: Duration) -> io::Result<Option<Json>> {
    let Some(text) = socket.receive(wait)? else { return Ok(None) };
    let event = Json::parse(&text).map_err(io::Error::other)?;
    if event.get("type").and_then(Json::str) == Some("error") {
        let reason = event.get("error").and_then(|e| e.get("message"))
            .and_then(Json::str).unwrap_or("Voicecore refused this request");
        return Err(io::Error::other(reason.to_owned()));
    }
    Ok(Some(event))
}

fn expect(socket: &mut Socket, kind: &str) -> io::Result<Json> {
    let msg = read(socket, Duration::from_secs(10))?
        .ok_or(io::ErrorKind::TimedOut)?;
    if msg.get("type").and_then(Json::str) != Some(kind) {
        return Err(io::Error::other(format!("Expected {kind}")));
    }
    Ok(msg)
}

fn input(event: &Json) -> io::Result<&Json> {
    event.get("session").and_then(|s| s.get("audio")).and_then(|a| a.get("input"))
        .ok_or_else(|| io::Error::other("Missing Voicecore input format"))
}

fn bounded(path: &std::path::Path, limit: u64) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path)?;
    if !file.metadata()?.is_file() { return Err(io::Error::other("Expected regular file")) }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit { return Err(io::Error::other("Voice reference too large")) }
    Ok(bytes)
}

// Explicit opt-in list only. Never read or send a reference on the relay route.
fn references(socket: &mut Socket, path: &std::path::Path, active: &AtomicBool) -> io::Result<()> {
    let list = String::from_utf8(bounded(path, 16384)?).map_err(io::Error::other)?;
    let mut count = 0;
    for line in list.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let (name, file) = line.split_once('\t').filter(|(n,_)| !n.trim().is_empty() && count < 4)
            .ok_or_else(|| io::Error::other("Expected up to four name TAB reference.wav lines"))?;
        let bytes = bounded(&path.with_file_name(file), 128_000)?;
        let (format, pcm) = WavFormat::parse(&bytes).map_err(io::Error::other)?;
        if format.rate != 16000 || format.channels != 1 || format.bits != 16
            || !(64000..=96000).contains(&pcm.len()) || pcm.len() % 2 != 0 {
            return Err(io::Error::other("Reference needs 2–3 s mono 16 kHz PCM16"));
        }
        if !active.load(Ordering::Acquire) { return Err(io::ErrorKind::Interrupted.into()) }
        send(socket, Json::obj(vec![
            ("type", Json::text("voicecore.reference")), ("consent", Json::Bool(true)),
            ("name", Json::text(name.trim())), ("rate", Json::int(RATE)),
            ("audio", Json::Str(encode(pcm))),
        ]))?;
        expect(socket, "voicecore.reference.accepted")?;
        count += 1;
    }
    if count == 0 { return Err(io::Error::other("No consented references")) }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Signals { Pane, Desktop, Essential }

fn setup(remote: bool, active: &AtomicBool, signals: Signals) -> io::Result<(Socket, String)> {
    // A tunnel already ends at the remote listener. Only the Mac relay
    // needs service=remote. Both routes remain remote for voice consent.
    let tunnel = remote && std::env::var_os("KKS_VOICE_TUNNEL_PORT").is_some();
    let port = if tunnel {
        std::env::var("KKS_VOICE_TUNNEL_PORT").unwrap_or_default()
    } else {
        std::env::var("KKS_VOICE_PORT").unwrap_or_else(|_| "47444".into())
    };
    let port = port
        .parse::<u16>().ok().filter(|n| *n != 0).ok_or_else(|| io::Error::other("Invalid voice port"))?;
    let mut socket = Socket::connect(port, remote && !tunnel)?;
    let created = expect(&mut socket, "session.created")?;
    let offered = input(&created)?;
    let format = offered.get("format").ok_or(io::ErrorKind::InvalidData)?;
    if format.get("type").and_then(Json::str) != Some("audio/pcm")
        || format.get("rate").and_then(Json::u64) != Some(24000)
        || offered.get("turn_detection") != Some(&Json::Null) {
        return Err(io::Error::other("Expected manual 24 kHz PCM"));
    }
    let model = offered.get("transcription").and_then(|t| t.get("model"))
        .and_then(Json::str).ok_or(io::ErrorKind::InvalidData)?;
    send(&mut socket, Json::obj(vec![
        ("type", Json::text("session.update")),
        ("session", Json::obj(vec![("type", Json::text("transcription")),
            ("audio", Json::obj(vec![("input", offered.clone())]))])),
    ]))?;
    if input(&expect(&mut socket, "session.updated")?)? != offered {
        return Err(io::Error::other("Voicecore changed the input configuration"));
    }
    let custom = std::env::var("KKS_VOICE_CHANNELS").ok();
    let mut channels = vec!["text"];
    for name in custom.as_deref().unwrap_or(CHANNELS).split(|c: char| c == ',' || c.is_whitespace()) {
        // The standalone contour reader can refuse a short final window.
        // Prosody includes the window and word pitches on the same clock.
        if signals == Signals::Desktop && custom.is_none() && name == "pitch" { continue }
        if signals == Signals::Essential && !matches!(name, "text" | "words" | "activity") { continue }
        if !name.is_empty() && name != "recognition" && !channels.contains(&name) {
            channels.push(name);
        }
    }
    if signals != Signals::Essential && !remote && let Some(path) = std::env::var_os("KKS_CONSENTED_VOICES") {
        references(&mut socket, path.as_ref(), active)?;
        channels.push("recognition");
    }
    let mut status = model.to_owned();
    if signals == Signals::Essential { status.push_str(" · reduced signals"); }
    let mut optional = std::collections::VecDeque::new();
    let mut trying = None;
    loop {
        let names = Json::Arr(channels.iter().map(|s| Json::text(s)).collect());
        send(&mut socket, Json::obj(vec![("type", Json::text("voicecore.subscribe")),
            ("channels", names.clone())]))?;
        match expect(&mut socket, "voicecore.subscribed") {
            Ok(msg) if msg.get("channels") == Some(&names) => (),
            Ok(_) => return Err(io::Error::other("Changed Voicecore channels")),
            Err(e) if trying.is_some() && matches!(e.to_string().as_str(),
                "Requested measurement reader is unavailable" | "anonymous tracking is not configured"
                | "speaker matching is not configured") => {
                // A declined replacement leaves the previous list in force.
                if let Some(name) = channels.pop() {
                    status.push_str(&format!(" · no {name}"));
                }
            }
            Err(e) if custom.is_none() && channels.contains(&"voice_tracks") &&
                matches!(e.to_string().as_str(), "speaker matching is not configured" |
                    "anonymous tracking is not configured") => {
                channels.retain(|c| *c != "voice_tracks");
                status.push_str(" · no tracks");
                continue;
            }
            Err(e) if custom.is_none() && optional.is_empty() && trying.is_none()
                && e.to_string() == "Requested measurement reader is unavailable" => {
                // A missing sound or emotion model needn't cost us the
                // speaker runs, word clock, pitch or any other working lane.
                channels.retain(|&name| {
                    if matches!(name, "emotions" | "scores" | "sounds" | "speakers" |
                        "diarization" | "voice_tracks") {
                        optional.push_back(name);
                        false
                    } else { true }
                });
                if optional.is_empty() { return Err(e) }
                continue;
            }
            Err(e) => return Err(e),
        }
        trying = optional.pop_front();
        if let Some(name) = trying { channels.push(name); } else { break }
    }
    Ok((socket, status))
}

pub enum Event {
    Ready(String),
    Message(Json),
}

pub struct Live {
    pub wake: io::PipeReader,
    pub events: mpsc::Receiver<io::Result<Event>>,
    pub base: u64,
    pub ready: bool,
    pub sealed: bool,
    next: u64,
    limit: u64,
    send: mpsc::SyncSender<Vec<f32>>,
    active: Arc<AtomicBool>,
    retired: Option<mpsc::Receiver<()>>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
        // Let a desktop cancellation flush its clear before the process
        // exits. Never wait on a pending model load or an unresponsive server.
        if let Some(rx) = &self.retired {
            while self.events.try_recv().is_ok() {}
            let _ = rx.recv_timeout(Duration::from_millis(500));
        }
    }
}

impl Live {
    pub fn new(backend: Backend, base: u64, minutes: u64) -> io::Result<Self> {
        Self::open(backend, base, minutes, Signals::Pane)
    }

    pub fn desktop(backend: Backend, base: u64, rolling: bool, reduced: bool) -> io::Result<Self> {
        Self::open(backend, base, if rolling { 1 } else { 6 }, if reduced { Signals::Essential } else { Signals::Desktop })
    }

    fn open(backend: Backend, base: u64, minutes: u64, signals: Signals) -> io::Result<Self> {
        let (wake, mut notify) = io::pipe()?;
        let (send, audio) = mpsc::sync_channel(12);
        let (output, events) = mpsc::sync_channel(32);
        let active = Arc::new(AtomicBool::new(true));
        let running = active.clone();
        let (release, retired) = mpsc::channel();
        std::thread::Builder::new().name("kks-voice".into()).spawn(move || {
            let mut publish = |event| {
                output.send(event).map_err(|_| io::ErrorKind::BrokenPipe)?;
                if signals == Signals::Pane { notify.write_all(&[1]) } else { Ok(()) }
            };
            if let Err(e) = stream(backend == Backend::Remote, &running, signals, audio, &mut publish) {
                let _ = publish(Err(e));
            }
            let _ = release.send(());
        })?;
        Ok(Self {
            wake, events, send, active, retired: (signals != Signals::Pane).then_some(retired), base, next: base, ready: false, sealed: false,
            limit: base + RATE * (minutes * 30).min(180),
        })
    }

    // Catch up from History during a rotation. Never skip over a full queue.
    pub fn end(&self, history: &History) -> u64 {
        history.end.min(self.limit)
    }

    pub fn feed(&mut self, history: &History, recording: bool) -> Result<(), String> {
        if self.base < history.first() { return Err("Voice item expired".into()) }
        let end = self.end(history);
        if self.ready && !self.sealed {
            while self.next < end {
                let until = end.min(self.next + CHUNK);
                if until - self.next < CHUNK && recording && end < self.limit { break }
                match self.send.try_send(history.floats(self.next..until)) {
                    Ok(()) => self.next = until,
                    Err(mpsc::TrySendError::Full(_)) => return Ok(()),
                    Err(_) => return Err("Voice connection closed".into()),
                }
            }
            if self.next == end && (!recording || end == self.limit) {
                match self.send.try_send(Vec::new()) {
                    Ok(()) => self.sealed = true,
                    Err(mpsc::TrySendError::Full(_)) => (),
                    Err(_) => return Err("Commit failed".into()),
                }
            }
        }
        Ok(())
    }
}

fn append(socket: &mut Socket, samples: &[f32]) -> io::Result<()> {
    let bytes: Vec<_> = samples.iter().flat_map(|s| sample_to_i16(*s).to_le_bytes()).collect();
    send(socket, Json::obj(vec![("type", Json::text("input_audio_buffer.append")),
        ("audio", Json::Str(encode(&bytes)))]))
}

fn stream(remote: bool, active: &AtomicBool, signals: Signals, audio: mpsc::Receiver<Vec<f32>>,
          publish: &mut impl FnMut(io::Result<Event>) -> io::Result<()>) -> io::Result<()> {
    let (mut socket, model) = setup(remote, active, signals)?;
    let mut resampler = Resampler::new(SampleRate::DECODE, SampleRate::SYNTH)
        .map_err(|_| io::ErrorKind::InvalidInput)?;
    let mut converted = Vec::new();
    let mut last = 0.0;
    let mut count = 0;
    let mut deadline = None;
    publish(Ok(Event::Ready(model)))?;
    'stream: while active.load(Ordering::Acquire) {
        if deadline.is_none() {
            match audio.recv_timeout(Duration::from_millis(100)) {
                Ok(block) if block.is_empty() => {
                    if count < CHUNK as usize {
                        return Err(io::Error::other("Need at least 100 ms of speech"));
                    }
                    resampler.process_into(&[last], &mut converted);
                    if !converted.is_empty() { append(&mut socket, &converted)? }
                    socket.send(r#"{"type":"input_audio_buffer.commit"}"#)?;
                    deadline = Some(Instant::now() + Duration::from_secs(61));
                }
                Ok(block) => {
                    last = block[block.len()-1];
                    count += block.len();
                    resampler.process_into(&block, &mut converted);
                    if !converted.is_empty() { append(&mut socket, &converted)? }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => (),
            }
        }
        for _ in 0..32 {
            if !active.load(Ordering::Acquire) { break 'stream }
            if deadline.is_some_and(|t| Instant::now() >= t) {
                return Err(io::Error::other("Voicecore final timed out"));
            }
            let wait = if deadline.is_some() { Duration::from_millis(250) } else { Duration::ZERO };
            let Some(event) = read(&mut socket, wait)? else { break };
            let done = event.get("type").and_then(Json::str) ==
                Some("conversation.item.input_audio_transcription.completed");
            publish(Ok(Event::Message(event)))?;
            if done { return Ok(()) }
        }
    }
    if signals != Signals::Pane && count > 0 && deadline.is_none() {
        socket.send(r#"{"type":"input_audio_buffer.clear"}"#)?;
        let end = Instant::now() + Duration::from_millis(350);
        while Instant::now() < end {
            let Some(event) = read(&mut socket, end.saturating_duration_since(Instant::now()))? else { break };
            if event.get("type").and_then(Json::str) == Some("input_audio_buffer.cleared") { break }
        }
    }
    Ok(())
}
