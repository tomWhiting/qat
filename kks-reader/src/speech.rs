//! Speech engines turn one whole sentence into audio of a known length.

use std::io;

use crate::json::Json;
use crate::rendition::{Word, spread, tokens, weight};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WavFormat {
    pub channels: u16,
    pub rate: u32,
    pub bits: u16,
}

impl WavFormat {
    #[must_use]
    pub const fn byte_rate(self) -> u64 {
        self.rate as u64 * self.channels as u64 * (self.bits as u64 / 8)
    }

    #[must_use]
    pub const fn align(self) -> u64 {
        self.channels as u64 * (self.bits as u64 / 8)
    }

    /// A complete PCM WAV file.
    #[must_use]
    pub fn file(self, pcm: &[u8]) -> Vec<u8> {
        let len = u32::try_from(pcm.len()).unwrap_or(u32::MAX);
        let mut out = Vec::with_capacity(pcm.len() + 44);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&len.saturating_add(36).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16_u32.to_le_bytes());
        out.extend_from_slice(&1_u16.to_le_bytes());
        out.extend_from_slice(&self.channels.to_le_bytes());
        out.extend_from_slice(&self.rate.to_le_bytes());
        out.extend_from_slice(
            &u32::try_from(self.byte_rate())
                .unwrap_or(u32::MAX)
                .to_le_bytes(),
        );
        out.extend_from_slice(
            &u16::try_from(self.align())
                .unwrap_or(u16::MAX)
                .to_le_bytes(),
        );
        out.extend_from_slice(&self.bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(pcm);
        out
    }

    /// Read the canonical 44-byte header that koko and the fixtures write.
    ///
    /// # Errors
    /// Rejects anything else, naming what was missing.
    pub fn parse(file: &[u8]) -> Result<(Self, &[u8]), String> {
        if file.len() < 44 || &file[..4] != b"RIFF" || &file[8..16] != b"WAVEfmt " {
            return Err("not a RIFF/WAVE file with a leading fmt chunk".into());
        }
        if &file[36..40] != b"data" {
            return Err("WAV data chunk is not at byte 36".into());
        }
        let u16_at = |i: usize| u16::from_le_bytes([file[i], file[i + 1]]);
        let format = Self {
            channels: u16_at(22),
            rate: u32::from_le_bytes([file[24], file[25], file[26], file[27]]),
            bits: u16_at(34),
        };
        if u16_at(20) != 1 || format.byte_rate() == 0 {
            return Err("WAV is not plain PCM".into());
        }
        Ok((format, &file[44..]))
    }
}

/// `words` are relative to the sentence start. None means the engine only
/// knows the total length, so word times will be estimated.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spoken {
    pub duration_ms: u64,
    pub words: Option<Vec<Word>>,
    pub format: Option<WavFormat>,
    pub audio: Vec<u8>,
}

/// Replaceable synthesis. One call per whole sentence, in order.
pub trait SpeechEngine: Send {
    fn describe(&self) -> String;
    /// # Errors
    /// A failed synthesis. The reader reports the stage and keeps the text.
    fn speak(&mut self, sentence: &str) -> io::Result<Spoken>;
    /// Sentences received so far, for checks that nothing was resynthesised.
    fn calls(&self) -> usize;
}

/// Silent, deterministic stand-in. Length follows the text.
pub struct Synthetic {
    pub unit_ms: u64,
    pub word_timed: bool,
    pub fail_at: Option<usize>,
    pub seen: Vec<String>,
}

impl Synthetic {
    #[must_use]
    pub const fn new(word_timed: bool) -> Self {
        Self {
            unit_ms: 6,
            word_timed,
            fail_at: None,
            seen: Vec::new(),
        }
    }
}

impl SpeechEngine for Synthetic {
    fn describe(&self) -> String {
        format!(
            "synthetic silence ({})",
            if self.word_timed {
                "word times reported"
            } else {
                "sentence length only"
            }
        )
    }

    fn speak(&mut self, sentence: &str) -> io::Result<Spoken> {
        if self.fail_at == Some(self.seen.len()) {
            return Err(io::Error::other("synthetic engine told to fail"));
        }
        self.seen.push(sentence.into());
        let total: u64 = tokens(sentence)
            .iter()
            .map(|r| weight(&sentence[r.clone()]))
            .sum();
        let duration_ms = total * self.unit_ms;
        Ok(Spoken {
            duration_ms,
            words: self.word_timed.then(|| spread(sentence, duration_ms)),
            format: None,
            audio: Vec::new(),
        })
    }

    fn calls(&self) -> usize {
        self.seen.len()
    }
}

