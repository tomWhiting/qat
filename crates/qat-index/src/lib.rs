//! LF checkpoints for a growing prefix of one stable byte source.
//!
//! All positions are (byte offset, number of LF bytes strictly before it).
//! Resume counting or selecting at the returned byte, even in mid-line.
//! The caller owns reads, cancellation, file changes and EOF validation.

#![forbid(unsafe_code)]

/// Maximum window length for [`Index::feed`] or [`Goal::advance`].
pub const MAX_FEED: usize = 16_384;

const WORDS: usize = 504;
const INITIAL_SHIFT: u32 = 8;
// An all-LF prefix at the densest possible rank still fits in 32 bits:
// 1008 checkpoints * 2^22 bytes < 2^32. Beyond that use whole words.
const PACKED_SHIFT: u32 = 22;

/// Byte offset and number of LF bytes strictly before that offset.
pub type Point = (u64, u64);

/// Resolve either coordinate of a position using bounded forward reads.
/// Keep the returned (byte offset, preceding LF count) pair between windows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Goal {
    /// Start of a one-based line. Zero also means the first line.
    Line(u64),
    /// Number of LF bytes strictly before this zero-based byte offset.
    Byte(u64),
}

impl Goal {
    /// Start from a checkpoint in the supplied source's index.
    #[must_use]
    pub const fn start(self, index: &Index) -> Point {
        match self {
            Self::Line(n) => index.for_line(n),
            Self::Byte(at) => index.for_byte(at),
        }
    }

    /// True at or beyond the target. A live origin may already be past it.
    /// The caller checks whether a line at the exclusive end exists.
    #[must_use]
    pub const fn reached(self, (byte, before): Point) -> bool {
        match self {
            Self::Line(n) => before >= n.saturating_sub(1),
            Self::Byte(at) => byte >= at,
        }
    }

    /// Supply bytes beginning exactly at the cursor from [`Self::start`] or
    /// a previous step. For a rolling source, begin at the retained offset
    /// and its preceding LF count, and pass no index. A satisfied goal stays
    /// put. Otherwise stop at the target or the end of the window.
    ///
    /// The optional index must cover the cursor and refer to the same stable
    /// source. A line search may index the whole window past its answer.
    /// Returns `None` if the rank exceeds the offset, the consumed byte
    /// range overflows, the window exceeds [`MAX_FEED`] or is empty before
    /// the goal, or an extension leaves a gap or disagrees on prefix rank.
    #[must_use]
    pub fn advance(self, point: Point, window: &[u8], index: Option<&mut Index>) -> Option<Point> {
        let (byte, before) = point;
        if before > byte || window.len() > MAX_FEED {
            return None;
        }
        if self.reached(point) {
            return Some(point);
        }
        if window.is_empty() {
            return None;
        }
        let len = match self {
            Self::Byte(at) => (at - byte).min(window.len() as u64),
            Self::Line(_) => window.len() as u64,
        };
        let end = byte.checked_add(len)?;
        let part = &window[..small(len)];
        let rank = if let Some(index) = index
            && index.prefix.0 < end
        {
            let (prefix, prior) = index.prefix;
            let skip = small(prefix.checked_sub(byte)?);
            // On replay, validate the overlap before publishing any suffix.
            let overlap = if skip == 0 { 0 } else { count(&part[..skip]) };
            if prior != before + overlap || !index.feed(prefix, &part[skip..]) {
                return None;
            }
            index.prefix.1
        } else {
            before + count(part)
        };
        if let Self::Line(n) = self
            && rank >= n - 1
        {
            let take = select(part, n - 1 - before)?;
            Some((byte + take as u64, n - 1))
        } else {
            Some((end, rank))
        }
    }
}

/// A fixed-size index, extended only as the caller supplies input.
///
/// Grid spacing starts at 256 bytes and doubles as capacity fills. Finding
/// a byte's rank or a known line start needs at most one spacing of replay,
/// which can take multiple reads on a large source.
pub struct Index {
    ranks: [u64; WORDS],
    prefix: Point,
    recent: [Point; 2],
    shift: u32,
}

