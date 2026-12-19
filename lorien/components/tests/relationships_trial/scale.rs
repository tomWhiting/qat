//! Eight visible revisions, including at the far end of the index.
//! Count every materialised record inside the source, even during `count()`.
use super::query::{Link, Lookup, Page, Question, Source, page};
use super::{FILE_B, incoming};
use std::cell::Cell;

const WIDTH: usize = 8;
type Visible = Page<u64, WIDTH>;
type Record = (Link, u64);

// A simulated index on changes to one file. Even slots are private.
// The permitted rank maps directly to an odd slot. Neither the ID nor the
// explanation exposes the slot. The basis is an inline change reference.
#[derive(Default)]
struct Index {
    records: usize,
    counts: Cell<usize>,
    reads: Cell<usize>,
    scan_count: bool,
    limit: Option<usize>,
}

impl Index {
    fn record(&self, slot: usize) -> Option<Record> {
        if slot >= self.records || self.limit.is_some_and(|limit| self.reads.get() >= limit) {
            return None;
        }
        self.reads.set(self.reads.get() + 1);
        let rank = u64::try_from(slot / 2).ok()?;
        let id = if slot % 2 == 1 {
            rank + 1
        } else {
            u64::MAX - rank
        };
        let link = Link {
            id,
            from: rank + 1_001,
            to: FILE_B,
        };
        (slot % 2 == 1).then_some((link, rank + 2_001))
    }

    const fn within_budget(&self, retained: &Visible) -> bool {
        self.counts.get() == 1
            && self.reads.get() <= WIDTH
            && size_of_val(self) + size_of_val(retained) <= 1024
    }
}

impl Source for Index {
    type Basis = u64;

    fn count(&self, q: Question) -> usize {
        self.counts.set(self.counts.get() + 1);
        if q != incoming(FILE_B) {
            return 0;
        }
        if self.scan_count {
            // Broken control. One innocent count request hides a full scan.
            return (0..self.records)
                .filter(|&i| self.record(i).is_some())
                .count();
        }
        self.records / 2
    }

    fn read(&self, q: Question, key: Lookup) -> Option<Record> {
        if q != incoming(FILE_B) {
            return None;
        }
        let rank = match key {
            Lookup::Row(index) => index,
            Lookup::Id(id) => usize::try_from(id.checked_sub(1)?).ok()?,
        };
        self.record(rank.checked_mul(2)?.checked_add(1)?)
    }
}

#[test]
fn read_only_the_requested_window_including_the_last_one() {
    let q = incoming(FILE_B);
    let mut first = None;
    for records in [1_000, 1_000_000] {
        for offset in [0, records / 2 - WIDTH] {
            let index = Index {
                records,
                ..Index::default()
            };
            let result = page::<WIDTH, _>(&index, q, offset).expect("visible window");
            assert_eq!(result.total, records / 2);
            assert_eq!(index.reads.get(), WIDTH);
            assert!(index.within_budget(&result));
            println!(
                "{records} records, offset {offset}, {} count, {} reads ({} B), page {} B, source {} B",
                index.counts.get(),
                index.reads.get(),
                index.reads.get() * size_of::<Record>(),
                size_of_val(&result),
                size_of_val(&index)
            );
            if offset == 0 {
                assert_eq!(*first.get_or_insert(result.rows), result.rows);
            }
            let (held, basis) = result.rows[WIDTH - 1].expect("last requested row");
            let ordinal = u64::try_from(offset + WIDTH).expect("fixture range");
            assert_eq!(held.destination, ordinal + 1_000);
            assert_eq!(basis, ordinal + 2_000);
            assert_eq!(held.open(&index), Some((held.destination, basis)));
            assert_eq!(index.reads.get(), WIDTH + 1);

            let scan = Index {
                records,
                scan_count: true,
                ..Index::default()
            };
            let same = page::<WIDTH, _>(&scan, q, offset).expect("scan result");
            assert_eq!(same, result);
            assert_eq!(scan.reads.get(), records + WIDTH);
            assert!(!scan.within_budget(&same));
            println!("Identical page rejected at {} reads", scan.reads.get());
        }
    }
}

#[test]
fn a_summary_fetches_no_detail_and_exhaustion_cannot_publish_half_a_page() {
    let q = incoming(FILE_B);
    let source = Index {
        records: 1_000_000,
        limit: Some(3),
        ..Index::default()
    };
    let summary = page::<0, _>(&source, q, 0).expect("summary");
    assert_eq!(summary.total, 500_000);
    let end = page::<WIDTH, _>(&source, q, usize::MAX).expect("past end");
    assert_eq!(end.rows, [None; WIDTH]);
    assert_eq!(source.reads.get(), 0);
    assert!(page::<WIDTH, _>(&source, q, 0).is_none());
    assert_eq!(source.reads.get(), 3);
    assert_eq!(page::<0, _>(&source, q, 0), Some(summary));
    assert_eq!(source.read(q, Lookup::Id(u64::MAX)), None);
}

#[test]
fn indexed_pages_match_the_permitted_stream_across_partial_pages() {
    // The small reference resolves ordinals by walking actual records.
    for records in 0..=35 {
        for offset in 0..=records / 2 + 1 {
            let source = Index {
                records,
                ..Index::default()
            };
            let q = incoming(FILE_B);
            let result = page::<WIDTH, _>(&source, q, offset).expect("page");
            assert!(source.within_budget(&result));
            let mut expected = (0..records).filter_map(|i| source.record(i)).skip(offset);
            for row in result.rows {
                assert_eq!(
                    row.map(|(address, basis)| (address.id, address.destination, basis)),
                    expected
                        .next()
                        .map(|(link, basis)| (link.id, link.from, basis))
                );
            }
        }
    }
}
