//! Physical rows before a position, last first. LF ends a row and stays
//! with it. A final row may lack one. Nothing follows a final LF.
use qat_source::pages::{LIMIT, Pages};
use std::io;
use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// The next earlier row, including its LF when present.
    Row(Range<u64>),
    /// The byte budget is spent. Call again to continue the same row.
    Yield,
    /// No row precedes the start of the source.
    End,
    /// The next earlier row, or its head, is no longer retained.
    Expired,
}

/// Two words of state. Terminal steps repeat without reading.
#[cfg_attr(test, derive(Clone))]
pub(super) struct Reverse {
    // Exclusive end of the row being sought.
    end: u64,
    // Every byte in `at..end - 1` has been examined and is not LF. The
    // byte at `end - 1` belongs to the row whatever it is.
    at: u64,
}

impl Reverse {
    /// Seek rows that end at or before `before`, which is exclusive.
    pub const fn new(before: u64) -> Self {
        Self {
            end: before,
            at: before.saturating_sub(1),
        }
    }

    /// Examine at most `budget` bytes, charging one for each, and never the
    /// same byte twice. A row needs its LF-free length and one more.
    ///
    /// # Errors
    /// Reports reads, file changes and a position beyond the source.
    pub fn next(&mut self, pages: &mut Pages, budget: &mut usize) -> io::Result<Step> {
        let start = pages.start();
        if self.end <= start {
            return Ok(if self.end == 0 {
                Step::End
            } else {
                Step::Expired
            });
        }
        if self.at < start {
            return Ok(Step::Expired);
        }
        // A file cache refilled below this row would end at the scan and
        // then miss on a forward read of every short row found. Ask for
        // the row's last byte first, so a refill ends a window above it.
        if self.at + 1 == self.end && *budget > 0 {
            pages.window(self.at)?;
        }
        loop {
            if self.at == start {
                // Only a rolled source can lose the head of its first row.
                if start > 0 && pages.at(start)?.is_some_and(|slice| slice.continued) {
                    return Ok(Step::Expired);
                }
                return Ok(self.row(start));
            }
            if *budget == 0 {
                return Ok(Step::Yield);
            }
            let room = usize::try_from((self.at - start).min(LIMIT as u64)).expect("one window");
            let n = room.min(*budget);
            let low = self.at - n as u64;
            let bytes = &pages.window(low)?[..n];
            if let Some(i) = bytes.iter().rposition(|&b| b == b'\n') {
                *budget -= n - i;
                return Ok(self.row(low + i as u64 + 1));
            }
            *budget -= n;
            self.at = low;
        }
    }

