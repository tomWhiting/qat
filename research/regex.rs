//! Companion to regex.py. Each byte encodes a span as two nibbles, or FF
//! for a miss. Per word, report every anchored result, then find and rfind.

use lodestone_regex::{CaptureRegex, Order, Progress, Regex};
use std::io::{self, BufRead, BufWriter, Write};
use std::ops::Range;

fn encode(hit: Option<Range<usize>>, len: usize) -> u8 {
    hit.map_or(0xff, |span| {
        assert!(span.start <= span.end && span.end <= len && len < 15);
        u8::try_from(16 * span.start + span.end).unwrap()
    })
}

fn groups(re: &CaptureRegex, word: &[u8], output: &mut impl Write) -> io::Result<()> {
    let starts = (0..=word.len()).map(Order::At);
    for order in starts.chain([Order::Forward, Order::Backward]) {
        let mut cursor = re.scan(word, order);
        let result = cursor.resume(10_000);
        let whole = match result {
            Progress::Hit(span) => Some(span),
            Progress::Miss => None,
            _ => panic!("unsettled on bounded corpus: {result:?}"),
        };
        assert_eq!(cursor.get(0), whole);
        for slot in 0..=re.group_count() {
            output.write_all(&[encode(cursor.get(slot), word.len())])?;
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let captures = std::env::args().nth(1).as_deref() == Some("--captures");
    let mut lines = io::stdin().lock().lines();
    let words = lines.next().expect("word list")?;
    let mut output = BufWriter::new(io::stdout().lock());
    for pattern in lines {
        let pattern = pattern?;
        if captures {
            let re = CaptureRegex::new(pattern.as_bytes())
                .unwrap_or_else(|err| panic!("{pattern}: {err:?}"));
            for word in words.split(' ').map(str::as_bytes) {
                groups(&re, word, &mut output)?;
            }
            continue;
        }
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
