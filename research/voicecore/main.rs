//! In-process generated-signal caller. Marker, Region, Pulse and admission
//! fixtures adapted from Voicecore tests/independent_speech.rs at fe53069f
//! plus its local speech changes. No audio device, model files or service.
#![forbid(unsafe_code)]
#![deny(warnings)]
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::error::Error;
use std::num::NonZeroUsize;
use std::sync::Arc;
use tokio::sync::mpsc;
use voicecore::audio::SampleRate;
use voicecore::ears::cradle::{
    Arrival, AudioWindow, Bounds, Clear, CradleConfig, Family, Input, InputKind, Kind, LoadError,
    Output, QueuePolicy, Reader, ReaderConfig, ReaderError, ReaderInfo, Runtime, WordTime,
};
use voicecore::ears::{Coverage, EarsConfig, Hearing, Identity, SpeechDetector, Window};
use voicecore::mouth::{
    Admission, Request, Slot, SpeedRange, Synth, SynthError, Timings, Voice, VoiceBounds,
    VoiceInfo, is_punctuation, words_and_punct,
};
use voicecore::speech::{Ending, RenderConfig, Renderer, Wording, recognise};

/// A marker lasts one 20 ms hop at the recognition clock.
const HOP: usize = 320;

/// No devices or model output needed to recognise this generated signal.
struct Marker;

impl SpeechDetector for Marker {
    fn is_speech(&mut self, hop: &[f32]) -> Result<bool, ReaderError> {
        Ok(hop.iter().any(|sample| sample.abs() > 0.1))
    }
}

/// Decode an audible region by its sample boundaries, independent of chunking.
struct Region(ReaderInfo);

impl Reader for Region {
    fn info(&self) -> &ReaderInfo {
        &self.0
    }

    fn resident_bytes(&self) -> u64 {
        (size_of::<Self>() + self.0.name.capacity() + self.0.version.capacity()) as u64
    }

    fn reset(&mut self, _: Clear) -> Result<(), ReaderError> {
        Ok(())
    }

    fn read(&mut self, input: Input<'_>) -> Result<Option<Output>, ReaderError> {
        let Input::Window(window) = input else {
            return Err(ReaderError("the marker needs audio".to_owned()));
        };
        let audible = |sample: &f32| sample.abs() > 0.2;
        let Some(start) = window.audio.iter().position(audible) else {
            return Ok(None);
        };
        let end = window
            .audio
            .iter()
            .rposition(audible)
            .ok_or_else(|| ReaderError("the marker has no end".to_owned()))?;
        let word = WordTime {
            text: "marker",
            start: window.at + start as u64,
            end: window.at + end as u64 + 1,
            confidence: Some(0.75),
            estimated: false,
        };
        Ok(Some(Output::Words(std::iter::once(word).collect())))
    }
}

/// Declaration and calibration for one local reader. Wall time is not under test.
fn input() -> (EarsConfig, AudioWindow) {
    let mut config = EarsConfig::default();
    config.live.bounds.ms_per_audio_second = f64::MAX;
    config.live.bounds.load_ms = f64::MAX;
    let limits = Bounds {
        resident_bytes: 256 * 1024 * 1024,
        ms_per_audio_second: f64::MAX,
        load_ms: f64::MAX,
        lag_ms: 5000.0,
    };
    let reader = ReaderConfig {
        name: "region".to_owned(),
        enabled: true,
        input: InputKind::Window,
        output: Kind::Words,
        model: None,
        family: Family::EncoderDecoder,
        companions: Vec::new(),
        runtime: Runtime::Cpu,
        max_window_samples: config.window_max_ms as usize * 16 + HOP,
        max_prompt_bytes: 1200,
        max_output_bytes: 1024,
        arrival: Some(Arrival {
            min_advance_ms: 250.0,
            burst: 2,
        }),
        queue_capacity: 64,
        queue_policy: QueuePolicy::NeverDrop,
        bounds: limits,
    };
    config.live.words = Some(reader.name.clone());
    config.cradle = CradleConfig {
        readers: vec![reader],
        total: Some(Bounds {
            resident_bytes: 2 * 1024 * 1024 * 1024,
            ..limits
        }),
    };
    let window = Window {
        audio: &[0.25; HOP],
        rate: SampleRate::DECODE,
        at: 0,
        coverage: Coverage::Final,
        identity: Identity::Uncertain,
        speaker: 0,
        prompt: "",
    };
    (
        config,
        AudioWindow {
            context: window.context(),
            audio: Arc::from(window.audio),
            prompt: Arc::from(""),
        },
    )
}

