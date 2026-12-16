//! Geometry over a caller's cached row starts.
//!
//! Keep one [`Anchor`] per view and borrow fresh geometry after layout
//! changes. Following a cursor, choosing a page step and remapping edited
//! or evicted items stay with the caller. All positions are zero-based.
//!
//! ```
//! use qat_view::viewport::{Anchor, Viewport};
//!
//! let view = Viewport { starts: &[0, 2], total: 5, height: 2 };
//! let (item, row) = view.locate(view.bottom()).expect("first row of last page");
//! let held = Anchor { item, offset: [0, 8, 16][row] };
//! // After a wider layout, byte eight is on the first row of the same item.
//! assert_eq!(held.item, 1);
//! assert_eq!(held.row(&[0, 12]), Some(0));
//! ```

#[cfg(verus_only)]
use vstd::math::{max, min};
#[cfg(verus_only)]
use vstd::prelude::*;

#[cfg(verus_only)]
verus! {
    pub open spec fn ordered(starts: &[usize]) -> bool {
        forall|i: int, j: int| 0 <= i < j < starts.len() ==> starts[i] <= starts[j]
    }
}

// Return the number of starts at or before the position. Both lookups
// use this upper bound so a run of ties always picks the final entry.
#[cfg_attr(verus_only, verus_spec(n =>
    ensures
        n <= starts.len(),
        ordered(starts) ==> forall|i: int| 0 <= i < starts.len() ==>
            ((i < n) == (starts[i] <= position)),
))]
const fn upper_bound(starts: &[usize], position: usize) -> usize {
    let mut low = 0;
    let mut high = starts.len();
    #[cfg_attr(verus_only, verus_spec(
        invariant
            low <= high <= starts.len(),
            ordered(starts) ==> forall|i: int| 0 <= i < low ==> starts[i] <= position,
            ordered(starts) ==> forall|i: int| high <= i < starts.len() ==> starts[i] > position,
        decreases high - low,
    ))]
    while low < high {
        #[cfg(verus_only)]
        proof_decl! { let ghost width = high - low; }
        let middle = low + (high - low) / 2;
        if starts[middle] <= position {
            low = middle + 1;
        } else {
            high = middle;
        }
        #[cfg(verus_only)]
        proof! { assert(2 * (high - low) <= width); }
    }
    low
}

/// Stable place while the item's identity and source bytes are unchanged.
#[cfg_attr(verus_only, verus_verify)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Anchor {
    /// Index in the caller's item list.
    pub item: usize,
    /// Byte offset in the item's source, independent of styling and width.
    pub offset: usize,
}

impl Anchor {
    /// Recover the local row after rewrapping. Pass the item's nondecreasing
    /// row-start byte offsets. Ties choose the last row. Offsets outside
    /// the range clamp to the nearest end. An empty item has no row.
    #[must_use]
    #[cfg_attr(verus_only, verus_spec(r =>
        ensures match r {
            Some(row) => row < offsets.len() && (ordered(offsets) ==>
                (row == 0 || offsets[row as int] <= self.offset)
                && forall|i: int| row < i < offsets.len() ==> offsets[i] > self.offset),
            None => offsets.len() == 0,
        },
    ))]
    pub const fn row(self, offsets: &[usize]) -> Option<usize> {
        if offsets.is_empty() {
            None
        } else {
            Some(upper_bound(offsets, self.offset).saturating_sub(1))
        }
    }
}

/// A borrowed layout. Construction takes constant time and space. The host
/// supplies the same layout revision for item starts and source offsets.
#[cfg_attr(verus_only, verus_verify)]
#[derive(Clone, Copy, Debug)]
pub struct Viewport<'a> {
    /// First display row of each item, in nondecreasing order. Equal starts
    /// skip zero-height items. No sentinel is required.
    pub starts: &'a [usize],
    /// Number of display rows in the laid-out content.
    pub total: usize,
    /// Rows available to the view, excluding any fixed rows.
    pub height: usize,
}

