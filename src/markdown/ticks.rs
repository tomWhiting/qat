//! Index the last occurrence of each backtick width. A failed opener
//! used to retry every shorter suffix against the entire remaining line.
//! Whole prose is limited to a reader window. Wider runs are sparse.
use crate::reader::CHUNK;

const SMALL: usize = 128;
const _: () = assert!(CHUNK >= qat_source::pages::LIMIT && CHUNK <= u16::MAX as usize);

pub(super) struct Ticks {
    last: [u16; SMALL],
    wide: [(u16, u16); CHUNK / SMALL],
}

fn runs(text: &[u8]) -> impl Iterator<Item = (usize, usize)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        at += text[at..].iter().position(|&b| b == b'`')?;
        let start = at;
        at += width(&text[at..]);
        Some((start, at - start))
    })
}

pub(super) fn width(text: &[u8]) -> usize {
    text.iter().take_while(|&&b| b == b'`').count()
}

impl Ticks {
    pub(super) fn new(text: &[u8]) -> Self {
        #[cfg(test)]
        super::PROBES.set(super::PROBES.get() + text.len());
        let mut index = Self {
            last: [0; SMALL],
            wide: [(0, 0); CHUNK / SMALL],
        };
        let mut wide = index.wide.iter_mut();
        for (start, len) in runs(text) {
            let end = u16::try_from(start + len).expect("whole Markdown window");
            if len <= SMALL {
                index.last[len - 1] = end;
            } else {
                *wide
                    .next()
                    .expect("each wide run consumes more than SMALL bytes") =
                    (u16::try_from(len).expect("window"), end);
            }
        }
        index
    }

    // Preserve the longest suffix of this opener with an exact closer.
    // A wide lookup costs at most SMALL comparisons for > SMALL ticks.
    pub(super) fn span(&self, text: &[u8], end: usize, len: usize) -> Option<(usize, usize)> {
        let wide = if len > SMALL {
            self.wide
                .iter()
                .filter_map(|&(n, at)| {
                    (usize::from(at) > end && usize::from(n) <= len).then_some(usize::from(n))
                })
                .max()
        } else {
            None
        };
        let chosen = wide.or_else(|| {
            (1..=len.min(SMALL))
                .rev()
                .find(|&n| usize::from(self.last[n - 1]) > end)
        })?;
        // Only a successful span scans forward. The caller consumes that
        // whole span, so no closer search revisits this range at this depth.
        let (offset, _) = runs(&text[end..]).find(|&(_, n)| n == chosen)?;
        #[cfg(test)]
        super::PROBES.set(super::PROBES.get() + offset + chosen);
        Some((chosen, end + offset))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_index_covers_both_sides_of_the_split() {
        for n in [SMALL - 1, SMALL, SMALL + 1, CHUNK / 2 - 1] {
            let mut input = vec![b'`'; n + 1];
            input.push(b'x');
            input.extend(std::iter::repeat_n(b'`', n));
            assert_eq!(
                Ticks::new(&input).span(&input, n + 1, n + 1),
                Some((n, n + 2))
            );
        }
    }

    proptest::proptest! {
        // Include suffix starts after escapes. Try each width and every
        // possible closing position as the original renderer did.
        #[test]
        fn longest_matching_suffix(src in "[a` ]{1,80}") {
            let text=src.as_bytes();
            let index=Ticks::new(text);
            for start in 0..text.len() {
                let n=width(&text[start..]);
                if n==0 {continue;}
                let end=start+n;
                let want=(1..=n).rev().find_map(|w| {
                    (end..text.len()).find(|&at| {
                        text[at-1]!=b'`' && width(&text[at..])==w
                    }).map(|at|(w,at))
                });
                proptest::prop_assert_eq!(index.span(text,end,n),want);
            }
        }
    }
}
