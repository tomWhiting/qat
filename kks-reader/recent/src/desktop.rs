//! One capture per private AppKit control pipe. Rolling sessions and opted-in
//! foreground recovery send PCM. Offsets count captured 16 kHz samples.
use std::io::{self, IsTerminal, Read, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use kks_reader::json::Json;

mod gate;
mod output;
mod recovery;
pub use recovery::recover;

use crate::audio::Mic;
use crate::realtime::{Backend, Event, Live};
use crate::signals::{Item, replacements};
use crate::timeline::{History, RATE};

fn emit(kind: &str, text: &str, original: &str, level: u64) -> io::Result<()> {
    let mut line = String::new();
    Json::obj(vec![
        ("kind", Json::text(kind)),
        ("text", Json::text(text)),
        ("original", Json::text(original)),
        ("level", Json::int(level)),
    ])
    .write(&mut line);
    let mut out = io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
}

fn selection(input: &mut impl Read) -> io::Result<String> {
    let mut bytes = [0; 2];
    input.read_exact(&mut bytes)?;
    let size = u16::from_le_bytes(bytes) as usize;
    if !(1..=4096).contains(&size) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut list = vec![0; size];
    input.read_exact(&mut list)?;
    String::from_utf8(list).map_err(|_| io::ErrorKind::InvalidData.into())
}

pub fn run() -> io::Result<()> {
    if io::stdin().is_terminal() || io::stdout().is_terminal() {
        return Err(io::Error::other("Start dictation from the menu bar"));
    }
    let mut input = io::stdin();
    let mut byte = [0];
    input.read_exact(&mut byte)?;
    if byte == [b'a'] {
        if let Err(error) = Backend::configured().and_then(|backend| output::run(backend, input)) {
            emit("error", &error.to_string(), "", 0)?;
        }
        return Ok(());
    }
    let mode = match byte[0] {
        b'b' => CaptureMode::Rolling,
        b'w' => CaptureMode::WordTest,
        b'm' | b'v' => CaptureMode::Dictation,
        _ => return Ok(()),
    };
    let (stop, request) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("dictation-control".into())
        .spawn(move || {
            while input.read_exact(&mut byte).is_ok() {
                if byte == [b's'] {
                    let _ = stop.send(None);
                    break;
                }
                if byte != [b'c'] {
                    break;
                }
                let Ok(names) = selection(&mut input) else {
                    break;
                };
                if stop.send(Some(names)).is_err() {
                    break;
                }
            }
        })?;
    if byte == [b'v'] {
        if let Err(error) = gate::monitor(request) {
            emit("error", &error.to_string(), "", 0)?;
        }
        return Ok(());
    }
    let capture = || {
        let selected = std::env::var("KKS_VOICE_INPUT").ok();
        let device = Mic::named(selected.as_deref().filter(|s| !s.is_empty()))?;
        emit("device", device.name(), "", 0).map_err(|err| err.to_string())?;
        Ok(device)
    };
    if let Err(error) = Backend::configured()
        .and_then(|backend| dictate(request, backend, mode, capture, Mic::drain, emit))
    {
        emit("error", &error.to_string(), "", 0)?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum CaptureMode {
    Dictation,
    Rolling,
    WordTest,
}

fn dictate<Device>(
    control: mpsc::Receiver<Option<String>>,
    backend: Backend,
    mode: CaptureMode,
    open: impl Fn() -> Result<Device, String>,
    mut drain: impl FnMut(&mut Device, &mut History) -> Result<(), String>,
    mut emit: impl FnMut(&str, &str, &str, u64) -> io::Result<()>,
) -> io::Result<()> {
    let mut gate = gate::Gate::configured()?;
    let rolling = mode == CaptureMode::Rolling;
    let testing = mode == CaptureMode::WordTest;
    let limit = RATE * if testing { 60 } else { 3600 };
    let rules = if testing { Default::default() } else { replacements()? };
    if backend == Backend::Offline {
        return Err(io::Error::other("Select a Voicecore listener"));
    }
    let mut history = History::new(if rolling { 1 } else { 4 });
    let retain = mode == CaptureMode::Dictation
        && std::env::var_os("KKS_TAKE_AUDIO").as_deref() == Some(std::ffi::OsStr::new("1"));
    // Essential delivery skips voice references. A test has no history owner.
    let mut reduced = testing;
    let mut replayed_transcript = false;
    let mut replayed_overrun = false;
    let mut occupied = 0;
    let mut feed_after = Instant::now();
    let mut selection = testing.then(|| "text words".to_string());
    let mut generation = 0_u64;
    let mut voice = Live::selected(backend, 0, rolling, reduced, selection.clone())?;
    let mut item = Item::new(0);
    let mut mic: Option<Device> = None;
    let mut stopping = false;
    let mut prefix = String::new();
    let mut original = String::new();
    let mut meter = Instant::now();
    let mut delivered = 0;
    let mut audio_at = Instant::now();
    let mut silent = 0;
    let mut muted = false;
    let mut connecting = Instant::now();
    loop {
        let draining = stopping;
        // Capture signals no fd. Bound the wait to the same 40 ms as Recent.
        if !stopping {
            match control.recv_timeout(Duration::from_millis(40)) {
                Ok(None) => stopping = true,
                Ok(Some(names)) => {
                    selection = Some(names.clone());
                    if reduced || replayed_overrun || voice.sealed || !voice.change(names) {
                        emit("deferred", "Channel change saved for the next item.", "", 0)?;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
        if let Some(device) = &mut mic {
            let before = history.end;
            let drained = drain(device, &mut history);
            // Save each new foreground block before Voicecore can interrupt
            // this iteration. A failed drain can still contain a valid prefix.
            if retain && history.end > before {
                if before < history.first() {
                    return Err(io::Error::other("Audio expired"));
                }
                let bytes: Vec<_> = history
                    .range(before..history.end)
                    .flat_map(i16::to_le_bytes)
                    .collect();
                emit("pcm", &crate::realtime::encode(&bytes), "", before)?;
            }
            drained.map_err(io::Error::other)?;
            if history.end > before {
                audio_at = Instant::now();
            }
            if !stopping && audio_at.elapsed() >= Duration::from_secs(4) {
                return Err(io::Error::other(if delivered == 0 {
                    "No audio arrived · check the input device"
                } else {
                    "Microphone stopped delivering audio"
                }));
            }
            if delivered < history.first() {
                return Err(io::Error::other("Audio expired"));
            }
            if history.end > delivered
                && (delivered == 0
                    || stopping
                    || history.end >= limit
                    || meter.elapsed() >= Duration::from_millis(90))
            {
                let mut peak = 0;
                let mut bytes = Vec::new();
                if rolling {
                    bytes.reserve((history.end - delivered) as usize * 2);
                }
                for sample in history.range(delivered..history.end) {
                    peak = peak.max(u64::from(sample.unsigned_abs()));
                    if rolling {
                        bytes.extend_from_slice(&sample.to_le_bytes());
                    }
                }
                if rolling {
                    emit("pcm", &crate::realtime::encode(&bytes), "", delivered)?;
                }
                if delivered == 0 {
                    emit("listening", "", "", history.end)?;
                }
                silent = if peak == 0 {
                    silent + history.end - delivered
                } else {
                    0
                };
                if (silent >= RATE * 3) != muted {
                    muted = !muted;
                    emit("muted", "", "", u64::from(muted))?;
                }
                delivered = history.end;
                emit("level", "", "", peak)?;
                meter = Instant::now();
            }
        }
        if stopping {
            mic = None;
            // Do not ask the listener to commit a sub-100 ms tail, including
            // a tap just after rotation. Preserve all earlier completed items.
            if history.end - voice.base < RATE / 10 {
                return emit("final", &prefix, &original, history.end);
            }
        }
        history.expire();
        if history.end >= limit && !stopping {
            mic = None;
            stopping = true;
            emit("limit", "", "", history.end)?;
        }
        if voice.base < history.first() {
            return Err(io::Error::other("Voicecore fell behind"));
        }
        if !voice.ready && connecting.elapsed() > Duration::from_secs(20) {
            return Err(io::Error::other("Voicecore did not connect"));
        }
        if let Some(gate) = &mut gate {
            gate.update(&history, stopping, &mut emit)?;
        }
        item.end = voice.end(&history);
        // Once the mic is off, block on the decoder except when queued PCM
        // still needs to be handed over. The socket bounds its final drain.
        // On the stop transition, hand over the tail and commit immediately.
        // Subsequent passes still block while the listener drains.
        let mut wait = if draining {
            Duration::from_millis(40)
        } else {
            Duration::ZERO
        };
        loop {
            let event = match voice.events.recv_timeout(wait) {
                Ok(Err(error)) => {
                    match error.to_string().as_str() {
                        // Voicecore may reject a final window after delivering
                        // a draft. Replay the same item once, with the same
                        // service and channels, while its audio is still held.
                        "Missing or ambiguous selected transcript" if !replayed_transcript => {
                            replayed_transcript = true;
                        }
                        // Start a fresh reader at the item's original sample.
                        // A partial queue on the failed socket is never reused.
                        "audio overrun, recording incomplete" | "private measurement audio overrun"
                            if !replayed_overrun =>
                        {
                            replayed_overrun = true;
                        }
                        "measurement_failed" if !reduced => reduced = true,
                        reason @ ("no live slot available" | "private admission refused") => {
                            // Slots are claimed at first append. Delay only the
                            // append so capture and Stop remain responsive.
                            if occupied >= 5 {
                                let route = if backend == Backend::Remote {
                                    "Rocket Fish"
                                } else {
                                    "This Mac"
                                };
                                let cause = if reason == "no live slot available" {
                                    "all transcription slots busy"
                                } else {
                                    "couldn’t open a private transcription session"
                                };
                                return Err(io::Error::other(format!(
                                    "{route} · {cause}. Retry or change Transcription service."
                                )));
                            }
                            feed_after = Instant::now() + Duration::from_millis(150 << occupied);
                            occupied += 1;
                        }
                        _ => return Err(error),
                    }
                    let base = item.base;
                    history.words.retain(|word| word.start < base);
                    let (reason, channels) = if replayed_overrun {
                        ("Replaying buffered audio", Some("text".to_owned()))
                    } else {
                        ("", selection.clone())
                    };
                    emit("retry", reason, "", base)?;
                    generation += 1;
                    voice = Live::selected(backend, base, rolling, reduced || replayed_overrun, channels)?;
                    connecting = Instant::now();
                    item = Item::new(base);
                    break;
                }
                Ok(Ok(event)) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(_) => return Err(io::Error::other("Voicecore disconnected")),
            };
            wait = Duration::ZERO;
            match event {
                Event::Ready(model) => {
                    emit("model", &model, "", voice.base)?;
                    if !stopping && mic.is_none() {
                        mic = Some(open().map_err(io::Error::other)?);
                        audio_at = Instant::now();
                    }
                    voice.ready = true;
                }
                Event::Message(value) => {
                    if value.get("type").and_then(Json::str) == Some("kks.channels") {
                        // A refused change must not reappear on the next rotation.
                        if value
                            .get("reason")
                            .and_then(Json::str)
                            .is_some_and(|reason| !reason.is_empty())
                        {
                            if let Some(names) = value.get("confirmed").and_then(Json::arr) {
                                selection = Some(
                                    names
                                        .iter()
                                        .filter_map(Json::str)
                                        .collect::<Vec<_>>()
                                        .join(" "),
                                );
                            }
                        }
                        let mut json = String::new();
                        value.write(&mut json);
                        emit("channels", &json, "", voice.base)?;
                        continue;
                    }
                    item.accept(&value, voice.sealed, &mut history.words, &rules)
                        .map_err(io::Error::other)?;
                    if value.get("type").and_then(Json::str) == Some("voicecore.measurement_unavailable") {
                        let mut gap = String::new();
                        value.write(&mut gap);
                        emit("signal", &gap, "unavailable", item.base)?;
                        continue;
                    }
                    if value.get("type").and_then(Json::str) == Some("measurement") {
                        let channel = value.get("channel").and_then(Json::str).unwrap_or("");
                        if channel != "text" {
                            let data = value.get("data").ok_or(io::ErrorKind::InvalidData)?;
                            let summary = crate::signals::describe(channel, data);
                            let mut body = String::new();
                            if summary.is_empty() && !matches!(channel, "speakers" | "diarization")
                            {
                                data.write(&mut body);
                            }
                            let mut signal = String::new();
                            Json::obj(vec![
                                (
                                    "start",
                                    value
                                        .get("start")
                                        .cloned()
                                        .ok_or(io::ErrorKind::InvalidData)?,
                                ),
                                (
                                    "end",
                                    value
                                        .get("end")
                                        .cloned()
                                        .ok_or(io::ErrorKind::InvalidData)?,
                                ),
                                ("generation", Json::int(generation)),
                                ("model", value.get("model").cloned().unwrap_or(Json::Null)),
                                (
                                    "event_id",
                                    value.get("event_id").cloned().unwrap_or(Json::Null),
                                ),
                                (
                                    "item_id",
                                    value.get("item_id").cloned().unwrap_or(Json::Null),
                                ),
                                (
                                    "sequence",
                                    value.get("sequence").cloned().unwrap_or(Json::Null),
                                ),
                                (
                                    "sample_rate",
                                    value.get("sample_rate").cloned().unwrap_or(Json::Null),
                                ),
                                ("summary", Json::text(&summary)),
                                ("detail", Json::Str(body.chars().take(512).collect())),
                                ("data", data.clone()),
                            ])
                            .write(&mut signal);
                            emit("signal", &signal, channel, item.base)?;
                        }
                        continue;
                    }
                    if gate.as_ref().is_some_and(|g| g.muted(item.base..item.end)) {
                        item.text.clear();
                        item.raw.clear();
                        item.anchors.clear();
                        if !item.done {
                            continue;
                        }
                    }
                    let text = join(&prefix, &item.text);
                    let raw = join(&original, &item.raw);
                    if text.len() + raw.len() > 512 * 1024 {
                        return Err(io::Error::other("Dictation text limit reached"));
                    }
                    // Carry exact end times only. Distances from the right
                    // edge remain valid after prefixing a completed item.
                    if !rolling && !item.estimated && !item.anchors.is_empty() {
                        let mut timing = String::new();
                        let mut right = item.text.len();
                        let mut distance = 0;
                        for (range, _, end) in item.anchors.iter().rev().take(96) {
                            distance += item.text[range.end..right].encode_utf16().count();
                            right = range.end;
                            timing.push_str(&format!("{end}:{distance} "));
                        }
                        emit("alignment", &timing, "", item.base)?;
                    }
                    if item.done {
                        emit("segment", &item.text, &item.raw, item.end)?;
                        if stopping && item.end == history.end {
                            return emit("final", &text, &raw, 0);
                        }
                        if !rolling {
                            prefix = text;
                            original = raw;
                            emit("draft", &prefix, &original, 0)?;
                        }
                        occupied = 0;
                        replayed_transcript = false;
                        replayed_overrun = false;
                        generation += 1;
                        voice =
                            Live::selected(backend, item.end, rolling, reduced, selection.clone())?;
                        connecting = Instant::now();
                        item = Item::new(voice.base);
                        break;
                    }
                    if value.get("type").and_then(Json::str) == Some("voicecore.draft") {
                        emit("draft", &text, &raw, item.base)?;
                    }
                }
            }
        }
        if Instant::now() >= feed_after {
            let through = gate.as_ref().map_or(history.end, |g| g.ready(history.end, stopping));
            voice.feed_through(&history, !stopping, through, |at, samples| {
                if let Some(gate) = &gate { gate.mask(at, samples); }
            }).map_err(io::Error::other)?;
        }
    }
}

fn join(left: &str, right: &str) -> String {
    let space = if left.is_empty() || right.is_empty() {
        ""
    } else {
        " "
    };
    format!("{left}{space}{right}")
}

#[cfg(test)]
mod replay;
