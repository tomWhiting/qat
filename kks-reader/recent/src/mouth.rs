//! Voicecore adapter for the desktop build. One reusable connection per reading.
use kks_reader::{
    json::Json,
    native::{align_words, jobs_cancelled, speakable},
    speech::{SpeechEngine, Spoken, WavFormat},
};
use std::{
    env, io,
    process::ExitCode,
    sync::OnceLock,
    time::{Duration, Instant},
};
use voicecore::mouth_client::{Client, Event, Say};

fn client(port: &str) -> io::Result<Client<'static>> {
    // One endpoint for this helper's lifetime. Never pass the bearer in argv.
    static TOKEN: OnceLock<Option<String>> = OnceLock::new();
    let token = TOKEN.get_or_init(|| env::var("KKS_MOUTH_TOKEN").ok());
    Client::new(
        port.parse().map_err(|_| io::ErrorKind::InvalidInput)?,
        token.as_deref(),
    )
}

pub fn discover(args: &[String]) -> io::Result<ExitCode> {
    let mouth = client(args.get(1).ok_or(io::ErrorKind::InvalidInput)?)?;
    let model = mouth.models()?;
    let voices = mouth.voices()?;
    let list = |values: Vec<String>| Json::Arr(values.into_iter().map(Json::Str).collect());
    let mut line = String::new();
    Json::obj(vec![
        ("live", Json::Str(model.live)),
        ("runtime", Json::Str(model.runtime)),
        ("models", list(model.models)),
        ("voices", list(voices)),
        ("loading", model.loading.map_or(Json::Null, Json::Str)),
        ("refused", model.refused.map_or(Json::Null, Json::Str)),
    ])
    .write(&mut line);
    println!("{line}");
    Ok(ExitCode::SUCCESS)
}

struct Mouth {
    client: Client<'static>,
    style: Option<String>,
    speed: Option<f32>,
    calls: usize,
}
pub fn engine() -> io::Result<Box<dyn SpeechEngine>> {
    Ok(Box::new(Mouth {
        client: client(&env::var("KKS_MOUTH_PORT").map_err(|_| io::ErrorKind::InvalidInput)?)?,
        style: env::var("KKS_VOICE").ok().filter(|s| !s.trim().is_empty()),
        speed: env::var("KKS_SPEED")
            .ok()
            .map(|s| s.parse().map_err(|_| io::ErrorKind::InvalidInput))
            .transpose()?,
        calls: 0,
    }))
}

impl SpeechEngine for Mouth {
    fn describe(&self) -> String {
        format!("Voicecore · {}", self.style.as_deref().unwrap_or("default"))
    }
    fn calls(&self) -> usize {
        self.calls
    }
    fn speak(&mut self, sentence: &str) -> io::Result<Spoken> {
        let text = speakable(sentence);
        let mut audio = Vec::new();
        if !text.chars().any(char::is_alphanumeric) {
            return Ok(Spoken {
                duration_ms: 0,
                words: Some(vec![]),
                format: None,
                audio,
            });
        }
        if jobs_cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        self.calls += 1;
        let mut say = self.client.say(Say {
            text: &text,
            style: self.style.as_deref(),
            speed: self.speed,
        })?;
        let mut marks = Vec::new();
        let mut mark_bytes = 0;
        let mut rate = None;
        let until = Instant::now() + Duration::from_secs(90);
        loop {
            if jobs_cancelled() {
                say.cancel();
                return Err(io::ErrorKind::Interrupted.into());
            }
            if Instant::now() >= until {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let Some(event) = say.receive(Duration::from_millis(40))? else {
                continue;
            };
            match event {
                Event::Begin { sample_rate } => rate = Some(sample_rate),
                Event::Audio(frame) => {
                    // The existing playback queue accepts a validated sentence at a time.
                    if audio.len() + frame.bytes().len() / 2 > 16 * 1024 * 1024 {
                        return Err(io::Error::other(
                            "Voicecore sentence exceeded the audio limit",
                        ));
                    }
                    for x in frame.samples() {
                        if !x.is_finite() {
                            return Err(io::ErrorKind::InvalidData.into());
                        }
                        audio.extend(voicecore::audio::sample_to_i16(x).to_le_bytes());
                    }
                }
                Event::Word {
                    word,
                    start_ms,
                    end_ms,
                } => {
                    mark_bytes += word.len();
                    if marks.len() >= 16384 || mark_bytes > 262144 {
                        return Err(io::Error::other("Too many Voicecore word marks"));
                    }
                    marks.push((word, start_ms, end_ms));
                }
                Event::Spoken { ms, .. } => {
                    let rate = rate
                        .filter(|r| (8000..=192000).contains(r))
                        .ok_or(io::ErrorKind::InvalidData)?;
                    let duration_ms = (audio.len() as u64 / 2 * 1000).div_ceil(u64::from(rate));
                    if ms.abs_diff(duration_ms) > 1 || audio.is_empty() {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    let words = align_words(
                        &text,
                        marks.iter().map(|(w, a, b)| Ok((w.as_str(), *a, *b))),
                        duration_ms,
                    )?;
                    return Ok(Spoken {
                        duration_ms,
                        words: Some(words),
                        format: Some(WavFormat {
                            rate,
                            channels: 1,
                            bits: 16,
                        }),
                        audio,
                    });
                }
            }
        }
    }
}