impl Viewport<'_> {
    /// Find an item and its local row in logarithmic time. A gap before
    /// the first item or a position beyond the content has no hit.
    #[must_use]
    #[cfg_attr(verus_only, verus_spec(r =>
        ensures match r {
            Some((item, row)) => flat < self.total && item < self.starts.len()
                && self.starts[item as int] + row == flat
                && (ordered(self.starts) ==> forall|i: int|
                    item < i < self.starts.len() ==> self.starts[i] > flat),
            None => flat >= self.total || self.starts.len() == 0
                || (ordered(self.starts) ==> self.starts[0] > flat),
        },
    ))]
    pub fn locate(self, flat: usize) -> Option<(usize, usize)> {
        if flat >= self.total {
            return None;
        }
        let item = upper_bound(self.starts, flat).checked_sub(1)?;
        Some((item, flat.checked_sub(self.starts[item])?))
    }

    /// Top row that places the end at the bottom, or zero if all rows fit.
    /// A hidden view can still hold the last row.
    #[must_use]
    #[cfg_attr(verus_only, verus_spec(r =>
        ensures r == max(0, self.total - max(1, self.height as int)),
    ))]
    pub const fn bottom(self) -> usize {
        self.total
            .saturating_sub(if self.height == 0 { 1 } else { self.height })
    }

    /// Clamp the old top to the content, then move by signed rows.
    /// Every row can reach the top. Clamp the result to [`Self::bottom`]
    /// to keep a full page. An empty view stays at zero.
    #[must_use]
    #[cfg_attr(verus_only, verus_spec(r =>
        ensures ({
            let last = max(0, self.total - 1);
            r == min(last, max(0, min(last, top as int) + delta))
        }),
    ))]
    pub fn scroll(self, top: usize, delta: i64) -> usize {
        let last = self.total.saturating_sub(1);
        if delta < 0 {
            // Widen before negating so even i64::MIN has a positive distance.
            let distance = usize::try_from(-i128::from(delta)).unwrap_or(usize::MAX);
            top.min(last).saturating_sub(distance)
        } else {
            let distance = usize::try_from(delta).unwrap_or(usize::MAX);
            top.saturating_add(distance).min(last)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Anchor, Viewport};

    #[test]
    fn cached_lookup_agrees_with_enumerating_every_row() {
        for a in 0..=4 {
            for b in 0..=4 {
                for c in 0..=4 {
                    let view = Viewport {
                        starts: &[0, a, a + b],
                        total: a + b + c,
                        height: 2,
                    };
                    let mut flat = 0;
                    for (item, len) in [a, b, c].into_iter().enumerate() {
                        for row in 0..len {
                            assert_eq!(view.locate(flat), Some((item, row)));
                            flat += 1;
                        }
                    }
                    assert_eq!(view.locate(flat), None);
                }
            }
        }
    }

    #[test]
    fn anchors_survive_independent_reflow() {
        let narrow = Viewport {
            starts: &[0, 3],
            total: 6,
            height: 2,
        };
        let (item, row) = narrow.locate(narrow.scroll(2, 3)).expect("last row");
        let held = Anchor {
            item,
            offset: [0, 5, 9][row],
        };
        let wide = Viewport {
            starts: &[0, 1],
            total: 3,
            height: 4,
        };
        let new_row = held.row(&[0, 8]).expect("wrapped item");
        assert_eq!(wide.starts[held.item] + new_row, 2);
        assert_eq!(wide.bottom(), 0);
        assert_eq!(narrow.bottom(), 4);
        assert_eq!(held.row(&[0, 5, 9]), Some(2));
        assert_eq!(held.row(&[0, 3, 9, 9]), Some(3));
        assert_eq!(held.row(&[10, 13]), Some(0));
        assert_eq!(held.row(&[]), None);
    }

    #[test]
    fn missing_rows_and_extreme_motion() {
        let empty = Viewport {
            starts: &[],
            total: 0,
            height: 0,
        };
        assert_eq!(empty.locate(0), None);
        assert_eq!(empty.bottom(), 0);
        assert_eq!(empty.scroll(usize::MAX, i64::MAX), 0);
        let view = Viewport {
            starts: &[3],
            total: 8,
            height: 0,
        };
        assert_eq!(view.bottom(), 7);
        assert_eq!(view.locate(2), None);
        assert_eq!(view.locate(usize::MAX), None);
        assert_eq!(view.scroll(usize::MAX, i64::MAX), 7);
        assert_eq!(view.scroll(4, i64::MIN), 0);
        assert_eq!(view.scroll(6, -2), 4);
        assert_eq!(view.scroll(usize::MAX, -2), 5);
        let long = Viewport {
            starts: &[0],
            total: usize::MAX,
            height: 1,
        };
        assert_eq!(long.scroll(usize::MAX - 2, 4), usize::MAX - 1);
        assert_eq!(
            Anchor {
                item: 0,
                offset: usize::MAX
            }
            .row(&[0, 8]),
            Some(1)
        );
    }
}
