//! One transcription revision and a bounded signal history per Voicecore item.
//! Absolute positions here are always on History's 16 kHz clock.
use std::collections::VecDeque;
use std::io;
use std::ops::Range;
use std::path::PathBuf;

use kks_reader::json::Json;
use voicecore::Word;
use voicecore::ears::transcribe::Substitutions;

use crate::timeline::RATE;

pub fn replacements() -> io::Result<Substitutions> {
    let custom = std::env::var_os("KKS_REPLACEMENTS").map(PathBuf::from);
    let default = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .map(|p| p.join("kks-reader/replacements"));
    let Some(path) = custom.clone().or(default) else { return Ok(Substitutions::default()) };
    if custom.is_none() && !path.try_exists()? { return Ok(Substitutions::default()) }
    let text = std::fs::read_to_string(path)?;
    Substitutions::parse(&text).map_err(io::Error::other)
}

struct Signal {
    channel: String,
    start: u64,
    end: u64,
    summary: String,
    detail: String,
}

#[derive(Default)]
pub struct Item {
    pub base: u64,
    pub end: u64,
    pub model: String,
    pub raw: String,
    pub text: String,
    pub done: bool,
    pub estimated: bool,
    pub anchors: Vec<(Range<usize>, u64, u64)>,
    id: Option<String>,
    committed: bool,
    sequence: u64,
    signals: VecDeque<Signal>,
    hide_emotion: bool,
}

fn string<'a>(v: &'a Json, key: &str) -> Result<&'a str, String> {
    v.get(key).and_then(Json::str).ok_or_else(|| format!("Missing Voicecore {key}"))
}

fn number(v: &Json, key: &str) -> Result<u64, String> {
    v.get(key).and_then(Json::u64).ok_or_else(|| format!("Missing Voicecore {key}"))
}

pub(crate) fn describe(channel: &str, data: &Json) -> String {
    match channel {
        "activity" => if data.get("speaking").and_then(Json::bool) == Some(true) {
            "Speaking".into()
        } else { "Quiet".into() },
        "prosody" => {
            let mut parts = Vec::new();
            for (field, scale, unit) in [("pitch_hz", 1., "Hz"), ("energy_db", 1., "dB"), ("rate_wps", 60., "wpm")] {
                if let Some(v) = data.get(field).and_then(Json::num) {
                    parts.push(format!("{:.0} {unit}", v * scale));
                }
            }
            parts.join(" · ")
        }
        "emotions" => data.get("readings").and_then(Json::arr).unwrap_or_default().iter()
            .flat_map(|r| r.get("scores").and_then(Json::arr).unwrap_or_default())
            .filter_map(|v| Some((v.get("value")?.num()?, v.get("label")?.str()?)))
            .max_by(|a,b| a.0.total_cmp(&b.0)).map_or_else(|| "—".into(),
                |(score,label)| format!("{label}? ({score:.2})")),
        "sounds" => data.get("output").and_then(|v| v.get("Sounds"))
            .and_then(Json::arr).and_then(|a| a.last()).and_then(|v| v.get("label"))
            .and_then(Json::str).unwrap_or("—").into(),
        "turns" => {
            if let Some(t) = data.get("turns").and_then(Json::arr).and_then(|a| a.last()) {
                if let Some(cluster) = t.get("speaker").and_then(|s| s.get("cluster")).and_then(Json::u64) {
                    return format!("Speaker {} · {}", cluster + 1, string(data,"coverage").unwrap_or(""));
                }
            }
            string(data,"kind").unwrap_or("—").into()
        }
        "voice_tracks" => data.get("track").and_then(Json::u64)
            .map_or_else(|| "Unassigned".into(), |n| format!("Track {n}")),
        "recognition" => string(data, "name").unwrap_or("Unassigned").into(),
        "words" => format!("{} words", data.arr().map_or(0, <[Json]>::len)),
        _ => String::new(),
    }
}

impl Item {
    pub fn new(base: u64) -> Self {
        Self { base, end: base, ..Self::default() }
    }

    pub fn revise(&mut self, rules: &Substitutions, words: &VecDeque<Word>) {
        self.text = rules.apply(&self.raw);
        self.align(words, rules);
    }

    // A changed phrase inherits the interval of the originals it replaced.
    // Never search ahead for a familiar spelling after the streams diverge.
    fn align(&mut self, words: &VecDeque<Word>, rules: &Substitutions) {
        self.anchors.clear();
        let from = words.partition_point(|w| w.start < self.base);
        let mut timed: Vec<_> = words.range(from..).take_while(|w| w.start < self.end)
            .filter(|w| w.end <= self.end).cloned().collect();
        if self.raw != self.text {
            // The socket carries prosody separately. There is no pitch
            // series here and we consume only the resulting time spans.
            rules.apply_words(&mut timed, &mut voicecore::ears::PitchFrames::with_capacity(0));
        }
        let mut offset = 0;
        for word in timed {
            let rest = self.text[offset..].trim_start();
            let start = self.text.len() - rest.len();
            let Some(tail) = rest.strip_prefix(word.text.trim()) else { break };
            if !tail.is_empty() && !tail.starts_with(char::is_whitespace) { break }
            offset = self.text.len() - tail.len();
            self.anchors.push((start..offset, word.start, word.end));
        }
    }

