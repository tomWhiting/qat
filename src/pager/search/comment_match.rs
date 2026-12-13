//! Regex search inside one comment at a time. Each comment is a closed
//! domain, so anchors and assertions stop at its delimiters. Repeats
//! compare whole spans, because adjacent comments can both match at
//! their shared boundary. No source text is copied here.

use lodestone_regex::{InputError, Order, Progress, Regex, Stream};
use lodestone_search::Direction;
use std::ops::{Range, RangeInclusive};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Every offered byte was used and the domain is still open.
    NeedInput,
    /// Read again from [`Matcher::offset`], which may have moved back.
    Yield,
    /// No further hit in this domain.
    Miss,
    Hit(Range<u64>),
    Exhausted,
}

/// One search across successive domains. All positions are absolute.
pub(super) struct Matcher {
    stream: Stream,
    backward: bool,
    /// Longest lookbehind. A restart reads this far before its first start.
    left: usize,
    starts: (u64, u64),
    previous: Option<Range<u64>>,
    base: u64,
    /// Starts still eligible in this domain, relative to `base`.
    low: usize,
    high: usize,
    /// True before the first domain and once no start remains in one.
    spent: bool,
}

fn relative(offset: u64) -> usize {
    usize::try_from(offset).unwrap_or(usize::MAX)
}

impl Matcher {
    /// Accept only a hit strictly beyond `previous` in this direction,
    /// comparing start then end. Include the previous start in `starts`
    /// so that a neighbouring comment can answer at the same byte.
    pub fn new(
        re: &Regex,
        direction: Direction,
        starts: RangeInclusive<u64>,
        previous: Option<Range<u64>>,
    ) -> Self {
        let backward = direction == Direction::Backward;
        let order = if backward {
            Order::Backward
        } else {
            Order::Forward
        };
        // A stream first asks for its lookbehind before the first start.
        let stream = re.stream(order, usize::MAX..=usize::MAX);
        Self {
            left: usize::MAX - stream.next_offset(),
            stream,
            backward,
            starts: (*starts.start(), *starts.end()),
            previous,
            base: 0,
            low: 0,
            high: 0,
            spent: true,
        }
    }

    /// Move to a disjoint, earlier interval. The next begin reuses VM
    /// scratch and every start is now strictly before the previous hit.
    pub const fn preceding(&mut self, starts: RangeInclusive<u64>) {
        self.starts = (*starts.start(), *starts.end());
        self.previous = None;
        self.spent = true;
    }

    /// Enter the comment whose opener starts at `base`.
    pub fn begin(&mut self, base: u64) {
        self.base = base;
        self.low = relative(self.starts.0.saturating_sub(base));
        let high = self.starts.1.checked_sub(base);
        self.high = high.map_or(0, relative);
        self.spent = high.is_none();
        self.restart();
    }

    fn restart(&mut self) {
        self.spent |= self.low > self.high;
        if !self.spent {
            let order = if self.backward {
                Order::Backward
            } else {
                Order::Forward
            };
            self.stream.restart(order, self.low..=self.high, usize::MAX);
        }
    }

    /// Position of the next byte to supply. It can lie beyond the end of
    /// a comment when every remaining start does.
    pub const fn offset(&self) -> u64 {
        if self.spent {
            return self.base;
        }
        self.base + self.stream.next_offset() as u64
    }

    /// Oldest byte a later read or the display of a pending hit can
    /// need. Bytes before it are never requested again in this domain.
    pub fn keep(&self) -> u64 {
        if self.spent {
            return self.base;
        }
        // A reverse search replays from its lowest start. A forward one
        // resumes just after a rejected start.
        let from = if self.backward {
            self.low
        } else {
            self.stream.earliest_start()
        };
        self.base + from.saturating_sub(self.left) as u64
    }