/// The recogniser has no playback client.
fn quiet(_: u64, _: u64) -> String {
    String::new()
}

/// Two regions with edges inside hops. Silence closes the first by endpoint.
/// The second must be flushed at finish. These absolute edges are the oracle.
const EDGES: [(u64, u64); 2] = [(331, 102_710), (118_469, 131_183)];

/// Generate the two regions directly on the sample clock.
fn signal(hop: usize) -> [f32; HOP] {
    std::array::from_fn(|i| {
        let at = (hop * HOP + i) as u64;
        if EDGES.iter().any(|&(start, end)| (start..end).contains(&at)) {
            if at.is_multiple_of(2) { 0.25 } else { -0.25 }
        } else {
            0.0
        }
    })
}

fn listen() -> Result<Vec<String>, Box<dyn Error>> {
    let (config, calibration) = input();
    let (tx, mut rx) = mpsc::channel(128);
    let factory = |declaration: &ReaderConfig| -> Result<Box<dyn Reader>, LoadError> {
        Ok(Box::new(Region(ReaderInfo {
            name: declaration.name.clone(),
            version: "1".to_owned(),
            kind: Kind::Words,
            labels: Vec::new(),
            input_shape: Vec::new(),
        })))
    };
    let mut listener = recognise(config, tx, Marker, factory, calibration, quiet)?;

    let mut finals = Vec::with_capacity(2);
    let mut marks = Vec::with_capacity(2);
    let mut preview = None;
    let mut saw_preview = false;
    for batch in 0..=52 {
        let result = if batch == 52 {
            listener.finish().map(|_| ())
        } else {
            (|| {
                for hop in batch * 8..((batch + 1) * 8).min(410) {
                    let samples = signal(hop);
                    let (a, b) = samples.split_at(hop % (HOP + 1));
                    listener.ingest(a)?;
                    listener.ingest(b)?;
                }
                listener.wait_idle()
            })()
        };
        listener.drain_evidence(drop, |record| {
            assert!(record.refusal.is_none());
            if record.context.coverage == Coverage::Final
                && let Some(Output::Words(words)) = record.output.as_deref()
            {
                for item in words.iter() {
                    assert!(marks.len() < 2);
                    assert_eq!(item.text, "marker");
                    assert_eq!(item.confidence, Some(0.75));
                    assert!(!item.estimated);
                    marks.push((item.start, item.end));
                }
            }
        });
        while let Ok(event) = rx.try_recv() {
            match event {
                Hearing::Partial { words, .. } => {
                    preview = Some(words);
                    saw_preview = true;
                }
                Hearing::Final { words, .. } => {
                    preview = None;
                    for word in words {
                        assert_eq!(EDGES[finals.len()], (word.start, word.end));
                        finals.push(word.text);
                    }
                }
                _ => {}
            }
        }
        result?;
    }
    assert!(saw_preview && preview.is_none());
    assert_eq!(marks, EDGES);
    assert_eq!(finals, ["marker", "marker"]);
    Ok(finals)
}

/// Generate ten milliseconds of PCM per item at the voice's native 16 kHz.
struct Pulse(VoiceInfo);

impl Synth for Pulse {
    fn info(&self) -> &VoiceInfo {
        &self.0
    }

    fn resident_bytes(&self) -> u64 {
        1024
    }