    pub fn dismiss(&mut self) {
        self.hide_emotion = true;
        self.signals.retain(|s| !matches!(s.channel.as_str(), "emotions" | "mood" | "scores"));
    }

    pub fn accept(&mut self, event: &Json, sealed: bool, words: &mut VecDeque<Word>,
                  rules: &Substitutions) -> Result<(), String> {
        let id = string(event, "item_id")?;
        if id.is_empty() || self.id.get_or_insert_with(|| id.to_owned()) != id || self.done {
            return Err("Unexpected Voicecore item".into());
        }
        match string(event, "type")? {
            "input_audio_buffer.committed" if sealed && !self.committed => self.committed = true,
            "voicecore.draft" | "conversation.item.input_audio_transcription.completed" => {
                let done = string(event, "type")? != "voicecore.draft";
                let text = string(event, "transcript")?;
                if done && !self.committed { return Err("Missing Voicecore commit".into()) }
                if done && text.trim().is_empty() && !self.raw.trim().is_empty() {
                    return Err("Empty final · kept draft".into());
                }
                self.raw = text.to_owned();
                self.revise(rules, words);
                self.done = done;
            }
            // Supplementary reader gaps carry no measurement sequence number.
            "voicecore.measurement_unavailable" => {
                let start = self.base.checked_add(number(event, "start")?).ok_or("Invalid gap time")?;
                let end = self.base.checked_add(number(event, "end")?).ok_or("Invalid gap time")?;
                if number(event, "sample_rate")? != RATE || start > end {
                    return Err("Invalid Voicecore gap clock".into());
                }
                let reader = string(event, "reader")?;
                let status = string(event, "status")?;
                if self.signals.len() == 512 { self.signals.pop_front(); }
                self.signals.push_back(Signal {
                    channel: "unavailable".into(), start, end,
                    summary: format!("{reader} · {status}"), detail: String::new(),
                });
            }
            "measurement" => {
                self.measure(event, words)?;
                if string(event, "channel")? == "words" { self.align(words, rules); }
            }
            _ => return Err("Unexpected Voicecore event".into()),
        }
        Ok(())
    }

    fn measure(&mut self, event: &Json, words: &mut VecDeque<Word>) -> Result<(), String> {
        if number(event, "sequence")? != self.sequence || number(event, "sample_rate")? != RATE {
            return Err("Voicecore signal gap or clock change".into());
        }
        self.sequence += 1;
        let channel = string(event, "channel")?;
        if channel == "text" || (self.hide_emotion && matches!(channel,"emotions" | "mood" | "scores")) {
            return Ok(());
        }
        let data = event.get("data").ok_or("Missing measurement data")?;
        let start = self.base.checked_add(number(event, "start")?).ok_or("Invalid signal time")?;
        let end = self.base.checked_add(number(event, "end")?).ok_or("Invalid signal time")?;
        if start > end { return Err("Reversed signal time".into()); }
        if channel == "words" {
            for word in data.arr().ok_or("Invalid word measurement")? {
                // Word times already include the offset of the decoder window.
                let lo = self.base.checked_add(number(word, "start")?).ok_or("Invalid signal time")?;
                let hi = self.base.checked_add(number(word, "end")?).ok_or("Invalid signal time")?;
                let text = string(word, "text")?;
                if lo >= hi || hi > self.end || text.trim().is_empty() {
                    self.estimated = true;
                    continue;
                }
                self.estimated |= word.get("estimated").and_then(Json::bool) != Some(false);
                let index = words.partition_point(|w| w.start < lo);
                let observed = Word {
                    text: text.to_owned(), start: lo, end: hi, pitch_hz: None, rate_wps: 0.0,
                };
                if index < words.len() && words[index].start == lo && words[index].end == hi {
                    words[index] = observed;
                } else {
                    words.insert(index, observed);
                }
            }
        }
        // Retain recent ranges for scrubbing. Keep only the latest detail per
        // channel. No raw measurements enter the session store.
        let mut detail = String::new();
        data.write(&mut detail);
        if let Some(prev) = self.signals.iter_mut().rev().find(|s| s.channel == channel) {
            prev.detail = String::new();
        }
        if self.signals.len() == 512 { self.signals.pop_front(); }
        self.signals.push_back(Signal {
            channel: channel.to_owned(), start, end,
            summary: describe(channel, data).chars().take(96).collect(),
            detail: detail.chars().take(2048).collect(),
        });
        Ok(())
    }

    pub fn inspect(&self, at: u64, page: usize) -> String {
        let mut views: Vec<&Signal> = Vec::new();
        for s in self.signals.iter().rev().filter(|s| s.start <= at) {
            if !views.iter().any(|old| old.channel == s.channel) { views.push(s) }
        }
        views.sort_by_key(|s| s.channel.as_str());
        let mut body = format!("{}\n", self.model);
        let mut add = |s: &Signal, detail: bool| {
            let from = (s.start - self.base) as f64 / RATE as f64;
            let to = (s.end - self.base) as f64 / RATE as f64;
            body.push_str(&format!("{} {from:.2}–{to:.2}s  {}\n", s.channel, s.summary));
            if detail { body.push_str(&s.detail); }
        };
        match page % (views.len()+1) {
            0 => for s in views { add(s, false); },
            i => add(views[i-1], true),
        }
        body
    }
}