const _: () = {
    assert!(size_of::<Index>() <= 4096);
};

impl Default for Index {
    fn default() -> Self {
        Self::new()
    }
}

impl Index {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            ranks: [0; WORDS],
            prefix: (0, 0),
            recent: [(0, 0); 2],
            shift: INITIAL_SHIFT,
        }
    }

    /// The next input offset and the LF count of all input accepted so far.
    #[must_use]
    pub const fn prefix(&self) -> Point {
        self.prefix
    }

    /// Extend the prefix. Return false without mutation on a gap, overlap,
    /// chunk larger than [`MAX_FEED`] or byte offset overflow.
    #[must_use]
    pub fn feed(&mut self, offset: u64, mut data: &[u8]) -> bool {
        if offset != self.prefix.0
            || data.len() > MAX_FEED
            || offset.checked_add(data.len() as u64).is_none()
        {
            return false;
        }
        while !data.is_empty() {
            let (at, rank) = self.prefix;
            // Moving from paired to whole words consumes a doubling by
            // itself. A full grid then needs a second doubling for space.
            while self.slots(at) == self.capacity() {
                let old = self.shift;
                self.coarsen();
                debug_assert!(self.shift > old);
                debug_assert!(self.capacity() >= WORDS);
            }
            let step = 1_u64 << self.shift;
            let room = step - (at & (step - 1));
            let take = room.min(data.len() as u64);
            let (part, rest) = data.split_at(small(take));
            debug_assert!(rest.len() < data.len());
            self.prefix = (at + take, rank + count(part));
            if take == room {
                self.push(self.slots(at), self.prefix.1);
            }
            data = rest;
        }
        true
    }

    /// The latest grid or prefix position no later than `byte`.
    #[must_use]
    pub const fn for_byte(&self, byte: u64) -> Point {
        if byte >= self.prefix.0 {
            self.prefix
        } else {
            self.point(self.slots(byte))
        }
    }

    /// Resume from here to find a one-based physical line (zero means one).
    /// Select `number - 1 - rank` more LF bytes, or none for an exact hit.
    /// A request beyond the indexed lines returns the prefix for further
    /// scanning. A result at EOF after a final LF is not a physical line.
    #[must_use]
    pub const fn for_line(&self, number: u64) -> Point {
        if number <= 1 {
            return (0, 0);
        }
        let goal = number - 1;
        if goal > self.prefix.1 {
            return self.prefix;
        }
        if self.recent[0].1 == goal {
            return self.recent[0];
        }
        if self.recent[1].1 == goal {
            return self.recent[1];
        }
        // Equal ranks can lie arbitrarily far into the requested line.
        // Only exact starts above may bypass replay of the target LF.
        let mut lo = 0;
        let mut hi = self.slots(self.prefix.0);
        while lo < hi {
            let remaining = hi - lo;
            let mid = usize::midpoint(lo, hi);
            if self.rank(mid) < goal {
                lo = mid + 1;
            } else {
                hi = mid;
            }
            debug_assert!(hi - lo < remaining);
        }
        self.point(lo)
    }

    /// Cache a verified one-based line start. The caller must establish
    /// that the preceding byte is LF and that its ordinal is `number - 1`.
    /// Line one is implicit. Ignore starts outside the indexed prefix.
    pub const fn remember_line(&mut self, number: u64, byte: u64) {
        if number > 1
            && byte <= self.prefix.0
            && number - 1 <= self.prefix.1
            && byte >= number - 1
            && number - 1 != self.recent[0].1
        {
            self.recent[1] = self.recent[0];
            self.recent[0] = (byte, number - 1);
        }
    }

    const fn slots(&self, byte: u64) -> usize {
        small(byte >> self.shift)
    }

    const fn capacity(&self) -> usize {
        if self.shift <= PACKED_SHIFT {
            WORDS * 2
        } else {
            WORDS
        }
    }

    const fn point(&self, slots: usize) -> Point {
        if slots == 0 {
            (0, 0)
        } else {
            ((slots as u64) << self.shift, self.rank(slots - 1))
        }
    }

    const fn rank(&self, i: usize) -> u64 {
        if self.shift <= PACKED_SHIFT {
            (self.ranks[i / 2] >> (i % 2 * 32)) & 0xffff_ffff
        } else {
            self.ranks[i]
        }
    }

    const fn push(&mut self, i: usize, rank: u64) {
        if self.shift > PACKED_SHIFT {
            self.ranks[i] = rank;
        } else if i.is_multiple_of(2) {
            self.ranks[i / 2] = rank;
        } else {
            self.ranks[i / 2] |= rank << 32;
        }
    }

    fn coarsen(&mut self) {
        // Retain every second checkpoint. Each read consumes an entire
        // old word or a pair of words, so writes cannot clobber future reads.
        let paired = self.shift <= PACKED_SHIFT;
        let keep = self.capacity() / 2;
        self.shift += 1;
        for i in 0..keep {
            let rank = if paired {
                self.ranks[i] >> 32
            } else {
                self.ranks[2 * i + 1]
            };
            self.push(i, rank);
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "only grid slots (<=1008) and feed lengths (<=16384)"
)]
const fn small(n: u64) -> usize {
    n as usize
}