    /// Supply bytes starting at [the next position](Self::offset). Set
    /// `closed` only with the true end of the comment. Only executed
    /// steps are deducted from `grant`.
    ///
    /// # Errors
    /// Rejects bytes after a declared end or an offset overflow, leaving
    /// the search unchanged.
    pub fn feed(
        &mut self,
        bytes: &[u8],
        closed: bool,
        grant: &mut usize,
    ) -> Result<Step, InputError> {
        if self.spent {
            return Ok(Step::Miss);
        }
        let at = self.stream.next_offset();
        Ok(
            match self.stream.feed_with_grant(at, bytes, closed, grant)? {
                Progress::NeedInput => Step::NeedInput,
                Progress::Yield => Step::Yield,
                Progress::Exhausted => Step::Exhausted,
                Progress::Miss => Step::Miss,
                Progress::Hit(hit) => {
                    let found = (self.base + hit.start as u64, self.base + hit.end as u64);
                    let beyond = self.previous.as_ref().is_none_or(|previous| {
                        let previous = (previous.start, previous.end);
                        if self.backward {
                            found < previous
                        } else {
                            found > previous
                        }
                    });
                    if beyond {
                        return Ok(Step::Hit(found.0..found.1));
                    }
                    // Exclude only this start. A later one in the same
                    // comment may still qualify, so search it again.
                    if self.backward {
                        self.spent = hit.start == 0;
                        self.high = hit.start.saturating_sub(1);
                    } else {
                        self.spent = hit.start == usize::MAX;
                        self.low = hit.start.saturating_add(1);
                    }
                    self.restart();
                    if self.spent { Step::Miss } else { Step::Yield }
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &[u8] = b"/*abc*//*def*/";
    /// Hand-labelled full comment ranges, as in R55.
    const COMMENTS: [Range<u64>; 2] = [0..7, 7..14];
    const BOTH: [Direction; 2] = [Direction::Forward, Direction::Backward];

    fn regex(pattern: &str) -> Regex {
        Regex::new(pattern.as_bytes()).expect("supported pattern")
    }

    fn slice(range: Range<u64>) -> &'static [u8] {
        &SOURCE[relative(range.start)..relative(range.end)]
    }

    /// The smallest lead. Visit each comment that can hold an eligible
    /// start, read at most `cut` bytes at a time and skip a comment once
    /// the next read lies beyond its end.
    fn next(
        re: &Regex,
        direction: Direction,
        previous: Option<Range<u64>>,
        cut: u64,
        grant: usize,
    ) -> Option<Range<u64>> {
        let at = previous.as_ref().map(|hit| hit.start);
        let (starts, order) = match direction {
            Direction::Forward => (at.unwrap_or(0)..=u64::MAX, [0, 1]),
            Direction::Backward => (0..=at.unwrap_or(u64::MAX), [1, 0]),
        };
        let mut matcher = Matcher::new(re, direction, starts.clone(), previous);
        for comment in order.map(|owner| &COMMENTS[owner]) {
            if comment.end < *starts.start() || comment.start > *starts.end() {
                continue;
            }
            matcher.begin(comment.start);
            let mut kept = matcher.keep();
            let mut fuel = 1000;
            loop {
                fuel -= 1;
                assert!(fuel > 0, "no settled answer");
                let at = matcher.offset();
                assert!(at >= kept, "replay at {at} precedes kept {kept}");
                if at > comment.end {
                    break;
                }
                let end = comment.end.min(at + cut);
                let mut steps = grant;
                match matcher
                    .feed(slice(at..end), end == comment.end, &mut steps)
                    .expect("contiguous")
                {
                    Step::Hit(hit) => return Some(hit),
                    Step::Miss => break,
                    Step::NeedInput => assert!(end < comment.end, "input needed after the close"),
                    Step::Yield => (),
                    Step::Exhausted => panic!("no budget was set"),
                }
                assert!(
                    matcher.keep() >= kept,
                    "kept bytes were released and reclaimed"
                );
                kept = matcher.keep();
            }
        }
        None
    }

    fn all(re: &Regex, direction: Direction, cut: u64, grant: usize) -> Vec<(u64, u64)> {
        let (mut out, mut previous) = (Vec::new(), None);
        while let Some(hit) = next(re, direction, previous, cut, grant) {
            assert!(out.len() < 32, "no progress after {out:?}");
            out.push((hit.start, hit.end));
            previous = Some(hit);
        }
        out
    }

    #[test]
    fn repeats_follow_the_isolated_trace_in_both_directions_at_every_cut() {
        let every: Vec<(u64, u64)> = (0..=14).map(|at| (at, at)).collect();
        let cases: [(&str, &[(u64, u64)]); 13] = [
            (r"\*/(?=/\*)", &[]),
            (r"\*/(?!/\*)", &[(5, 7), (12, 14)]),
            (r"(?<=\*/)/\*", &[]),
            (r"(?<!\*/)/\*", &[(0, 2), (7, 9)]),
            (r"^/\*", &[(0, 2), (7, 9)]),
            (r"\*/$", &[(5, 7), (12, 14)]),
            // Both comments match the empty span at 7. It is reported once.
            (r"^|$", &[(0, 0), (7, 7), (14, 14)]),
            (r"(?<=\*/)", &[(7, 7), (14, 14)]),
            (r"(?=/\*)", &[(0, 0), (7, 7)]),
            (r"(?<=\*/)(?=/\*)", &[]),
            // A greedy match ends with its comment.
            (r"c.*", &[(4, 7)]),
            (r"q*", &every),
            // An empty end and a nonempty start share byte 7.
            (r"$|/\*d", &[(7, 7), (7, 10), (14, 14)]),
        ];
        for (pattern, expected) in cases {
            let re = regex(pattern);
            let mut reversed = expected.to_vec();
            reversed.reverse();
            for cut in 1..=8 {
                // One step per read, then no limit.
                for grant in [1, usize::MAX] {
                    assert_eq!(
                        all(&re, BOTH[0], cut, grant),
                        expected,
                        "{pattern} cut {cut} grant {grant}"
                    );
                    assert_eq!(
                        all(&re, BOTH[1], cut, grant),
                        reversed,
                        "{pattern} cut {cut} grant {grant}"
                    );
                }
            }
        }
    }

    #[test]
    fn an_open_comment_cannot_settle_its_end() {
        for (pattern, expected) in [(r"$", 7..7), (r"c.*", 4..7), (r"\*/(?!/\*)", 5..7)] {
            for direction in BOTH {
                let mut matcher = Matcher::new(&regex(pattern), direction, 0..=u64::MAX, None);
                matcher.begin(0);
                let mut grant = usize::MAX;
                // The next comment's opener must not be offered either.
                assert_eq!(
                    matcher.feed(slice(0..7), false, &mut grant),
                    Ok(Step::NeedInput),
                    "{pattern}"
                );
                assert_eq!(matcher.offset(), 7);
                assert_eq!(
                    matcher.feed(&[], true, &mut grant),
                    Ok(Step::Hit(expected.clone())),
                    "{pattern}"
                );
                assert_eq!(
                    matcher.feed(b"/", true, &mut grant),
                    Err(InputError::ChangedEnd)
                );
            }
        }
    }

    #[test]
    fn a_rejected_start_restarts_its_comment_and_keeps_the_replay() {
        // Forward from the empty end of the first comment. Its own answer
        // repeats, so the search resumes at 8 behind a two-byte lookbehind.
        let re = regex(r"(?<=\*/)");
        let mut matcher = Matcher::new(&re, Direction::Forward, 7..=u64::MAX, Some(7..7));
        matcher.begin(0);
        assert_eq!((matcher.offset(), matcher.keep()), (5, 5));
        let mut grant = usize::MAX;
        assert_eq!(matcher.feed(slice(5..7), true, &mut grant), Ok(Step::Yield));
        assert_eq!((matcher.offset(), matcher.keep()), (6, 6));
        assert_eq!(matcher.feed(slice(6..7), true, &mut grant), Ok(Step::Miss));

        // Without lookbehind the restart lies beyond the comment.
        let re = regex(r"$|/\*d");
        let mut matcher = Matcher::new(&re, Direction::Forward, 7..=u64::MAX, Some(7..7));
        matcher.begin(0);
        assert_eq!(matcher.feed(slice(7..7), true, &mut grant), Ok(Step::Yield));
        assert_eq!(matcher.offset(), 8);
        // The second comment answers at the same start with a longer span.
        matcher.begin(7);
        assert_eq!(matcher.offset(), 7);
        assert_eq!(
            matcher.feed(slice(7..14), true, &mut grant),
            Ok(Step::Hit(7..10))
        );

        // Backward from that span, the same comment has only earlier starts.
        let mut matcher = Matcher::new(&re, Direction::Backward, 0..=7, Some(7..10));
        matcher.begin(7);
        assert_eq!(matcher.feed(slice(7..14), true, &mut grant), Ok(Step::Miss));
        matcher.begin(0);
        assert_eq!(
            matcher.feed(slice(0..7), true, &mut grant),
            Ok(Step::Hit(7..7))
        );
    }

    #[test]
    fn a_comment_with_no_eligible_start_reads_nothing() {
        let re = regex(r"q*");
        let mut matcher = Matcher::new(&re, Direction::Backward, 0..=3, None);
        assert_eq!(matcher.feed(b"", true, &mut 1), Ok(Step::Miss));
        matcher.begin(7);
        assert_eq!((matcher.offset(), matcher.keep()), (7, 7));
        let mut grant = 9;
        assert_eq!(matcher.feed(slice(7..14), true, &mut grant), Ok(Step::Miss));
        assert_eq!(grant, 9);
        matcher.begin(0);
        grant = usize::MAX;
        assert_eq!(
            matcher.feed(slice(0..7), true, &mut grant),
            Ok(Step::Hit(3..3))
        );
    }
}
