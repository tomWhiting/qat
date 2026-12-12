//! Companion to regex.py. Each byte encodes a span as two nibbles, or FF
//! for a miss. Per word, report every anchored result, then find and rfind.

use lodestone_regex::Regex;
use std::io::{self, BufRead, BufWriter, Write};
use std::ops::Range;

fn encode(hit: Option<Range<usize>>, len: usize) -> u8 {
    hit.map_or(0xff, |span| {
        assert!(span.start <= span.end && span.end <= len && len < 15);
        u8::try_from(16 * span.start + span.end).unwrap()
    })
}

fn main() -> io::Result<()> {
    let mut lines = io::stdin().lock().lines();
    let words = lines.next().expect("word list")?;
    let mut output = BufWriter::new(io::stdout().lock());
    for pattern in lines {
        let pattern = pattern?;
        let re = Regex::new(pattern.as_bytes()).unwrap_or_else(|err| panic!("{pattern}: {err:?}"));
        for word in words.split(' ').map(str::as_bytes) {
            for start in 0..=word.len() {
                output.write_all(&[encode(re.at(word, start), word.len())])?;
            }
            output.write_all(&[
                encode(re.find(word), word.len()),
                encode(re.rfind(word), word.len()),
            ])?;
        }
    }
    output.flush()
}
