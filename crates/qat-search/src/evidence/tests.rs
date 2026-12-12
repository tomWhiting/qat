use super::{CAPACITY, Direction, Evidence, Pattern, Scan};
use Direction::{Backward, Forward};

fn reference(data: &[u8], needle: &[u8], direction: Direction, origin: u64) -> Option<u64> {
    let mut starts = data
        .windows(needle.len())
        .enumerate()
        .filter_map(|(i, bytes)| (bytes == needle).then_some(i as u64));
    match direction {
        Forward => starts.find(|&at| at >= origin),
        Backward => starts.rfind(|&at| at <= origin),
    }
}

fn step(
    history: &mut Evidence,
    cursor: &mut Scan,
    pattern: &Pattern,
    data: &[u8],
    budget: usize,
) -> Option<u64> {
    let window = cursor.next_window(budget)?;
    let start = usize::try_from(window.start).expect("test offset");
    let end = usize::try_from(window.end).expect("test offset");
    let hit = cursor.feed(pattern, &data[start..end]);
    history.record(cursor, hit);
    hit
}

fn words(n: usize) -> impl Iterator<Item = Vec<u8>> {
    (0..1_usize << n).map(move |bits| {
        (0..n)
            .map(|i| if bits & (1 << i) == 0 { 0 } else { 255 })
            .collect()
    })
}