    // The LF before `head` is already examined and ends the next row.
    const fn row(&mut self, head: u64) -> Step {
        let row = head..self.end;
        self.end = head;
        self.at = head.saturating_sub(1);
        Step::Row(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn feed(pages: &mut Pages, mut input: &[u8]) {
        while !input.is_empty() {
            pages.ingest(&mut input, pages.end()).expect("ingest");
        }
    }

    fn live(data: &[u8]) -> Pages {
        let mut pages = Pages::live().expect("history");
        feed(&mut pages, data);
        pages
    }

    /// A forward split, reversed. Rows that end at or before `before`.
    fn reference(data: &[u8], before: usize) -> Vec<Range<u64>> {
        let mut at = 0;
        let rows = data[..before].split_inclusive(|&b| b == b'\n').map(|row| {
            at += row.len();
            (at - row.len()) as u64..at as u64
        });
        let mut rows: Vec<_> = rows.collect();
        rows.reverse();
        rows
    }

    /// Rows, bytes charged and the terminal step, at a fixed grant.
    fn walk(pages: &mut Pages, before: u64, grant: usize) -> (Vec<Range<u64>>, usize, Step) {
        let mut reverse = Reverse::new(before);
        let (mut rows, mut spent) = (Vec::new(), 0);
        // Each nonterminal step either charges a byte or returns a row.
        let mut fuel = 2 * before + 2;
        loop {
            assert!(fuel > 0, "reverse walk stalled");
            fuel -= 1;
            let mut budget = grant;
            let step = reverse.next(pages, &mut budget).expect("step");
            spent += grant - budget;
            match step {
                Step::Row(row) => rows.push(row),
                Step::Yield => assert_eq!(budget, 0, "yielded with budget left"),
                last => {
                    // Terminal steps repeat, funded or not, without charge.
                    let left = budget;
                    assert_eq!(reverse.next(pages, &mut budget).expect("repeat"), last);
                    assert_eq!(budget, left);
                    assert_eq!(reverse.next(pages, &mut 0).expect("unfunded"), last);
                    return (rows, spent, last);
                }
            }
        }
    }

    #[test]
    fn rows_match_a_forward_split_from_every_boundary_at_every_grant() {
        let mut data = b"\n\nab\r\n\n{\"k\":1}\n".to_vec();
        data.extend(vec![b'x'; 2 * LIMIT + 5]);
        data.extend(b"\n\ntail");
        let mut pages = live(&data);
        let boundaries =
            (0..=data.len()).filter(|&i| i == data.len() || data[..i].ends_with(b"\n"));
        for before in boundaries.chain([0, 3]) {
            for grant in [1, 7, LIMIT - 1, LIMIT, LIMIT + 1, usize::MAX] {
                let (rows, spent, last) = walk(&mut pages, before as u64, grant);
                assert_eq!(
                    rows,
                    reference(&data, before),
                    "before {before} grant {grant}"
                );
                assert_eq!(last, Step::End);
                // Every earlier byte is examined once. The last is never read.
                assert_eq!(spent, before.saturating_sub(1), "before {before}");
            }
        }
        assert!(
            Reverse::new(data.len() as u64 + 1 + LIMIT as u64)
                .next(&mut pages, &mut 1)
                .is_err()
        );
    }

    #[test]
    fn a_rolled_source_ends_at_its_first_whole_row() {
        let mut seen = [false; 2];
        // The retained start moves with the length of the final row.
        for pad in 0..7 {
            // Vary only the cut at the floor. A long final row avoids
            // materialising a second copy of every short line in history.
            let mut data = b"abcdef\n".repeat(6000);
            data.resize(1 << 20, b't');
            data.extend(vec![b't'; pad]);
            let mut pages = live(&data);
            let start = usize::try_from(pages.start()).expect("test offset");
            assert!(start > 7);
            let whole = data[start - 1] == b'\n';
            seen[usize::from(whole)] = true;
            let mut expected = reference(&data, data.len());
            expected.retain(|row| row.start > start as u64 || whole && row.start == start as u64);
            let (rows, _, last) = walk(&mut pages, data.len() as u64, 4096);
            assert_eq!(rows.len(), expected.len(), "pad {pad}");
            assert_eq!(rows, expected, "pad {pad}");
            assert_eq!(last, Step::Expired);
            for before in [start, start - 1, 1] {
                let (rows, spent, last) = walk(&mut pages, before as u64, 4096);
                assert_eq!((rows, spent, last), (Vec::new(), 0, Step::Expired));
            }
            assert_eq!(walk(&mut pages, 0, 4096).2, Step::End);
        }
        assert_eq!(seen, [true; 2]);
    }

    #[test]
    fn eviction_between_grants_expires_a_partial_row() {
        let mut data = b"head\n".to_vec();
        data.extend(vec![b'x'; 3 * LIMIT]);
        data.push(b'\n');
        let mut pages = live(&data);
        let mut reverse = Reverse::new(pages.end());
        let mut budget = LIMIT;
        assert_eq!(
            reverse.next(&mut pages, &mut budget).expect("partial"),
            Step::Yield
        );
        assert_eq!(budget, 0);
        // Without new input the same row completes.
        let mut resumed = reverse.clone();
        let mut rest = usize::MAX;
        let step = resumed.next(&mut pages, &mut rest).expect("resumed");
        assert_eq!(step, Step::Row(5..data.len() as u64));
        assert_eq!(usize::MAX - rest, 2 * LIMIT + 1);
        // Lose the scan cursor but keep the row end. A test that
        // evicts both only exercises the earlier end-of-history guard.
        let cursor = data.len() as u64 - 1 - LIMIT as u64;
        for _ in 0..=1024 {
            if pages.start() > cursor {
                break;
            }
            feed(&mut pages, &[b'y'; 1024]);
        }
        assert!(cursor < pages.start() && pages.start() < data.len() as u64);
        let mut budget = LIMIT;
        assert_eq!(
            reverse
                .next(&mut pages, &mut budget)
                .expect("partial eviction"),
            Step::Expired
        );
        assert_eq!(budget, LIMIT);
        feed(&mut pages, &vec![b'y'; 2 * LIMIT]);
        assert!(pages.start() > data.len() as u64);
        let mut budget = LIMIT;
        assert_eq!(
            reverse.next(&mut pages, &mut budget).expect("evicted"),
            Step::Expired
        );
        assert_eq!(budget, LIMIT);
    }

    #[test]
    fn a_file_walk_interleaves_with_forward_reads_of_each_row() {
        let path = std::env::temp_dir().join(format!("qat-reverse-{}", std::process::id()));
        let mut file = std::fs::File::create_new(&path).expect("private input");
        std::fs::remove_file(&path).expect("unlink owned test input");
        let mut data = Vec::new();
        for i in 0..6000_usize {
            data.extend(std::iter::repeat_n(b'r', i * 37 % 101));
            data.push(b'\n');
        }
        data.extend(vec![b'w'; 5 * LIMIT]);
        data.extend(b"\n\n{}\nlast");
        file.write_all(&data).expect("populate input");
        let mut pages = Pages::file(file).expect("cache");
        let mut expected = reference(&data, data.len()).into_iter();
        let mut reverse = Reverse::new(pages.end());
        let mut spent = 0;
        loop {
            let mut budget = 3000;
            let step = reverse.next(&mut pages, &mut budget).expect("step");
            spent += 3000 - budget;
            match step {
                Step::Row(row) => {
                    assert_eq!(Some(row.clone()), expected.next());
                    let bytes = &data[usize::try_from(row.start).expect("offset")
                        ..usize::try_from(row.end).expect("end")];
                    let n = bytes.len().min(LIMIT);
                    let window = pages.window(row.start).expect("forward read");
                    assert_eq!(&window[..n], &bytes[..n]);
                }
                Step::Yield => assert_eq!(budget, 0),
                last => {
                    assert_eq!(last, Step::End);
                    break;
                }
            }
        }
        assert_eq!(expected.next(), None);
        assert_eq!(spent, data.len() - 1);
    }
}
