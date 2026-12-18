//! Positions count captured samples. Time away from the mic still ages the history.
use std::collections::VecDeque;
use std::ops::Range;
use std::time::{Duration, Instant, SystemTime};

use voicecore::Word;
use voicecore::audio::sample_to_i16;
use crate::signals::Item;

pub const RATE: u64 = 16_000;

struct Age {
    end: u64,
    mono: Instant,
    wall: SystemTime,
}

pub struct History {
    pub end: u64,
    pub words: VecDeque<Word>,
    pub breaks: VecDeque<u64>,
    pub items: VecDeque<Item>,
    samples: VecDeque<i16>,
    ages: VecDeque<Age>,
    limit: Duration,
}

impl History {
    pub fn new(minutes: u64) -> Self {
        Self {
            end: 0,
            samples: VecDeque::new(),
            words: VecDeque::new(),
            breaks: VecDeque::new(),
            items: VecDeque::new(),
            ages: VecDeque::new(),
            limit: Duration::from_secs(minutes.clamp(1, 60) * 60),
        }
    }

    pub fn first(&self) -> u64 {
        self.end - self.samples.len() as u64
    }

    pub fn push(&mut self, block: &[f32], mono: Instant, wall: SystemTime) {
        if block.is_empty() {
            return;
        }
        self.samples.extend(block.iter().copied().map(sample_to_i16));
        self.end += block.len() as u64;
        self.ages.push_back(Age { end: self.end, mono, wall });
        self.expire();
    }

    fn remaining(&self, age: &Age) -> Duration {
        // The wall clock also counts laptop sleep. A backwards clock cannot
        // extend the lifetime of a block.
        let elapsed = age.mono.elapsed().max(age.wall.elapsed().unwrap_or(self.limit));
        self.limit.saturating_sub(elapsed)
    }

    pub fn timeout(&self) -> i32 {
        self.ages.front().map_or(-1, |age| {
            self.remaining(age).as_millis().clamp(1, 1000) as i32
        })
    }

    pub fn expire(&mut self) {
        while let Some(age) = self.ages.front() {
            if self.samples.len() as u64 <= self.limit.as_secs() * RATE
                && !self.remaining(age).is_zero() {
                break;
            }
            let count = (age.end - self.first()) as usize;
            self.samples.range_mut(..count).for_each(|sample| *sample = 0);
            self.samples.drain(..count);
            self.ages.pop_front();
        }
        let first = self.first();
        while self.items.front().is_some_and(|item| item.base < first) {
            self.items.pop_front();
        }
        while self.words.front().is_some_and(|w| w.start < first) {
            self.words.pop_front();
        }
        while self.breaks.front().is_some_and(|p| *p <= first) {
            self.breaks.pop_front();
        }
    }

    pub fn range(&self, span: Range<u64>) -> impl Iterator<Item = i16> + '_ {
        let first = self.first();
        self.samples.range((span.start - first) as usize..(span.end - first) as usize).copied()
    }

    pub fn floats(&self, span: Range<u64>) -> Vec<f32> {
        self.range(span).map(|s| f32::from(s) / 32768.0).collect()
    }

    pub fn at(&self, at: u64) -> Option<&Item> {
        self.items.iter().rev().find(|i| i.base <= at && at <= i.end)
    }

    // Only whole items may contribute untimed text. A cut through an item
    // falls back to words wholly inside the selection.
    pub fn transcript(&self, span: Range<u64>) -> Transcript {
        let mut result = Transcript::default();
        let mut next = span.start;
        for item in self.items.iter().filter(|i| i.end > span.start && i.base < span.end) {
            let start = item.base.max(span.start);
            let end = item.end.min(span.end);
            if start > next {
                result.append_words(self, next..start);
                result.pending = true;
            }
            result.live = true;
            result.pending |= !item.done;
            result.estimated |= item.estimated;
            if start == item.base && end == item.end && !item.raw.trim().is_empty() {
                let offset = result.text.len() + usize::from(!result.text.is_empty());
                result.anchors.extend(item.anchors.iter().map(|(range, lo, hi)| {
                    (range.start+offset..range.end+offset, *lo, *hi)
                }));
                result.estimated |= item.anchors.last().is_none_or(|(r,_,_)| {
                    !item.text[r.end..].trim().is_empty()
                });
                result.append(&item.raw, &item.text);
            } else {
                result.append_words(self, start..end);
            }
            next = end;
        }
        if next < span.end {
            result.append_words(self, next..span.end);
            result.pending |= result.live;
            result.estimated = true;
        }
        result.pending |= result.text.trim().is_empty();
        result
    }
}

#[derive(Default)]
pub struct Transcript {
    pub text: String,
    pub raw: String,
    pub pending: bool,
    pub live: bool,
    pub estimated: bool,
    pub anchors: Vec<(Range<usize>, u64, u64)>,
}

impl Transcript {
    fn append(&mut self, raw: &str, text: &str) {
        if !self.text.is_empty() {
            self.text.push(' ');
            self.raw.push(' ');
        }
        self.text.push_str(text);
        self.raw.push_str(raw);
    }

    fn append_words(&mut self, history: &History, span: Range<u64>) {
        for word in &history.words {
            if word.start >= span.start && word.end <= span.end && !word.text.trim().is_empty() {
                self.append(word.text.trim(), word.text.trim());
                let end = self.text.len();
                self.anchors.push((end-word.text.trim().len()..end, word.start, word.end));
            }
        }
    }
}
