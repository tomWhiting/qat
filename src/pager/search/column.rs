//! Literal search within one settled table field, as decoded. A hit is the
//! source bytes that spell it. Decoding always runs forward, since quote
//! pairing is only known from the start of a field.

use lodestone_search::{Direction, Pattern, Scan};
use qat_table::{Decoder, Error, Field};
use std::ops::Range;

pub(super) fn quotes(needle: &[u8]) -> usize {
    needle.iter().map(|&b| usize::from(b == b'"')).sum()
}

/// Constant state for one field. Nothing decoded is retained.
pub(super) struct Matcher {
    decoder: Decoder,
    scan: Scan,
    /// Decoded bytes already given to the scan.
    fed: u64,
    /// Source bytes spelling any match in this field.
    width: u64,
    starts: Range<u64>,
    last: bool,
    hit: Option<Range<u64>>,
    finished: bool,
}

impl Matcher {
    /// Select the first or last match by `direction` whose first source
    /// byte lies in `starts`. `quotes` counts the double quotes in the
    /// pattern. Only a quoted field spells each of them with two bytes.
    pub fn new(
        field: &Field,
        pattern: &Pattern,
        quotes: usize,
        starts: Range<u64>,
        direction: Direction,
    ) -> Self {
        let needle = pattern.bytes().len();
        Self {
            decoder: field.decoder(),
            scan: Scan::new(Direction::Forward, 0..u64::MAX, needle),
            fed: 0,
            width: (needle + if field.quoted { quotes } else { 0 }) as u64,
            finished: starts.is_empty(),
            starts,
            last: direction == Direction::Backward,
            hit: None,
        }
    }

    /// Absolute source position of the next byte to supply.
    pub const fn offset(&self) -> u64 {
        self.decoder.offset()
    }

    /// True once the answer is settled. This can precede the end of the
    /// field, on a forward hit or after the last eligible start.
    pub const fn done(&self) -> bool {
        self.finished || self.decoder.done()
    }

    /// The selected match in source bytes. Read once [done](Self::done).
    pub fn hit(&self) -> Option<Range<u64>> {
        self.hit.clone()
    }

