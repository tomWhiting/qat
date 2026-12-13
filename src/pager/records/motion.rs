//! A reverse step cannot cancel an unresolved forward step. The forward
//! step may hit EOF without moving. Coalesce each run of keys, preserving
//! the order of turns until the actual endpoint is known.
use super::ROWS;
use std::io;

#[derive(Default)]
pub(super) struct Turns {
    #[expect(
        clippy::disallowed_types,
        reason = "reserve at most one viewport of direction pairs on the first pending reversal"
    )]
    runs: Vec<(usize, usize)>,
    full: bool,
}

impl Turns {
    pub fn clear(&mut self) {
        self.runs.clear();
        self.full = false;
    }

    pub const fn pending(&self) -> bool {
        !self.runs.is_empty()
    }

    pub const fn overflowed(&self) -> bool {
        self.full
    }

    pub fn reverse(&mut self, steps: usize) -> io::Result<()> {
        self.full = false;
        // Up(a), down(b), up(c) reduces to up(a-b+c) when both
        // upward legs cover b. Even if the whole collection is shorter
        // than b, both paths then end at the first row.
        if let Some((up, down)) = self.runs.last_mut()
            && *up >= *down
            && steps >= *down
        {
            *up = (*up - *down).saturating_add(steps);
            *down = 0;
        } else if self.runs.len() == ROWS {
            self.full = true;
        } else {
            if self.runs.capacity() == 0 {
                self.runs
                    .try_reserve_exact(ROWS)
                    .map_err(io::Error::other)?;
            }
            self.runs.push((steps, 0));
        }
        Ok(())
    }

    pub fn forward(&mut self, steps: usize) {
        self.full = false;
        let (_, down) = self.runs.last_mut().expect("pending reversal");
        *down = down.saturating_add(steps);
        // The same reduction with the directions exchanged.
        if let [.., (_, prev), (up, down)] = self.runs.as_mut_slice()
            && *prev >= *up
            && *down >= *up
        {
            *prev = (*prev - *up).saturating_add(*down);
            self.runs.pop();
        }
    }

    pub fn pop(&mut self) -> Option<(usize, usize)> {
        if self.runs.is_empty() {
            return None;
        }
        Some(self.runs.remove(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_turns_match_clamped_steps_at_both_edges() {
        // Four independent runs. Include a singleton collection.
        for [a, b, c, d] in (0_usize..256)
            .map(|bits| [0, 2, 4, 6].map(|shift| 1_usize + ((bits >> shift) & 3_usize)))
        {
            let mut turns = Turns::default();
            turns.reverse(a).expect("first");
            turns.forward(b);
            turns.reverse(c).expect("second");
            turns.forward(d);
            for end in 0..=8 {
                let step =
                    |at: usize, up: usize, down: usize| (at.saturating_sub(up) + down).min(end);
                for start in 0..=end {
                    let expected = step(step(start, a, b), c, d);
                    let got = turns
                        .runs
                        .iter()
                        .fold(start, |at, &(up, down)| step(at, up, down));
                    assert_eq!(got, expected);
                }
            }
        }
    }

    #[test]
    fn repeated_arrows_collapse_and_exhaustion_preserves_accepted_turns() {
        let mut turns = Turns::default();
        for _ in 0..ROWS * 4 {
            turns.reverse(1).expect("up");
            turns.forward(1);
        }
        assert_eq!(turns.pop(), Some((1, 1)));
        assert_eq!(turns.pop(), None);
        for i in 1..=ROWS {
            turns.reverse(2 * i - 1).expect("up");
            turns.forward(2 * i);
        }
        turns.reverse(2 * ROWS + 1).expect("full");
        assert!(turns.overflowed());
        for i in 1..=ROWS {
            assert_eq!(turns.pop(), Some((2 * i - 1, 2 * i)));
        }
        turns.clear();
        assert!(!turns.overflowed());
    }
}
