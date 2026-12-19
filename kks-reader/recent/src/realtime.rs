//! One connection per bounded item. Only the pane owns the mic and clock.
//! Each socket has its own output queue, so a late item cannot cross takes.
use std::io::{self, Write};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

use kks_reader::json::Json;
use kks_reader::speech::WavFormat;
use voicecore::audio::{Resampler, SampleRate, sample_to_i16};
use voicecore::realtime_client::Socket;

use crate::timeline::{History, RATE};

#[derive(Clone, Copy, PartialEq)]
pub enum Backend {
    Local,
    Offline,
    Remote,
}

impl Backend {
    pub fn configured() -> io::Result<Self> {
        match std::env::var("KKS_DICTATION").as_deref() {
            Ok("local") => Ok(Self::Local),
            Ok("remote") => Ok(Self::Remote),
            Ok("offline") => Ok(Self::Offline),
            Err(std::env::VarError::NotPresent) if std::env::var_os("KKS_EARS_MODEL").is_some() => {
                Ok(Self::Offline)
            }
            Err(std::env::VarError::NotPresent) => Ok(Self::Local),
            _ => Err(io::Error::other(
                "KKS_DICTATION needs local, offline or remote",
            )),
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

// 40 ms per packet. The minimum item length is independent of pacing.
const CHUNK: u64 = RATE / 25;
const CHANNELS: &str = "text activity words pitch prosody rhythm turns energy rate scores sounds mood annotations emotions diarization speakers voice_tracks";

pub(crate) fn encode(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let n = (usize::from(group[0]) << 16)
            | (usize::from(*group.get(1).unwrap_or(&0)) << 8)
            | usize::from(*group.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i > group.len() {
                '='
            } else {
                TABLE[(n >> (18 - 6 * i)) & 63] as char
            });
        }
    }
    out
}

fn send(socket: &mut Socket, msg: Json) -> io::Result<()> {
    let mut text = String::new();
    msg.write(&mut text);
    socket.send(&text)
}

fn frame(socket: &mut Socket, wait: Duration) -> io::Result<Option<Json>> {
    let Some(text) = socket.receive(wait)? else {
        return Ok(None);
    };
    let event = Json::parse(&text).map_err(io::Error::other)?;
    Ok(Some(event))
}

fn read(socket: &mut Socket, wait: Duration) -> io::Result<Option<Json>> {
    let Some(event) = frame(socket, wait)? else {
        return Ok(None);
    };
    if event.get("type").and_then(Json::str) == Some("error") {
        let reason = event
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(Json::str)
            .unwrap_or("Voicecore refused this request");
        return Err(io::Error::other(reason.to_owned()));
    }
    Ok(Some(event))
}

fn expect(socket: &mut Socket, kind: &str) -> io::Result<Json> {
    let msg = read(socket, Duration::from_secs(10))?.ok_or(io::ErrorKind::TimedOut)?;
    if msg.get("type").and_then(Json::str) != Some(kind) {
        return Err(io::Error::other(format!("Expected {kind}")));
    }
    Ok(msg)
}

fn input(event: &Json) -> io::Result<&Json> {
    event
        .get("session")
        .and_then(|s| s.get("audio"))
        .and_then(|a| a.get("input"))
        .ok_or_else(|| io::Error::other("Missing Voicecore input format"))
}

fn bounded(path: &std::path::Path, limit: u64) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Expected regular file"));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::other("Voice reference too large"));
    }
    Ok(bytes)
}