    /// Supply source bytes starting at [the next position](Self::offset),
    /// with the pattern given at construction. Work is linear in the
    /// slice. Bytes after the field or after a settled answer are ignored.
    ///
    /// # Errors
    /// Rejects an unpaired quote. That means the source changed after
    /// the field was framed.
    pub fn feed(&mut self, pattern: &Pattern, mut bytes: &[u8]) -> Result<(), Error> {
        let needle = pattern.bytes().len() as u64;
        while !self.done() {
            let Some(part) = self.decoder.next(&mut bytes)? else {
                break;
            };
            // The scan stops at each completing byte, so one part can
            // hold several matches, overlapping ones included.
            let mut text = part.bytes;
            while let Some(found) = self.scan.feed(pattern, text) {
                let used = usize::try_from(found + needle - self.fed).expect("within this part");
                self.fed += used as u64;
                text = &text[used..];
                // A literal run maps one to one. A decoded quote is a
                // whole part and ends with its second source byte.
                let end = part.span.end - text.len() as u64;
                let hit = end - self.width..end;
                if self.starts.contains(&hit.start) {
                    self.hit = Some(hit);
                    if !self.last {
                        self.finished = true;
                        return Ok(());
                    }
                }
            }
            self.fed += text.len() as u64;
            // A later match ends after the next unread byte.
            let earliest = (self.decoder.offset() + 1).saturating_sub(self.width);
            self.finished = earliest >= self.starts.end;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qat_table::{Dialect, End, ErrorKind, Scanner};

    const BOTH: [Direction; 2] = [Direction::Forward, Direction::Backward];

    fn index(at: u64) -> usize {
        usize::try_from(at).expect("small fixture")
    }

    fn fields(dialect: Dialect, source: &[u8]) -> Vec<Field> {
        let mut scanner = Scanner::new(dialect);
        let (mut rest, mut out) = (source, Vec::new());
        while let Some(field) = scanner.next(&mut rest).expect("valid fixture") {
            out.push(field);
        }
        out.extend(scanner.finish().expect("valid fixture"));
        out
    }

    /// Offer `grant` bytes at a time, running past the end of the field.
    fn run(
        source: &[u8],
        field: &Field,
        pattern: &Pattern,
        starts: Range<u64>,
        direction: Direction,
        grant: usize,
    ) -> (Option<Range<u64>>, u64) {
        let count = quotes(pattern.bytes());
        let mut matcher = Matcher::new(field, pattern, count, starts, direction);
        while !matcher.done() {
            let at = index(matcher.offset());
            let end = source.len().min(at + grant);
            matcher
                .feed(pattern, &source[at..end])
                .expect("framed field");
            assert!(matcher.done() || matcher.offset() == end as u64);
        }
        (matcher.hit(), matcher.offset())
    }

    /// Materialise the decoded field with one source span per byte.
    fn reference(
        source: &[u8],
        field: &Field,
        needle: &[u8],
        starts: &Range<u64>,
        direction: Direction,
    ) -> Option<Range<u64>> {
        let (mut text, mut origin) = (Vec::new(), Vec::new());
        let mut at = field.payload().start;
        while at < field.payload().end {
            let byte = source[index(at)];
            let wide = u64::from(field.quoted && byte == b'"');
            text.push(byte);
            origin.push((at, at + 1 + wide));
            at += 1 + wide;
        }
        let mut hits = (0..text.len())
            .filter(|&i| text[i..].starts_with(needle))
            .map(|i| origin[i].0..origin[i + needle.len() - 1].1)
            .filter(|hit| starts.contains(&hit.start));
        match direction {
            Direction::Forward => hits.next(),
            Direction::Backward => hits.next_back(),
        }
    }

    fn separated(dialect: Dialect, fields: &[&[u8]]) -> Vec<u8> {
        fields.join(&dialect.separator())
    }

    #[test]
    fn the_design_trace_selects_exact_source_spellings_in_both_dialects() {
        for dialect in [Dialect::Csv, Dialect::Tsv] {
            let source = separated(dialect, &[b"a", b"\"b\r\nc\"\"d\"", b"e\r\nx", b"y", b"z"]);
            let all = fields(dialect, &source);
            assert_eq!(all.len(), 6);
            assert_eq!((all[1].span.clone(), all[1].quoted), (2..11, true));
            let cases: [(&[u8], u64, u64); 3] = [(b"\"", 7, 9), (b"c\"d", 6, 10), (b"\r\n", 4, 6)];
            for (needle, start, end) in cases {
                let pattern = Pattern::new(needle).expect("nonempty");
                for grant in 1..=source.len() {
                    for direction in BOTH {
                        let (hit, _) =
                            run(&source, &all[1], &pattern, 0..u64::MAX, direction, grant);
                        assert_eq!(
                            hit,
                            Some(start..end),
                            "{dialect:?} {direction:?} grant {grant}"
                        );
                        // The other columns hold no quote and no break.
                        let (hit, _) =
                            run(&source, &all[2], &pattern, 0..u64::MAX, direction, grant);
                        assert_eq!(hit, None, "{dialect:?} {direction:?} grant {grant}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_grant_and_start_range_agrees_with_a_materialised_reference() {
        let rows: [&[&[u8]]; 2] = [
            &[b"a", b"\"b\r\nc\"\"d\"", b"e\r\nx", b"y", b"z"],
            // Decoded as aaa""aa, then aaa, then empty, then "a.
            &[b"\"aaa\"\"\"\"aa\"", b"aaa", b"\"\"", b"\"\"\"a\""],
        ];
        let needles: [&[u8]; 12] = [
            b"\"",
            b"\"\"",
            b"a",
            b"aa",
            b"a\"",
            b"\"a",
            b"a\"\"a",
            b"aaa\"\"aa",
            b"c\"d",
            b"\r\n",
            b"b\r\nc\"d",
            b"z",
        ];
        let (mut found, mut differ) = (0, 0);
        for (row, dialect) in rows
            .iter()
            .flat_map(|row| [(row, Dialect::Csv), (row, Dialect::Tsv)])
        {
            let source = separated(dialect, row);
            let bound = source.len() as u64 + 1;
            for field in fields(dialect, &source) {
                for needle in needles {
                    let pattern = Pattern::new(needle).expect("nonempty");
                    for starts in (0..=bound).flat_map(|a| (a..=bound).map(move |b| a..b)) {
                        let first = reference(&source, &field, needle, &starts, Direction::Forward);
                        let last = reference(&source, &field, needle, &starts, Direction::Backward);
                        found += usize::from(first.is_some());
                        differ += usize::from(first != last);
                        for grant in [1, 2, 3, source.len()] {
                            for (direction, expected) in [(BOTH[0], &first), (BOTH[1], &last)] {
                                let (hit, _) = run(
                                    &source,
                                    &field,
                                    &pattern,
                                    starts.clone(),
                                    direction,
                                    grant,
                                );
                                assert_eq!(
                                    &hit, expected,
                                    "{dialect:?} {field:?} {needle:?} {starts:?} {direction:?} grant {grant}"
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(
            found > 0 && differ > 0,
            "{found} hits, {differ} direction splits"
        );
    }

    #[test]
    fn a_settled_answer_stops_before_the_end_of_the_field() {
        let source = b"abababab,next";
        let field = &fields(Dialect::Csv, source)[0];
        let pattern = Pattern::new(b"ab").expect("nonempty");
        for grant in [1, source.len()] {
            // Forward stops at the completing byte of the first eligible hit.
            let stopped = run(source, field, &pattern, 2..9, Direction::Forward, grant);
            assert_eq!(stopped, (Some(2..4), if grant == 1 { 4 } else { 8 }));
            // Backward needs no byte beyond a hit starting at 2.
            let stopped = run(source, field, &pattern, 0..3, Direction::Backward, grant);
            assert_eq!(stopped, (Some(2..4), if grant == 1 { 4 } else { 8 }));
            // No start is eligible, so nothing is read.
            let stopped = run(source, field, &pattern, 5..5, Direction::Forward, grant);
            assert_eq!(stopped, (None, 0));
        }
    }

    #[test]
    fn a_changed_source_reports_the_unpaired_quote() {
        // The frame says five quoted bytes. The source no longer pairs.
        let source = b"\"a\"b\"";
        let field = Field {
            span: 0..5,
            quoted: true,
            end: End::Eof,
        };
        let pattern = Pattern::new(b"b").expect("nonempty");
        for grant in 1..=3 {
            let mut matcher = Matcher::new(&field, &pattern, 0, 0..u64::MAX, Direction::Backward);
            let mut result = Ok(());
            while result.is_ok() && !matcher.done() {
                let at = index(matcher.offset());
                result = matcher.feed(&pattern, &source[at..source.len().min(at + grant)]);
            }
            assert_eq!(
                result,
                Err(Error {
                    offset: 2,
                    kind: ErrorKind::UnpairedQuote
                }),
                "grant {grant}"
            );
            assert_eq!(matcher.hit(), None);
        }
    }
}