    fn begin(&mut self, _: &Voice) -> Result<(), SynthError> {
        Ok(())
    }

    fn chunk_cost(&mut self, text: &str) -> Result<usize, SynthError> {
        Ok(words_and_punct(text).count())
    }

    fn synthesise(
        &mut self,
        request: &Request<'_>,
        out: &mut Vec<f32>,
        timings: &mut Timings,
    ) -> Result<(), SynthError> {
        assert!((request.speed - 1.0).abs() < f32::EPSILON);
        for (start, item) in (0_u32..)
            .step_by(10)
            .zip(words_and_punct(&request.chunk.text))
        {
            out.extend_from_slice(&[0.25; 160]);
            if is_punctuation(item) {
                timings.push_estimated(item, start, start + 10, false);
            } else {
                timings.push(item, start, start + 10, true);
            }
        }
        Ok(())
    }
}

fn render(text: &str) -> Result<Value, Box<dyn Error>> {
    let voice = Voice::single("pulse");
    let pulse = Pulse(VoiceInfo {
        provider: None,
        name: "marker".to_owned(),
        version: "1".to_owned(),
        ids: vec![voice.id.clone()],
        speed: SpeedRange {
            min: 0.5,
            max: 2.0,
            normal: 1.0,
        },
        tags: Vec::new(),
        chunk_budget: 8,
        rate: SampleRate::DECODE,
        most_samples: 1280,
    });
    let bounds = VoiceBounds {
        resident_bytes: 1024 * 1024,
        ms_per_audio_second: f64::MAX,
        load_ms: f64::MAX,
        first_chunk_ms: f64::MAX,
    };
    let admission = Admission {
        voice: voice.clone(),
        text: "Test.".to_owned(),
        bounds,
    };
    let slot = Slot::for_stream(Box::new(pulse), 0.0, &admission, bounds)?;
    let mut renderer = Renderer::new(
        slot,
        RenderConfig {
            most_bytes: NonZeroUsize::new(64).ok_or("empty bound")?,
            wording: Wording::AsWritten,
        },
    );

    let mut chunks = Vec::with_capacity(2);
    let mut sink = [0.0_f32; 640];
    let outcome = renderer.render(text, &voice, &|| false, |chunk| {
        let frame = chunk.frame;
        let at = usize::try_from(frame.at)?;
        let end = at.checked_add(frame.samples.len()).ok_or("sample offset")?;
        sink.get_mut(at..end)
            .ok_or("sink full")?
            .copy_from_slice(frame.samples);
        let timings: Vec<_> = chunk
            .timings
            .iter()
            .map(|mark| {
                json!({
                    "word":mark.word, "start_ms":mark.start_ms,"end_ms":mark.end_ms,
                    "estimated":mark.estimated,"is_word":mark.is_word,
                })
            })
            .collect();
        assert!(chunks.len() < 2);
        chunks.push(json!({
            "index":chunk.index,"sentence":chunk.sentence,"text":chunk.text,
            "frame":{"at":frame.at,"rate":frame.rate.0,"samples":frame.samples.len()},
            "timings":timings
        }));
        Ok::<_, Box<dyn Error>>(())
    })?;
    assert_eq!(outcome.ending, Ending::Complete);
    assert_eq!(sink, [0.25; 640]);
    Ok(json!({
        "text": text, "digest":format!("{:x}",Sha256::digest(text.as_bytes())),
        "chunks":chunks, "outcome":{"ending":"Complete","delivered":{
            "chunks":outcome.delivered.chunks,"samples":outcome.delivered.samples
        }}
    }))
}

fn main() -> Result<(), Box<dyn Error>> {
    // The normal end of recognition discards the draft. The driver's
    // second invocation simulates a reviewer approving these two markers.
    let words = listen()?;
    if !std::env::args().skip(1).eq(["--approve-example"]) {
        return Ok(());
    }
    let approved = format!("{}. {}!", words[0], words[1]);
    println!("{}", render(&approved)?);
    Ok(())
}
