//! Local decisions use the same 16 kHz clock as History. Only the outgoing
//! copy is muted. Preserve the original for recovery and the timeline.
use super::{History, Mic, emit};
use kks_reader::json::Json;
use std::{
    collections::VecDeque,
    io,
    ops::Range,
    sync::mpsc,
    time::{Duration, Instant},
};
use voicecore::audio::SampleRate;
use voicecore::ears::{
    EarsConfig, NeuralSpeechDetector, NeuralVadConfig, OnnxRuntime, SpeechDetector, VadMode,
    WebRtcSpeechDetector,
    cradle::{ModelFile, Runtime},
};

struct Detector {
    web: Option<WebRtcSpeechDetector>,
    neural: Option<Box<NeuralSpeechDetector>>,
    require_both: bool,
    previous: (bool, bool),
}

const HOP: u64 = 320;

pub(super) struct Gate {
    detector: Detector,
    before: u64,
    after: u64,
    suppress: bool,
    next: u64,
    voiced: VecDeque<Range<u64>>,
    reported: u64,
    peaks: Vec<u16>,
}

impl Gate {
    pub(super) fn configured() -> io::Result<Option<Self>> {
        let Ok(settings) = std::env::var("KKS_GATE") else {
            return Ok(None);
        };
        Self::new(&Json::parse(&settings).map_err(io::Error::other)?).map(Some)
    }
    fn new(j: &Json) -> io::Result<Self> {
        let number = |key: &str, lo: f64, hi: f64| {
            j.get(key)
                .and_then(Json::num)
                .filter(|x| (lo..=hi).contains(x))
                .ok_or_else(|| io::Error::other(format!("Invalid VAD setting: {key}")))
        };
        let field = |key: &str| {
            j.get(key)
                .and_then(Json::str)
                .filter(|x| !x.is_empty())
                .ok_or_else(|| io::Error::other(format!("Missing VAD setting: {key}")))
        };
        let engine = field("engine")?;
        if !matches!(engine, "WebRTC" | "Silero" | "Both") {
            return Err(io::Error::other("Unknown speech detector"));
        }
        let web = if engine != "Silero" {
            let config = EarsConfig {
                noise_margin: number("margin", 1., 10.)? as f32,
                floor_follow: number("follow", 0.001, 1.)? as f32,
                floor_rise: number("rise", 1., 1.5)? as f32,
                ..Default::default()
            };
            let mode = match j.get("mode").and_then(Json::u64) {
                Some(0) => VadMode::Quality,
                Some(1) => VadMode::LowBitrate,
                Some(2) => VadMode::Aggressive,
                Some(3) => VadMode::VeryAggressive,
                _ => return Err(io::Error::other("Unknown WebRTC mode")),
            };
            Some(
                WebRtcSpeechDetector::new(SampleRate::DECODE, mode, &config)
                    .map_err(io::Error::other)?,
            )
        } else {
            None
        };
        let neural = if engine != "WebRTC" {
            let model = ModelFile {
                path: field("model")?.into(),
                sha256: [
                    0x26, 0x23, 0xa2, 0x95, 0x3f, 0x6f, 0xf3, 0xd2, 0xc1, 0xe6, 0x17, 0x40, 0xc6,
                    0xcd, 0xb7, 0x16, 0x81, 0x33, 0x47, 0x9b, 0x26, 0x7d, 0xfe, 0xf1, 0x14, 0xa4,
                    0xa3, 0xcc, 0x5b, 0xdd, 0x78, 0x8f,
                ],
            };
            let config = NeuralVadConfig {
                name: "Silero VAD v5.1".into(),
                model,
                source: concat!(
                    "https://raw.githubusercontent.com/snakers4/silero-vad/",
                    "84768cefdf5a3852400e9d8237f7315d14b64a08/src/silero_vad/data/silero_vad.onnx"
                )
                .into(),
                model_bytes: 2_327_524,
                sample_rate: 16_000,
                window_samples: 512,
                runtime: Runtime::Cpu,
                threads: 1,
                resident_bytes: 64 << 20,
                on_threshold: number("on", 0.01, 1.)? as f32,
                off_threshold: number("off", 0., 0.99)? as f32,
                hangover_hops: number("hang", 0., 30.)? as u32,
            };
            let runtime = OnnxRuntime {
                library: field("library")?.into(),
            };
            Some(Box::new(
                NeuralSpeechDetector::load(config, &runtime)
                    .map_err(|e| io::Error::other(e.to_string()))?,
            ))
        } else {
            None
        };
        let detector = Detector {
            web,
            neural,
            require_both: engine == "Both"
                && j.get("requireBoth").and_then(Json::bool) == Some(true),
            previous: (false, false),
        };
        Ok(Self {
            detector,
            before: 16 * number("before", 0., 600.)? as u64,
            after: 16 * number("after", 0., 1500.)? as u64,
            suppress: j.get("suppress").and_then(Json::bool) == Some(true),
            next: 0,
            voiced: VecDeque::new(),
            reported: 0,
            peaks: Vec::with_capacity(5),
        })
    }