/// Count LF bytes. CR, NUL and malformed text have no special meaning.
#[must_use]
pub fn count(data: &[u8]) -> u64 {
    let (blocks, tail) = data.as_chunks::<64>();
    let mut rank = 0;
    for run in blocks.chunks(255) {
        // Independent lanes admit vectorisation. At most 255 hits per
        // lane bound the entire subtotal at 64 * 255 = 16,320.
        let mut lanes = [0_u8; 64];
        for block in run {
            for i in 0..64 {
                lanes[i] += u8::from(block[i] == b'\n');
            }
        }
        rank += u64::from(lanes.into_iter().map(u16::from).sum::<u16>());
    }
    tail.iter()
        .fold(rank, |n, &byte| n + u64::from(byte == b'\n'))
}

/// Byte length through the one-based `kth` LF, including that LF.
/// Zero requests no advance and returns `Some(0)` even on empty input.
/// Return `None` if the slice has fewer than `kth` LF bytes.
#[must_use]
pub fn select(data: &[u8], mut kth: u64) -> Option<usize> {
    if kth == 0 {
        return Some(0);
    }
    if kth > data.len() as u64 {
        return None;
    }
    // Count past complete blocks, then resolve at most 64 bytes in order.
    let mut at = skip::<512>(data, &mut kth);
    at += skip::<64>(&data[at..], &mut kth);
    for (pos, &byte) in data[at..].iter().enumerate() {
        if byte == b'\n' {
            kth -= 1;
            if kth == 0 {
                return Some(at + pos + 1);
            }
        }
    }
    None
}

fn skip<const N: usize>(data: &[u8], kth: &mut u64) -> usize {
    let mut at = 0;
    for block in data.as_chunks::<N>().0 {
        let hits = count(block);
        if hits >= *kth {
            break;
        }
        *kth -= hits;
        at += N;
    }
    at
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs {
    use super::*;

    // Each pair shares one machine word. The second lane can be published
    // after the first even if a previous coarsening left a stale high lane.
    #[kani::proof]
    fn paired_ranks_survive_reuse() {
        let mut index = Index::new();
        let pair: usize = kani::any();
        kani::assume(pair < WORDS);
        let first = u64::from(kani::any::<u32>());
        let second = u64::from(kani::any::<u32>());
        index.ranks[pair] = kani::any();
        index.push(pair * 2, first);
        assert!(index.rank(pair * 2) == first);
        index.push(pair * 2 + 1, second);
        assert!(index.rank(pair * 2) == first);
        assert!(index.rank(pair * 2 + 1) == second);
    }
}