// Explicit opt-in list only. Never read or send a reference on the relay route.
fn references(socket: &mut Socket, path: &std::path::Path, active: &AtomicBool) -> io::Result<()> {
    let list = String::from_utf8(bounded(path, 16384)?).map_err(io::Error::other)?;
    let mut count = 0;
    for line in list
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    {
        let (name, file) = line
            .split_once('\t')
            .filter(|(n, _)| !n.trim().is_empty() && count < 4)
            .ok_or_else(|| io::Error::other("Expected up to four name TAB reference.wav lines"))?;
        let bytes = bounded(&path.with_file_name(file), 128_000)?;
        let (format, pcm) = WavFormat::parse(&bytes).map_err(io::Error::other)?;
        if format.rate != 16000
            || format.channels != 1
            || format.bits != 16
            || !(64000..=96000).contains(&pcm.len())
            || pcm.len() % 2 != 0
        {
            return Err(io::Error::other("Reference needs 2–3 s mono 16 kHz PCM16"));
        }
        if !active.load(Ordering::Acquire) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        send(
            socket,
            Json::obj(vec![
                ("type", Json::text("voicecore.reference")),
                ("consent", Json::Bool(true)),
                ("name", Json::text(name.trim())),
                ("rate", Json::int(RATE)),
                ("audio", Json::Str(encode(pcm))),
            ]),
        )?;
        expect(socket, "voicecore.reference.accepted")?;
        count += 1;
    }
    if count == 0 {
        return Err(io::Error::other("No consented references"));
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Signals {
    Pane,
    Desktop,
    Essential,
}

fn connect(remote: bool) -> io::Result<(Socket, String)> {
    // A tunnel already ends at the remote listener. Only the Mac relay
    // needs service=remote. Both routes remain remote for voice consent.
    let tunnel = remote && std::env::var_os("KKS_VOICE_TUNNEL_PORT").is_some();
    let port = if tunnel {
        std::env::var("KKS_VOICE_TUNNEL_PORT").unwrap_or_default()
    } else {
        std::env::var("KKS_VOICE_PORT").unwrap_or_else(|_| "47444".into())
    };
    let port = port
        .parse::<u16>()
        .ok()
        .filter(|n| *n != 0)
        .ok_or_else(|| io::Error::other("Invalid voice port"))?;
    let key = if remote {
        "KKS_VOICE_TUNNEL_TOKEN"
    } else {
        "KKS_VOICE_TOKEN"
    };
    let mut socket = match std::env::var(key) {
        Ok(token) if !remote || tunnel => Socket::authenticated(port, &token)?,
        _ => Socket::connect(port, remote && !tunnel)?,
    };
    let created = expect(&mut socket, "session.created")?;
    let offered = input(&created)?;
    let format = offered.get("format").ok_or(io::ErrorKind::InvalidData)?;
    if format.get("type").and_then(Json::str) != Some("audio/pcm")
        || format.get("rate").and_then(Json::u64) != Some(24000)
        || offered.get("turn_detection") != Some(&Json::Null)
    {
        return Err(io::Error::other("Expected manual 24 kHz PCM"));
    }
    let model = offered
        .get("transcription")
        .and_then(|t| t.get("model"))
        .and_then(Json::str)
        .ok_or(io::ErrorKind::InvalidData)?;
    send(
        &mut socket,
        Json::obj(vec![
            ("type", Json::text("session.update")),
            (
                "session",
                Json::obj(vec![
                    ("type", Json::text("transcription")),
                    ("audio", Json::obj(vec![("input", offered.clone())])),
                ]),
            ),
        ]),
    )?;
    if input(&expect(&mut socket, "session.updated")?)? != offered {
        return Err(io::Error::other(
            "Voicecore changed the input configuration",
        ));
    }
    Ok((socket, model.to_owned()))
}

fn discover(socket: &mut Socket) -> io::Result<Option<Json>> {
    socket.discover()?;
    let event = frame(socket, Duration::from_secs(5))?.ok_or(io::ErrorKind::TimedOut)?;
    match event.get("type").and_then(Json::str) {
        Some("voicecore.capabilities") if event.get("channels").and_then(Json::arr).is_some() => {
            Ok(Some(event))
        }
        Some("error") => Ok(None), // Older listeners still have normal transcription.
        _ => Err(io::Error::other("Invalid Voicecore capabilities")),
    }
}

pub fn probe(remote: bool) -> io::Result<()> {
    let (mut socket, model) = connect(remote)?;
    let info = discover(&mut socket)?;
    let mut result = String::new();
    Json::obj(vec![
        ("model", Json::Str(model)),
        ("info", info.unwrap_or(Json::Null)),
    ])
    .write(&mut result);
    println!("{result}");
    let _ = socket.close();
    Ok(())
}

struct Delivery {
    info: Option<Json>,
    confirmed: Vec<String>,
    pending: Option<Vec<String>>,
    reason: String,
}

impl Delivery {
    fn select(&self, names: &str, consent: bool) -> Vec<String> {
        let mut chosen = vec!["text".to_owned()];
        if let Some(list) = self
            .info
            .as_ref()
            .and_then(|i| i.get("channels"))
            .and_then(Json::arr)
        {
            for channel in list {
                let Some(name) = channel.get("channel").and_then(Json::str) else {
                    continue;
                };
                if name != "text"
                    && (name != "recognition" || consent)
                    && channel
                        .get("unavailable")
                        .is_none_or(|why| why == &Json::Null)
                    && names.split_ascii_whitespace().any(|n| n == name)
                {
                    chosen.push(name.to_owned());
                }
            }
        }
        chosen
    }

    fn report(&self) -> Json {
        Json::obj(vec![
            ("type", Json::text("kks.channels")),
            ("info", self.info.clone().unwrap_or(Json::Null)),
            (
                "confirmed",
                Json::Arr(self.confirmed.iter().cloned().map(Json::Str).collect()),
            ),
            ("reason", Json::text(&self.reason)),
        ])
    }

    fn accept(&mut self, event: &Json) -> io::Result<bool> {
        let Some(requested) = self.pending.as_ref() else {
            return Ok(false);
        };
        match event.get("type").and_then(Json::str) {
            Some("voicecore.subscribed") => {
                let mut actual = Vec::new();
                for value in event
                    .get("channels")
                    .and_then(Json::arr)
                    .ok_or(io::ErrorKind::InvalidData)?
                {
                    actual.push(value.str().ok_or(io::ErrorKind::InvalidData)?.to_owned());
                }
                if actual.len() != requested.len() || !requested.iter().all(|n| actual.contains(n))
                {
                    return Err(io::Error::other(
                        "Unexpected Voicecore channel acknowledgement",
                    ));
                }
                self.confirmed = actual;
                self.reason.clear();
            }
            Some("error")
                if event
                    .get("error")
                    .and_then(|e| e.get("type"))
                    .and_then(Json::str)
                    == Some("invalid_request_error") =>
            {
                self.reason = event
                    .get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(Json::str)
                    .unwrap_or("Channel change declined")
                    .to_owned();
            }
            _ => return Ok(false),
        }
        self.pending = None;
        Ok(true)
    }
}

fn setup(
    remote: bool,
    active: &AtomicBool,
    signals: Signals,
    selected: Option<String>,
) -> io::Result<(Socket, String, Delivery)> {
    let (mut socket, mut model) = connect(remote)?;
    let custom = selected.or_else(|| std::env::var("KKS_VOICE_CHANNELS").ok());
    let mut delivery = Delivery {
        info: None,
        confirmed: vec![],
        pending: None,
        reason: String::new(),
    };
    let mut channels = vec!["text"];
    for name in custom
        .as_deref()
        .unwrap_or(CHANNELS)
        .split(|c: char| c == ',' || c.is_whitespace())
    {
        // The standalone contour reader can refuse a short final window.
        // Prosody includes the window and word pitches on the same clock.
        if signals == Signals::Desktop && custom.is_none() && name == "pitch" {
            continue;
        }
        if signals == Signals::Essential && !matches!(name, "text" | "words" | "activity") {
            continue;
        }
        if !name.is_empty() && name != "recognition" && !channels.contains(&name) {
            channels.push(name);
        }
    }
    if signals != Signals::Essential
        && !remote
        && let Some(path) = std::env::var_os("KKS_CONSENTED_VOICES")
    {
        match references(&mut socket, path.as_ref(), active) {
            Ok(()) => channels.push("recognition"),
            Err(error) if signals == Signals::Desktop &&
                error.to_string() == "speaker matching is not configured" => {
                // Optional named matching must not prevent anonymous capture.
                // Reconnect with an empty buffer after a refused reference.
                (socket, model) = connect(remote)?;
            }
            Err(error) => return Err(error),
        }
    }
    if signals == Signals::Desktop {
        delivery.info = discover(&mut socket)?;
        if delivery.info.is_some() {
            if custom.is_none() {
                channels.extend(["pitch", "cleaned", "values", "combinations"]);
            }
            let names = channels.join(" ");
            let request = delivery.select(&names, channels.contains(&"recognition"));
            socket.subscribe(&request.iter().map(String::as_str).collect::<Vec<_>>())?;
            delivery.pending = Some(request);
            let reply =
                frame(&mut socket, Duration::from_secs(10))?.ok_or(io::ErrorKind::TimedOut)?;
            if !delivery.accept(&reply)? {
                return Err(io::Error::other("Voicecore subscription failed"));
            }
            if !delivery.reason.is_empty() {
                socket.subscribe(&["text"])?;
                let cause = delivery.reason.clone();
                delivery.pending = Some(vec!["text".into()]);
                let reply =
                    frame(&mut socket, Duration::from_secs(5))?.ok_or(io::ErrorKind::TimedOut)?;
                if !delivery.accept(&reply)? || !delivery.reason.is_empty() {
                    return Err(io::Error::other(cause));
                }
                delivery.reason = cause;
            }
            return Ok((socket, model, delivery));
        }
    }
    let mut status = model.to_owned();
    if signals == Signals::Essential {
        status.push_str(" · reduced signals");
    }
    let mut optional = std::collections::VecDeque::new();
    let mut trying = None;
    loop {
        let names = Json::Arr(channels.iter().map(|s| Json::text(s)).collect());
        send(
            &mut socket,
            Json::obj(vec![
                ("type", Json::text("voicecore.subscribe")),
                ("channels", names.clone()),
            ]),
        )?;
        match expect(&mut socket, "voicecore.subscribed") {
            Ok(msg) if msg.get("channels") == Some(&names) => (),
            Ok(_) => return Err(io::Error::other("Changed Voicecore channels")),
            Err(e)
                if trying.is_some()
                    && matches!(
                        e.to_string().as_str(),
                        "Requested measurement reader is unavailable"
                            | "anonymous tracking is not configured"
                            | "speaker matching is not configured"
                    ) =>
            {
                // A declined replacement leaves the previous list in force.
                if let Some(name) = channels.pop() {
                    status.push_str(&format!(" · no {name}"));
                }
            }
            Err(e)
                if (custom.is_none() || signals == Signals::Desktop)
                    && channels.contains(&"voice_tracks")
                    && matches!(
                        e.to_string().as_str(),
                        "speaker matching is not configured"
                            | "anonymous tracking is not configured"
                    ) =>
            {
                channels.retain(|c| *c != "voice_tracks");
                status.push_str(" · no tracks");
                continue;
            }
            Err(e)
                if (custom.is_none() || signals == Signals::Desktop)
                    && optional.is_empty()
                    && trying.is_none()
                    && e.to_string() == "Requested measurement reader is unavailable" =>
            {
                // A missing sound or emotion model needn't cost us the
                // speaker runs, word clock, pitch or any other working lane.
                channels.retain(|&name| {
                    if matches!(
                        name,
                        "emotions"
                            | "scores"
                            | "sounds"
                            | "speakers"
                            | "diarization"
                            | "voice_tracks"
                    ) {
                        optional.push_back(name);
                        false
                    } else {
                        true
                    }
                });
                if optional.is_empty() {
                    return Err(e);
                }
                continue;
            }
            Err(e)
                if signals == Signals::Desktop
                    && channels.len() > 1
                    && e.kind() == io::ErrorKind::Other =>
            {
                // An older listener may know only a subset of the saved names.
                channels.truncate(1);
                optional.clear();
                trying = None;
                delivery.reason = e.to_string();
                continue;
            }
            Err(e) => return Err(e),
        }
        trying = optional.pop_front();
        if let Some(name) = trying {
            channels.push(name);
        } else {
            break;
        }
    }
    delivery.confirmed = channels.iter().map(|s| s.to_string()).collect();
    Ok((socket, status, delivery))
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
    changes: mpsc::SyncSender<String>,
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
        Self::open(backend, base, minutes, Signals::Pane, None)
    }

    pub fn desktop(backend: Backend, base: u64, rolling: bool, reduced: bool) -> io::Result<Self> {
        Self::selected(backend, base, rolling, reduced, None)
    }

    pub fn change(&self, names: String) -> bool {
        self.changes.try_send(names).is_ok()
    }

    pub fn selected(
        backend: Backend,
        base: u64,
        rolling: bool,
        reduced: bool,
        names: Option<String>,
    ) -> io::Result<Self> {
        Self::open(
            backend,
            base,
            if rolling { 1 } else { 6 },
            if reduced {
                Signals::Essential
            } else {
                Signals::Desktop
            },
            names,
        )
    }

    fn open(
        backend: Backend,
        base: u64,
        minutes: u64,
        signals: Signals,
        names: Option<String>,
    ) -> io::Result<Self> {
        let (wake, mut notify) = io::pipe()?;
        let (changes, updates) = mpsc::sync_channel(1);
        let (send, audio) = mpsc::sync_channel(30); // 1.2 s of queued audio
        let (output, events) = mpsc::sync_channel(32);
        let active = Arc::new(AtomicBool::new(true));
        let running = active.clone();
        let (release, retired) = mpsc::channel();
        std::thread::Builder::new()
            .name("kks-voice".into())
            .spawn(move || {
                let mut publish = |event| {
                    output.send(event).map_err(|_| io::ErrorKind::BrokenPipe)?;
                    if signals == Signals::Pane {
                        notify.write_all(&[1])
                    } else {
                        Ok(())
                    }
                };
                if let Err(e) = stream(
                    backend == Backend::Remote,
                    &running,
                    signals,
                    audio,
                    names,
                    updates,
                    &mut publish,
                ) {
                    let _ = publish(Err(e));
                }
                let _ = release.send(());
            })?;
        Ok(Self {
            wake,
            events,
            send,
            changes,
            active,
            retired: (signals != Signals::Pane).then_some(retired),
            base,
            next: base,
            ready: false,
            sealed: false,
            limit: base + RATE * (minutes * 30).min(180),
        })
    }

    // Catch up from History during a rotation. Never skip over a full queue.
    pub fn end(&self, history: &History) -> u64 {
        history.end.min(self.limit)
    }

    pub fn feed(&mut self, history: &History, recording: bool) -> Result<(), String> {
        self.feed_through(history, recording, history.end, |_, _| {})
    }

    pub fn feed_through(&mut self, history: &History, recording: bool, through: u64,
                        mask: impl Fn(u64, &mut [f32])) -> Result<(), String> {
        if self.base < history.first() {
            return Err("Voice item expired".into());
        }
        let end = self.end(history).min(through);
        if self.ready && !self.sealed {
            while self.next < end {
                let until = end.min(self.next + CHUNK);
                if until - self.next < CHUNK && recording && end < self.limit {
                    break;
                }
                let mut block = history.floats(self.next..until);
                mask(self.next, &mut block);
                match self.send.try_send(block) {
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
    let bytes: Vec<_> = samples
        .iter()
        .flat_map(|s| sample_to_i16(*s).to_le_bytes())
        .collect();
    send(
        socket,
        Json::obj(vec![
            ("type", Json::text("input_audio_buffer.append")),
            ("audio", Json::Str(encode(&bytes))),
        ]),
    )
}

fn stream(
    remote: bool,
    active: &AtomicBool,
    signals: Signals,
    audio: mpsc::Receiver<Vec<f32>>,
    names: Option<String>,
    updates: mpsc::Receiver<String>,
    publish: &mut impl FnMut(io::Result<Event>) -> io::Result<()>,
) -> io::Result<()> {
    let (mut socket, model, mut delivery) = setup(remote, active, signals, names)?;
    if signals != Signals::Pane {
        publish(Ok(Event::Message(delivery.report())))?;
    }
    let mut resampler = Resampler::new(SampleRate::DECODE, SampleRate::SYNTH)
        .map_err(|_| io::ErrorKind::InvalidInput)?;
    let mut converted = Vec::new();
    let mut last = 0.0;
    let mut count = 0;
    let mut deadline = None;
    // Permit catch-up at four times real time. Never drain a backlog
    // into the listener in a single burst or sleep on the capture thread.
    let mut next_append = Instant::now();
    let mut confirmation_deadline = None;
    publish(Ok(Event::Ready(model)))?;
    'stream: while active.load(Ordering::Acquire) {
        if deadline.is_none() {
            if confirmation_deadline.is_some_and(|t| Instant::now() >= t) {
                // Never retry on this socket while an acknowledgement is outstanding.
                // Keep the microphone and the last confirmed subscription running.
                confirmation_deadline = None;
                delivery.reason =
                    "Still awaiting confirmation. Changes will apply on the next item.".into();
                let info = delivery.info.take();
                publish(Ok(Event::Message(delivery.report())))?;
                delivery.info = info;
            }
            if delivery.info.is_some()
                && delivery.pending.is_none()
                && let Ok(names) = updates.try_recv()
            {
                let mut requested = delivery.select(&names, false);
                if delivery.confirmed.iter().any(|name| name == "recognition") {
                    requested.push("recognition".into());
                }
                socket.subscribe(&requested.iter().map(String::as_str).collect::<Vec<_>>())?;
                delivery.pending = Some(requested);
                confirmation_deadline = Some(Instant::now() + Duration::from_secs(5));
            }
            match audio.recv_timeout(Duration::from_millis(100)) {
                Ok(block) if block.is_empty() => {
                    if count < (RATE / 10) as usize {
                        return Err(io::Error::other("Need at least 100 ms of speech"));
                    }
                    resampler.process_into(&[last], &mut converted);
                    if !converted.is_empty() {
                        append(&mut socket, &converted)?
                    }
                    socket.send(r#"{"type":"input_audio_buffer.commit"}"#)?;
                    deadline = Some(Instant::now() + Duration::from_secs(61));
                }
                Ok(block) => {
                    if signals != Signals::Pane {
                        let delay = next_append.saturating_duration_since(Instant::now());
                        if !delay.is_zero() {
                            std::thread::sleep(delay);
                        }
                        next_append = Instant::now()
                            + Duration::from_micros(block.len() as u64 * 1_000_000 / (4 * RATE));
                    }
                    last = block[block.len() - 1];
                    count += block.len();
                    resampler.process_into(&block, &mut converted);
                    if !converted.is_empty() {
                        append(&mut socket, &converted)?
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => (),
            }
        }
        for _ in 0..32 {
            if !active.load(Ordering::Acquire) {
                break 'stream;
            }
            if deadline.is_some_and(|t| Instant::now() >= t) {
                return Err(io::Error::other("Voicecore final timed out"));
            }
            let wait = if deadline.is_some() {
                Duration::from_millis(250)
            } else {
                Duration::ZERO
            };
            let Some(event) = frame(&mut socket, wait)? else {
                break;
            };
            if delivery.accept(&event)? {
                confirmation_deadline = None;
                publish(Ok(Event::Message(delivery.report())))?;
                continue;
            }
            if event.get("type").and_then(Json::str) == Some("error") {
                return Err(io::Error::other(
                    event
                        .get("error")
                        .and_then(|e| e.get("message"))
                        .and_then(Json::str)
                        .unwrap_or("Voicecore refused this request")
                        .to_owned(),
                ));
            }
            let done = event.get("type").and_then(Json::str)
                == Some("conversation.item.input_audio_transcription.completed");
            publish(Ok(Event::Message(event)))?;
            if done {
                let _ = socket.close();
                return Ok(());
            }
        }
    }
    if signals != Signals::Pane && count > 0 && deadline.is_none() {
        socket.send(r#"{"type":"input_audio_buffer.clear"}"#)?;
        let end = Instant::now() + Duration::from_millis(350);
        while Instant::now() < end {
            let Some(event) = read(&mut socket, end.saturating_duration_since(Instant::now()))?
            else {
                break;
            };
            if event.get("type").and_then(Json::str) == Some("input_audio_buffer.cleared") {
                break;
            }
        }
    }
    Ok(())
}