#[test]
fn every_second_query_after_every_cut_matches_scalar_search() {
    let patterns: Vec<_> = (1..=3)
        .flat_map(words)
        .map(|word| Pattern::new(&word).expect("test query"))
        .collect();
    for data in (0..=5).flat_map(words) {
        let end = data.len() as u64;
        for direction in [Forward, Backward] {
            for origin in 0..=end {
                for old in &patterns {
                    for new in &patterns {
                        let expected = reference(&data, new.bytes(), direction, origin);
                        for budget in 0..=data.len() {
                            let mut history = Evidence::new();
                            let mut scan = history.scan(0, direction, origin, end, old);
                            step(&mut history, &mut scan, old, &data, budget);
                            let mut next = history.scan(0, direction, origin, end, new);
                            let hit = step(&mut history, &mut next, new, &data, usize::MAX);
                            assert_eq!(
                                hit,
                                expected,
                                "{direction:?} from {origin} in {data:?}, budget={budget}, {:?} -> {:?}",
                                old.bytes(),
                                new.bytes()
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn backspace_and_sibling_edits_restore_only_shared_evidence() {
    let data = b"___ay___ax___ay___";
    let end = data.len() as u64;
    for (direction, origin, nearest) in [(Forward, 0, 3), (Backward, end, 13)] {
        let mut history = Evidence::default();
        for (needle, resume, expected) in [
            (b"a".as_slice(), origin, Some(nearest)),
            (b"ax", nearest, Some(8)),
            (b"axx", 8, None),
            (b"ax", 8, Some(8)),
            (b"ay", nearest, Some(nearest)),
            (b"a", nearest, Some(nearest)),
        ] {
            let pattern = Pattern::new(needle).expect("test query");
            let mut scan = history.scan(1, direction, origin, end, &pattern);
            let window = scan.next_window(1).expect("remaining candidates");
            let last = (resume + needle.len() as u64).min(end);
            assert_eq!(
                window,
                match direction {
                    Forward => resume..resume + 1,
                    Backward => last - 1..last,
                }
            );
            let hit =
                (0..=data.len()).find_map(|_| step(&mut history, &mut scan, &pattern, data, 1));
            assert_eq!(hit, expected);
        }
    }
}

#[test]
fn exhausted_prefix_skips_extensions_and_oversize_invalidates_history() {
    let data = [0; 2 * CAPACITY];
    let end = data.len() as u64;
    for (direction, origin) in [(Forward, 0), (Backward, end)] {
        let mut history = Evidence::new();
        let old = Pattern::new(&[1]).expect("test query");
        let mut scan = history.scan(1, direction, origin, end, &old);
        assert_eq!(step(&mut history, &mut scan, &old, &data, data.len()), None);
        for (len, expected) in [(CAPACITY, None), (CAPACITY + 1, Some(0..end))] {
            let needle = Pattern::new(&[1; CAPACITY + 1][..len]).expect("test query");
            let scan = history.scan(1, direction, origin, end, &needle);
            assert_eq!(scan.next_window(data.len()), expected);
        }
        assert_eq!(
            history
                .scan(1, direction, origin, end, &old)
                .next_window(data.len()),
            Some(0..end)
        );
    }
}

#[test]
fn identity_changes_and_jumps_force_fresh_scans() {
    let needle = Pattern::new(b"a").expect("test query");
    for (generation, direction, origin, end, jump, expected) in [
        (2, Forward, 0, 4, false, 0..4),
        (1, Backward, 0, 4, false, 0..1),
        (1, Forward, 1, 4, false, 1..4),
        (1, Forward, 0, 5, false, 0..5),
        (1, Forward, 0, 4, true, 0..4),
    ] {
        let mut history = Evidence::new();
        let mut cursor = history.scan(1, Forward, 0, 4, &needle);
        assert_eq!(step(&mut history, &mut cursor, &needle, b"bbbb", 4), None);
        if jump {
            history.clear();
        }
        let next = history.scan(generation, direction, origin, end, &needle);
        assert_eq!(next.next_window(5), Some(expected));
    }
}

#[test]
fn incompatible_cursor_discards_ambiguous_progress() {
    let pattern = Pattern::new(b"a").expect("test query");
    for (direction, needle) in [(Backward, b"a".as_slice()), (Forward, b"aa")] {
        let mut history = Evidence::new();
        let mut scan = history.scan(1, Forward, 0, 4, &pattern);
        assert_eq!(step(&mut history, &mut scan, &pattern, b"bbbb", 2), None);
        let other = Pattern::new(needle).expect("test query");
        let mut unrelated = Scan::new(direction, 0..3, needle.len());
        assert_eq!(step(&mut history, &mut unrelated, &other, b"bbbb", 4), None);
        let fresh = history.scan(1, Forward, 0, 4, &pattern);
        assert_eq!(fresh.next_window(4), Some(0..4));
    }
}

#[test]
fn continuing_past_a_hit_never_overwrites_the_first_frontier() {
    let data = b"aaaa";
    let pattern = Pattern::new(b"aa").expect("test query");
    for (direction, origin, first, second) in [(Forward, 0, 0, 1), (Backward, 4, 2, 1)] {
        let mut history = Evidence::new();
        let mut scan = history.scan(1, direction, origin, 4, &pattern);
        assert_eq!(
            step(&mut history, &mut scan, &pattern, data, 4),
            Some(first)
        );
        assert_eq!(
            step(&mut history, &mut scan, &pattern, data, 4),
            Some(second)
        );
        let mut next = history.scan(1, direction, origin, 4, &pattern);
        assert_eq!(
            step(&mut history, &mut next, &pattern, data, 4),
            Some(first)
        );
    }
}

#[test]
fn an_interrupted_prefix_excludes_exactly_the_fully_examined_starts() {
    let data = b"xxxxxxxxxxxabcdxxxxx";
    for prefix in [b"a".as_slice(), b"ab", b"abcd"] {
        let mut history = Evidence::new();
        let old = Pattern::new(prefix).expect("prefix");
        let mut scan = history.scan(0, Forward, 1, data.len() as u64, &old);
        assert_eq!(step(&mut history, &mut scan, &old, data, 8), None);
        let extended = Pattern::new(b"abcde").expect("extension");
        let resumed = history.scan(0, Forward, 1, data.len() as u64, &extended);
        assert_eq!(
            resumed.next_window(1).expect("remaining starts").start,
            10 - prefix.len() as u64
        );
    }
}
