//! One capture per private AppKit control pipe. Only an explicit rolling
//! session sends PCM to the host. Offsets always count captured 16 kHz samples.
use std::io::{self, IsTerminal, Read, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use kks_reader::json::Json;

mod output;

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
    ]).write(&mut line);
    let mut out = io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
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
    let rolling = byte == [b'b'];
    if !rolling && byte != [b'm'] { return Ok(()) }
    let (stop, request) = mpsc::sync_channel(1);
    std::thread::Builder::new().name("dictation-control".into()).spawn(move || {
        if input.read_exact(&mut byte).is_ok() && byte == [b's'] {
            let _ = stop.send(());
        }
    })?;
    let capture = || {
        let selected = std::env::var("KKS_VOICE_INPUT").ok();
        let device = Mic::named(selected.as_deref().filter(|s| !s.is_empty()))?;
        emit("device", device.name(), "", 0).map_err(|err| err.to_string())?;
        Ok(device)
    };
    if let Err(error) = Backend::configured().and_then(|backend|
        dictate(request, backend, rolling, capture, Mic::drain, emit)) {
        emit("error", &error.to_string(), "", 0)?;
    }
    Ok(())
}

fn dictate<Device>(
    control: mpsc::Receiver<()>,
    backend: Backend,
    rolling: bool,
    open: impl Fn() -> Result<Device, String>,
    mut drain: impl FnMut(&mut Device, &mut History) -> Result<(), String>,
    mut emit: impl FnMut(&str, &str, &str, u64) -> io::Result<()>,
) -> io::Result<()> {
    let rules = replacements()?;
    if backend == Backend::Offline {
        return Err(io::Error::other("Select a Voicecore listener"));
    }
    let mut history = History::new(if rolling { 1 } else { 4 });
    let mut reduced = false;
    let mut occupied = 0;
    let mut feed_after = Instant::now();
    let mut voice = Live::desktop(backend, 0, rolling, reduced)?;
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
        // Capture signals no fd. Bound the wait to the same 40 ms as Recent.
        if !stopping {
            match control.recv_timeout(Duration::from_millis(40)) {
                Ok(()) => stopping = true,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
        if let Some(device) = &mut mic {
            let before = history.end;
            drain(device, &mut history).map_err(io::Error::other)?;
            if history.end > before { audio_at = Instant::now(); }
            if !stopping && audio_at.elapsed() >= Duration::from_secs(4) {
                return Err(io::Error::other(if delivered == 0 {
                    "No audio arrived · check the input device"
                } else { "Microphone stopped delivering audio" }));
            }
            if delivered < history.first() { return Err(io::Error::other("Audio expired")); }
            if history.end > delivered && (delivered == 0 || stopping || history.end >= RATE * 3600 || meter.elapsed() >= Duration::from_millis(90)) {
                let mut peak = 0;
                let mut bytes = Vec::new();
                if rolling { bytes.reserve((history.end - delivered) as usize * 2); }
                for sample in history.range(delivered..history.end) {
                    peak = peak.max(u64::from(sample.unsigned_abs()));
                    if rolling { bytes.extend_from_slice(&sample.to_le_bytes()); }
                }
                if rolling {
                    emit("pcm", &crate::realtime::encode(&bytes), "", delivered)?;
                }
                if delivered == 0 { emit("listening", "", "", history.end)?; }
                silent = if peak == 0 { silent + history.end - delivered } else { 0 };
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
        if history.end >= RATE * 3600 && !stopping {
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
        item.end = voice.end(&history);
        // Once the mic is off, block on the decoder except when queued PCM
        // still needs to be handed over. The socket bounds its final drain.
        let mut wait = if stopping { Duration::from_millis(40) } else { Duration::ZERO };
        loop {
            let event = match voice.events.recv_timeout(wait) {
                Ok(Err(error)) if (occupied < 5 && error.to_string() == "no live slot available")
                    || (!reduced && error.to_string() == "measurement_failed") => {
                    // The service claims the device slot at first append, after
                    // setup. A cancelled take may still be releasing it. Delay
                    // only the next append, keeping capture and Stop responsive.
                    if error.to_string() == "no live slot available" {
                        feed_after = Instant::now() + Duration::from_millis(150 << occupied);
                        occupied += 1;
                    } else {
                        reduced = true;
                    }
                    let base = item.base;
                    history.words.retain(|word| word.start < base);
                    emit("retry", "", "", base)?;
                    voice = Live::desktop(backend, base, rolling, reduced)?;
                    connecting = Instant::now();
                    item = Item::new(base);
                    break;
                }
                Ok(result) => result?,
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
                    item.accept(&value, voice.sealed, &mut history.words, &rules)
                        .map_err(io::Error::other)?;
                    if value.get("type").and_then(Json::str) == Some("measurement") {
                        let channel = value.get("channel").and_then(Json::str).unwrap_or("");
                        if channel != "text" {
                            let data = value.get("data").ok_or(io::ErrorKind::InvalidData)?;
                            let summary = crate::signals::describe(channel, data);
                            let mut body = String::new();
                            if summary.is_empty() && !matches!(channel, "speakers" | "diarization") {
                                data.write(&mut body);
                            }
                            let mut signal = String::new();
                            Json::obj(vec![
                                ("start", value.get("start").cloned().ok_or(io::ErrorKind::InvalidData)?),
                                ("end", value.get("end").cloned().ok_or(io::ErrorKind::InvalidData)?),
                                ("summary", Json::text(&summary)),
                                ("detail", Json::Str(body.chars().take(512).collect())),
                                ("data", data.clone()),
                            ]).write(&mut signal);
                            emit("signal", &signal, channel, item.base)?;
                        }
                        continue
                    }
                    let text = join(&prefix, &item.text);
                    let raw = join(&original, &item.raw);
                    if text.len() + raw.len() > 512 * 1024 {
                        return Err(io::Error::other("Dictation text limit reached"));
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
                        voice = Live::desktop(backend, item.end, rolling, reduced)?;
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
            voice.feed(&history, !stopping).map_err(io::Error::other)?;
        }
    }
}

fn join(left: &str, right: &str) -> String {
    let space = if left.is_empty() || right.is_empty() { "" } else { " " };
    format!("{left}{space}{right}")
}

#[cfg(test)]
mod replay;
