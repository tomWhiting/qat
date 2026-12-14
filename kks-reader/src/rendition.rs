//! One spoken interpretation of a document: script, references, timing and
//! audio. It grows while a reply is still arriving.

use std::ops::Range;

use crate::document::{BlockId, Document};
use crate::speech::{Spoken, WavFormat};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptMode {
    /// The original text, unrewritten, with exact source positions.
    Direct,
    Full,
    Summary,
    KeyPoints,
    /// A rewrite with no references. Plays without any source claim.
    Untagged,
    /// An imported recording whose original was never kept.
    Legacy,
}

impl PromptMode {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Full => "full",
            Self::Summary => "summary",
            Self::KeyPoints => "key-points",
            Self::Untagged => "untagged",
            Self::Legacy => "legacy",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::Direct,
            Self::Full,
            Self::Summary,
            Self::KeyPoints,
            Self::Untagged,
            Self::Legacy,
        ]
        .into_iter()
        .find(|m| m.name() == text)
    }

    /// Whether replies are expected to carry references.
    #[must_use]
    pub const fn tagged(self) -> bool {
        matches!(self, Self::Full | Self::Summary | Self::KeyPoints)
    }
}

/// `range` addresses bytes of the sentence text. Times are relative to the
/// start of the rendition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub range: Range<usize>,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timing {
    pub start_ms: u64,
    pub end_ms: u64,
    pub words: Vec<Word>,
    /// False when word times were inferred from the sentence length.
    pub exact_words: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sentence {
    pub text: String,
    pub refs: Vec<BlockId>,
    pub flags: Vec<String>,
    /// Exact original bytes, only on the direct path.
    pub source: Option<Range<usize>>,
    /// None until audio for it exists.
    pub timing: Option<Timing>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Live,
    Complete,
    Interrupted(String),
    Failed { stage: String, reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rendition {
    pub mode: PromptMode,
    pub provider: String,
    pub engine: String,
    pub sentences: Vec<Sentence>,
    pub flags: Vec<String>,
    pub state: State,
    pub format: Option<WavFormat>,
    pub pcm: Vec<u8>,
}

impl Rendition {
    #[must_use]
    pub const fn new(mode: PromptMode, provider: String, engine: String) -> Self {
        Self {
            mode,
            provider,
            engine,
            sentences: Vec::new(),
            flags: Vec::new(),
            state: State::Live,
            format: None,
            pcm: Vec::new(),
        }
    }

    /// End of the audio that exists so far.
    #[must_use]
    pub fn generated_ms(&self) -> u64 {
        self.sentences
            .iter()
            .rev()
            .find_map(|s| s.timing.as_ref())
            .map_or(0, |t| t.end_ms)
    }

    /// The sentence being heard at `ms`. At or past the end it is the last
    /// one with audio.
    #[must_use]
    pub fn sentence_at(&self, ms: u64) -> Option<usize> {
        let mut found = None;
        for (i, s) in self.sentences.iter().enumerate() {
            if let Some(t) = &s.timing {
                if t.start_ms <= ms {
                    found = Some(i);
                }
            }
        }
        found
    }

    #[must_use]
    pub fn word_at(&self, sentence: usize, ms: u64) -> Option<usize> {
        let timing = self.sentences.get(sentence)?.timing.as_ref()?;
        timing.words.iter().rposition(|w| w.start_ms <= ms)
    }

    /// Record audio for the next unspoken sentence.
    pub fn set_spoken(&mut self, index: usize, spoken: Spoken) {
        let start = self.generated_ms();
        let Some(sentence) = self.sentences.get_mut(index) else {
            return;
        };
        let exact = spoken.words.is_some();
        let relative = spoken
            .words
            .unwrap_or_else(|| spread(&sentence.text, spoken.duration_ms));
        sentence.timing = Some(Timing {
            start_ms: start,
            end_ms: start + spoken.duration_ms,
            words: relative
                .into_iter()
                .map(|w| Word {
                    range: w.range,
                    start_ms: start + w.start_ms,
                    end_ms: start + w.end_ms,
                })
                .collect(),
            exact_words: exact,
        });
        if self.format.is_none() {
            self.format = spoken.format;
        }
        self.pcm.extend_from_slice(&spoken.audio);
    }

    /// Reject a rendition that claims something the document cannot back.
    ///
    /// # Errors
    /// Names the first unknown reference, bad range or disordered timing.
    pub fn verify(&self, doc: &Document) -> Result<(), String> {
        let mut clock = 0;
        for (i, s) in self.sentences.iter().enumerate() {
            for id in &s.refs {
                if doc.index(*id).is_none() {
                    return Err(format!("sentence {i} references unknown block {id}"));
                }
            }
            if let Some(src) = &s.source {
                if src.start > src.end || src.end > doc.bytes.len() {
                    return Err(format!(
                        "sentence {i} has a source range outside the original"
                    ));
                }
            }
            if let Some(t) = &s.timing {
                if t.start_ms < clock || t.end_ms < t.start_ms {
                    return Err(format!("sentence {i} timing runs backwards"));
                }
                clock = t.end_ms;
                for w in &t.words {
                    if s.text.get(w.range.clone()).is_none()
                        || w.start_ms < t.start_ms
                        || w.end_ms > t.end_ms
                        || w.end_ms < w.start_ms
                    {
                        return Err(format!("sentence {i} has a word outside its text or time"));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Whitespace-separated tokens with their byte ranges.
#[must_use]
pub fn tokens(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() {
            if let Some(s) = start.take() {
                out.push(s..i);
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        out.push(s..text.len());
    }
    out
}

/// Weight of a token when sharing a sentence's time, as in `kks-play.py`:
/// its letters and digits, plus a pause after punctuation. In tenths.
#[must_use]
pub fn weight(token: &str) -> u64 {
    let letters = token.chars().filter(|c| c.is_alphanumeric()).count() as u64;
    let pause = match token.chars().last() {
        Some(',' | ';' | ':') => 25,
        Some('.' | '!' | '?') => 40,
        _ => 0,
    };
    letters * 10 + 10 + pause
}

/// Estimate word times inside a sentence of known length. Relative to the
/// sentence start.
#[must_use]
pub fn spread(text: &str, duration_ms: u64) -> Vec<Word> {
    let ranges = tokens(text);
    let total: u64 = ranges.iter().map(|r| weight(&text[r.clone()])).sum();
    let mut words = Vec::with_capacity(ranges.len());
    let mut sum = 0;
    let mut at = 0;
    for range in ranges {
        sum += weight(&text[range.clone()]);
        let end = duration_ms * sum / total.max(1);
        words.push(Word {
            range,
            start_ms: at,
            end_ms: end,
        });
        at = end;
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_covers_the_sentence_in_order() {
        let words = spread("Set max retries, to three.", 1000);
        assert_eq!(words.len(), 5);
        assert_eq!(words[0].start_ms, 0);
        assert_eq!(words[4].end_ms, 1000);
        assert!(words.windows(2).all(|w| w[0].end_ms == w[1].start_ms));
        assert!(spread("", 10).is_empty());
    }
}