/// Replays a recorded word clock: each sentence takes the next words from
/// the table, with their exact times and the matching slice of audio.
/// Text that is not in the table falls back to a silent estimate.
pub struct WordClock {
    table: Vec<(String, u64, u64)>,
    cursor: usize,
    wav: Option<(WavFormat, Vec<u8>)>,
    fallback: Synthetic,
    calls: usize,
}

impl WordClock {
    /// Read `{"words": [[text, start_s, end_s, sentence], ..]}`.
    ///
    /// # Errors
    /// Malformed JSON or rows.
    pub fn from_legacy(json: &str, wav: Option<&[u8]>) -> Result<Self, String> {
        let table = legacy_words(json)?
            .into_iter()
            .map(|w| (w.0, w.1, w.2))
            .collect();
        let wav = match wav {
            Some(file) => {
                let (format, pcm) = WavFormat::parse(file)?;
                Some((format, pcm.to_vec()))
            }
            None => None,
        };
        Ok(Self {
            table,
            cursor: 0,
            wav,
            fallback: Synthetic::new(false),
            calls: 0,
        })
    }
}

impl SpeechEngine for WordClock {
    fn describe(&self) -> String {
        "recorded word clock".into()
    }

    fn speak(&mut self, sentence: &str) -> io::Result<Spoken> {
        self.calls += 1;
        let ranges = tokens(sentence);
        let rows = self.table.get(self.cursor..self.cursor + ranges.len());
        let matched = rows.filter(|rows| {
            !rows.is_empty()
                && rows
                    .iter()
                    .zip(&ranges)
                    .all(|(row, r)| row.0 == sentence[r.clone()])
        });
        let Some(rows) = matched else {
            return self.fallback.speak(sentence);
        };
        let (start, end) = (rows[0].1, rows[rows.len() - 1].2);
        let words = rows
            .iter()
            .zip(ranges)
            .map(|(row, range)| Word {
                range,
                start_ms: row.1 - start,
                end_ms: row.2 - start,
            })
            .collect();
        self.cursor += rows.len();
        let (format, audio) = match &self.wav {
            Some((format, pcm)) => {
                let at = |ms: u64| {
                    let bytes = ms * format.byte_rate() / 1000;
                    usize::try_from(bytes - bytes % format.align())
                        .unwrap_or(usize::MAX)
                        .min(pcm.len())
                };
                (Some(*format), pcm[at(start)..at(end)].to_vec())
            }
            None => (None, Vec::new()),
        };
        Ok(Spoken {
            duration_ms: end - start,
            words: Some(words),
            format,
            audio,
        })
    }

    fn calls(&self) -> usize {
        self.calls
    }
}

/// Rows of a kks-play timing file as (word, start ms, end ms, sentence).
///
/// # Errors
/// Malformed JSON or rows.
pub fn legacy_words(json: &str) -> Result<Vec<(String, u64, u64, u64)>, String> {
    let root = Json::parse(json)?;
    let rows = root
        .get("words")
        .and_then(Json::arr)
        .ok_or("timing file has no words array")?;
    let ms = |v: &Json| v.num().map(|s| (s * 1000.0).round() as u64);
    rows.iter()
        .map(|row| {
            let row = row.arr().filter(|r| r.len() >= 4)?;
            Some((
                row[0].str()?.to_owned(),
                ms(&row[1])?,
                ms(&row[2])?,
                row[3].u64()?,
            ))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| "timing file has a malformed word row".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_round_trip_and_rejects() {
        let format = WavFormat {
            channels: 1,
            rate: 16000,
            bits: 16,
        };
        let file = format.file(&[1, 2, 3, 4]);
        let (parsed, pcm) = WavFormat::parse(&file).unwrap();
        assert_eq!((parsed, pcm), (format, &[1, 2, 3, 4][..]));
        assert!(WavFormat::parse(b"nope").is_err());
    }

    #[test]
    fn word_clock_follows_the_table_then_estimates() {
        let json = r#"{"words":[["A",0.0,0.5,0],["b.",0.5,1.0,0],["C.",1.0,2.0,1]],"total":2.0}"#;
        let mut engine = WordClock::from_legacy(json, None).unwrap();
        let first = engine.speak("A b.").unwrap();
        assert_eq!(first.duration_ms, 1000);
        assert_eq!(first.words.as_ref().unwrap()[1].start_ms, 500);
        let other = engine.speak("Not recorded.").unwrap();
        assert!(other.words.is_none());
        assert_eq!(engine.speak("C.").unwrap().duration_ms, 1000);
        assert_eq!(engine.calls(), 3);
    }
}