    pub(super) fn update(
        &mut self,
        h: &History,
        stop: bool,
        mut report: impl FnMut(&str, &str, &str, u64) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.next < h.first() {
            return Err(io::Error::other("Detector fell behind"));
        }
        while self.voiced.front().is_some_and(|r| r.end <= h.first()) {
            self.voiced.pop_front();
        }
        let mut samples = [0f32; HOP as usize];
        while self.next + HOP <= h.end || (stop && self.next < h.end) {
            let end = (self.next + HOP).min(h.end);
            samples.fill(0.);
            for (dst, src) in samples.iter_mut().zip(h.range(self.next..end)) {
                *dst = f32::from(src) / 32768.;
            }
            // Always advance both stateful detectors, even when the first
            // has already decided the outcome for the combined gate.
            let det = &mut self.detector;
            let (web, threshold, raw) = if let Some(d) = &mut det.web {
                let voice = d
                    .is_speech(&samples)
                    .map_err(|e| io::Error::other(e.to_string()))?;
                let (raw, _, threshold) = d.evidence().unwrap_or_default();
                (voice, threshold as f32, raw)
            } else {
                (false, 0., false)
            };
            let (silero, prob) = if let Some(d) = &mut det.neural {
                let voice = d
                    .read_hop(&samples)
                    .map_err(|e| io::Error::other(e.to_string()))?;
                (voice, d.probability().unwrap_or_default())
            } else {
                (false, -1.)
            };
            let speech = if det.require_both {
                web && silero
            } else {
                web || silero
            };
            if speech {
                let start = self.next.saturating_sub(self.before);
                if let Some(last) = self.voiced.back_mut().filter(|r| r.end >= start) {
                    last.end = end + self.after;
                } else {
                    self.voiced.push_back(start..end + self.after);
                }
            }
            self.peaks.push(samples.iter().map(|s| (s.abs()*32768.) as u16).max().unwrap_or(0));
            self.next = end;
            if (web, silero) != det.previous
                || end - self.reported >= 1600
                || (stop && end == h.end)
            {
                let rms = (samples.iter().map(|s| s * s).sum::<f32>() / HOP as f32).sqrt();
                let peaks = &self.peaks;
                let line = format!(
                    r#"{{"speech":{speech},"level":{rms},"threshold":{threshold},"probability":{prob},"raw":{raw},"web":{web},"silero":{silero},"peaks":{peaks:?}}}"#
                );
                report(
                    "gate",
                    &line,
                    if det.neural.is_none() {
                        "WebRTC"
                    } else if det.web.is_none() {
                        "Silero"
                    } else {
                        "Both"
                    },
                    end,
                )?;
                self.peaks.clear();
                self.reported = end;
            }
            det.previous = (web, silero);
        }
        Ok(())
    }

    pub(super) fn ready(&self, end: u64, stop: bool) -> u64 {
        if stop || !self.suppress {
            return end;
        }
        self.next.saturating_sub(self.before).min(end)
    }

    // Even an all-zero item can elicit invented text from a decoder.
    // Reject only if the outgoing copy contains no admitted interval at all.
    pub(super) fn muted(&self, span: Range<u64>) -> bool {
        if !self.suppress || span.is_empty() {
            return false;
        }
        let i = self.voiced.partition_point(|r| r.end <= span.start);
        self.voiced.get(i).is_none_or(|r| r.start >= span.end)
    }

    pub(super) fn mask(&self, at: u64, block: &mut [f32]) {
        if !self.suppress {
            return;
        }
        let mut i = self.voiced.partition_point(|r| r.end <= at);
        for (offset, s) in block.iter_mut().enumerate() {
            let t = at + offset as u64;
            while self.voiced.get(i).is_some_and(|r| t >= r.end) {
                i += 1;
            }
            if !self.voiced.get(i).is_some_and(|r| r.contains(&t)) {
                *s = 0.;
            }
        }
    }
}

