use super::{Direction, Pattern, Scan};
use std::{io, ops::Range};

const ORDERS: [Direction; 2] = [Direction::Forward, Direction::Backward];

fn reference(data: &[u8], needle: &[u8], starts: Range<u64>, direction: Direction) -> Vec<u64> {
    let mut hits: Vec<_> = data
        .windows(needle.len())
        .zip(0_u64..)
        .filter_map(|(window, i)| (window == needle && starts.contains(&i)).then_some(i))
        .collect();
    if direction == Direction::Backward {
        hits.reverse();
    }
    hits
}

// A set bit at index i forces a cut after source byte i.
fn search(
    data: &[u8],
    pattern: &Pattern,
    starts: Range<u64>,
    direction: Direction,
    cuts: usize,
) -> Vec<u64> {
    let mut scan = Scan::new(direction, starts, pattern.bytes().len());
    let mut hits = Vec::new();
    let mut budget = data.len();
    while let Some(span) = scan.next_window(usize::MAX) {
        let lo = usize::try_from(span.start).expect("test offset");
        let hi = usize::try_from(span.end).expect("test offset");
        let mut gaps = (lo..hi - 1).filter(|&i| cuts & (1 << i) != 0);
        let part = match direction {
            Direction::Forward => lo..gaps.next().map_or(hi, |i| i + 1),
            Direction::Backward => gaps.next_back().map_or(lo, |i| i + 1)..hi,
        };
        assert_eq!(
            scan.next_window(part.len()),
            Some(part.start as u64..part.end as u64)
        );
        assert!(budget > 0, "scan must consume at least one byte per call");
        budget -= 1;
        if let Some(hit) = scan.feed(pattern, &data[part]) {
            hits.push(hit);
        }
    }
    hits
}

fn binary_words(len: usize) -> impl Iterator<Item = Vec<u8>> {
    (0..1_usize << len).map(move |bits| {
        (0..len)
            .map(|i| if bits & (1 << i) == 0 { 0 } else { 255 })
            .collect()
    })
}

#[test]
fn every_partition_matches_scalar_windows() -> io::Result<()> {
    for needle in (1..=4).flat_map(binary_words) {
        let pattern = Pattern::new(&needle)?;
        assert_eq!(pattern.bytes(), needle);
        for data in (0..=5).flat_map(binary_words) {
            let starts = 0..data.len().saturating_sub(needle.len() - 1) as u64;
            for direction in ORDERS {
                let expected = reference(&data, &needle, starts.clone(), direction);
                for cuts in 0..1 << data.len().saturating_sub(1) {
                    let actual = search(&data, &pattern, starts.clone(), direction, cuts);
                    assert_eq!(
                        actual, expected,
                        "{needle:?} in {data:?}, {direction:?}, cuts={cuts}"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn candidate_bounds_include_right_context_but_exclude_adjacent_hits() -> io::Result<()> {
    for (data, needle) in [
        (&b"aaaaaa"[..], &b"aaa"[..]),
        (b"\xff\r\n\0\xff\r\n\0\xff", b"\xff\r\n\0\xff"),
        (b"aabaaaabaaabaab", b"aabaaab"),
    ] {
        let pattern = Pattern::new(needle)?;
        let end = (data.len() - needle.len() + 1) as u64;
        for lo in 0..=end {
            for hi in lo..=end {
                for direction in ORDERS {
                    let expected = reference(data, needle, lo..hi, direction);
                    assert_eq!(
                        search(data, &pattern, lo..hi, direction, 0b1010_1001),
                        expected
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn empty_query_and_zero_budget() -> io::Result<()> {
    assert_eq!(
        Pattern::new(b"").expect_err("empty query").kind(),
        io::ErrorKind::InvalidInput
    );
    let pattern = Pattern::new(b"xy")?;
    for direction in ORDERS {
        assert_eq!(Scan::new(direction, 0..2, 0).next_window(1), None);
        let mut scan = Scan::new(direction, 3..4, 2);
        assert_eq!(scan.next_window(0), None);
        assert_eq!(scan.feed(&pattern, &[]), None);
        assert_eq!(scan.next_window(2), Some(3..5));
        assert_eq!(scan.feed(&pattern, b"xy"), Some(3));
        assert_eq!(scan.next_window(2), None);
    }
    Ok(())
}

#[test]
fn partial_feeds_at_last_representable_match() -> io::Result<()> {
    let pattern = Pattern::new(b"xyz")?;
    let end = u64::MAX;
    for direction in ORDERS {
        assert_eq!(Scan::new(direction, end - 2..end, 3).next_window(3), None);
        let mut scan = Scan::new(direction, end - 3..end, 3);
        assert_eq!(scan.next_window(usize::MAX), Some(end - 3..end));
        let (first, rest) = match direction {
            Direction::Forward => (&b"x"[..], &b"yz"[..]),
            Direction::Backward => (&b"z"[..], &b"xy"[..]),
        };
        assert_eq!(scan.feed(&pattern, first), None);
        assert_eq!(scan.feed(&pattern, rest), Some(end - 3));
        assert_eq!(scan.next_window(1), None);
    }
    Ok(())
}

#[test]
fn edited_patterns_match_independent_scans_and_reuse_capacity() -> io::Result<()> {
    let data = b"abaababaaba";
    let mut pattern = Pattern::new(data)?;
    let buffers = |p: &Pattern| {
        [&p.forward, &p.backward].map(|machine| (machine.bytes.as_ptr(), machine.fallback.as_ptr()))
    };
    let original = buffers(&pattern);
    for term in [
        b"a".as_slice(),
        b"ab",
        b"aba",
        b"ba",
        b"aa",
        b"aaba",
        b"aba",
    ] {
        pattern.replace(term)?;
        assert!(pattern.replace(b"").is_err());
        assert_eq!(pattern.bytes(), term);
        assert_eq!(buffers(&pattern), original);
        let starts = 0..(data.len() + 1 - term.len()) as u64;
        for direction in ORDERS {
            assert_eq!(
                search(data, &pattern, starts.clone(), direction, 0b1010_1010),
                reference(data, term, starts.clone(), direction)
            );
        }
    }
    Ok(())
}

#[test]
fn reservation_checks_capacity_and_preserves_prepared_tables() -> io::Result<()> {
    let mut pattern = Pattern::new(b"ababc")?;
    for machine in [&mut pattern.forward, &mut pattern.backward] {
        let bytes = machine.bytes.clone();
        let fallback = machine.fallback.clone();
        machine.reserve(17)?;
        assert!(machine.bytes.capacity() >= 17);
        assert!(machine.fallback.capacity() >= 17);
        // An unrepresentable allocation fails before contacting the allocator.
        let error = machine.reserve(usize::MAX).expect_err("capacity overflow");
        assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);
        assert_eq!(machine.bytes, bytes);
        assert_eq!(machine.fallback, fallback);
    }
    Ok(())
}

mod filter;