// Explicit local preview. No socket, recording, transcription or PCM output.
pub(super) fn monitor(control: mpsc::Receiver<Option<String>>) -> io::Result<()> {
    let mut gate = Gate::configured()?.ok_or_else(|| io::Error::other("Select a detector"))?;
    let selected = std::env::var("KKS_VOICE_INPUT").ok();
    let mut device =
        Mic::named(selected.as_deref().filter(|s| !s.is_empty())).map_err(io::Error::other)?;
    let mut history = History::new(1);
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(60) {
        match control.recv_timeout(Duration::from_millis(35)) {
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            _ => return Ok(()),
        }
        device.drain(&mut history).map_err(io::Error::other)?;
        gate.update(&history, false, emit)?;
    }
    emit("monitorDone", "", "", 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_settings() {
        for config in [
            r#"{"engine":"WebRTC","mode":4,"margin":2,"rise":1.02,"follow":0.05}"#,
            r#"{"engine":"Silero","model":"missing","library":"missing","on":0.3,"off":0.8,"hang":3}"#,
        ] {
            assert!(Gate::new(&Json::parse(config).unwrap()).is_err());
        }
    }
    #[test]
    #[ignore = "run research/dictation-speech.sh with the installed app"]
    fn voiced_then_quiet() {
        let settings = std::env::var("KKS_GATE").expect("run research/dictation-speech.sh");
        let settings = Json::parse(&settings).unwrap();
        let bytes = super::super::replay::garden_bytes();
        assert_eq!(&bytes[22..28], &[1, 0, 128, 62, 0, 0]);
        assert_eq!(&bytes[34..36], &[16, 0]);
        let mut pos = 12;
        while &bytes[pos..pos + 4] != b"data" {
            let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
            pos += 8 + len.next_multiple_of(2);
        }
        let pcm = &bytes[pos + 8..];
        let mut input = vec![0.0001; 16000];
        input.extend(
            pcm.chunks_exact(2)
                .map(|p| f32::from(i16::from_le_bytes([p[0], p[1]])) / 32768.),
        );
        input.extend(vec![0.0001; 32017]);
        let mut single = Vec::new();
        for (engine, strict) in [
            ("WebRTC", false),
            ("Silero", false),
            ("Both", false),
            ("Both", true),
        ] {
            // Use the desktop's actual settings and paths, varying only detector choice.
            let mut config = settings.clone();
            let Json::Obj(ref mut fields) = config else { panic!("expected gate settings") };
            for (key, value) in fields {
                match key.as_str() {
                    "engine" => *value = Json::Str(engine.into()),
                    "requireBoth" => *value = Json::Bool(strict),
                    _ => {}
                }
            }
            let mut g = Gate::new(&config).unwrap();
            let mut h = History::new(1);
            let mut sent = vec![];
            let mut decisions = vec![];
            for part in input.chunks(937) {
                h.push(part, Instant::now(), std::time::SystemTime::now());
                let stop = h.end == input.len() as u64;
                g.update(&h, stop, |kind, line, label, at| {
                    assert_eq!(kind, "gate");
                    assert_eq!(label, engine);
                    let json = Json::parse(line).unwrap();
                    let accepted = json.get("speech").unwrap().bool().unwrap();
                    if engine == "Both" {
                        let web = json.get("web").unwrap().bool().unwrap();
                        let neural = json.get("silero").unwrap().bool().unwrap();
                        assert_eq!(accepted, if strict { web && neural } else { web || neural });
                        assert!(json.get("probability").unwrap().num().unwrap() >= 0.);
                    }
                    decisions.push((at, accepted));
                    Ok(())
                })
                .unwrap();
                let at = sent.len() as u64;
                let mut next = h.floats(at..g.ready(h.end, stop));
                g.mask(at, &mut next);
                sent.extend(next);
            }
            let intervals: Vec<_> = (0..h.end)
                .step_by(HOP as usize)
                .map(|start| {
                    decisions
                        .iter()
                        .rev()
                        .find(|(end, _)| *end <= (start + HOP).min(h.end))
                        .is_some_and(|(_, x)| *x)
                })
                .collect();
            if engine == "Both" {
                let a: &Vec<bool> = &single[0];
                let b: &Vec<bool> = &single[1];
                assert_ne!(a, b);
                for ((web, silero), result) in a.iter().zip(b).zip(intervals) {
                    assert_eq!(
                        result,
                        if strict {
                            *web && *silero
                        } else {
                            *web || *silero
                        }
                    );
                }
            } else {
                single.push(intervals);
            }
            assert_eq!(sent.len(), input.len());
            assert!(g.muted(0..8000));
            assert!(!g.muted(0..h.end));
            assert!(g.muted(h.end - 8000..h.end));
            g.suppress = false;
            assert!(!g.muted(0..8000));
            g.suppress = true;
            let mut replay = h.floats(0..h.end);
            assert_ne!(*replay.last().unwrap(), 0.);
            g.mask(0, &mut replay);
            assert_eq!(sent, replay);
            assert!(
                sent[16000..sent.len() - 32017]
                    .iter()
                    .any(|x| x.abs() > 0.01)
            );
            assert!(sent[sent.len() - 8000..].iter().all(|x| *x == 0.));
            assert!(decisions.iter().any(|(_, speech)| *speech));
            assert_eq!(decisions.last(), Some(&(h.end, false)));
            println!(
                "{engine} · {} samples, {} reports, {} speech spans",
                sent.len(),
                decisions.len(),
                g.voiced.len()
            );
        }
    }
}
