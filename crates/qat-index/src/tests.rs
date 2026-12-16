use super::{Index, MAX_FEED, PACKED_SHIFT, count, select};

fn offset(at: u64) -> usize {
    usize::try_from(at).expect("fixture offset")
}

fn verify_byte(index: &Index, text: &[u8], byte: usize, expected: u64) {
    let (start, rank) = index.for_byte(byte as u64);
    assert!(start <= byte as u64);
    assert!(byte as u64 - start < 1 << index.shift);
    assert_eq!(rank + count(&text[offset(start)..byte]), expected);
}

fn verify_line(index: &Index, text: &[u8], line: u64, expected: usize) {
    let (start, rank) = index.for_line(line);
    assert!(start <= expected as u64);
    assert!(expected as u64 - start <= 1 << index.shift);
    let take = select(&text[offset(start)..], line - 1 - rank).expect("known start");
    assert_eq!(offset(start) + take, expected);
}

#[test]
fn every_small_lf_pattern_and_every_prefix_cut() {
    let mut bytes = [0_u8; 9];
    for pattern in 0..1 << bytes.len() {
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = if pattern & (1 << i) == 0 {
                [0, b'\r', 255][i % 3]
            } else {
                b'\n'
            };
        }
        for cut in 0..=bytes.len() {
            let mut index = Index::default();
            for part in [&bytes[..cut], &bytes[cut..]] {
                assert!(index.feed(index.prefix().0, part));
                let text = &bytes[..offset(index.prefix().0)];
                assert_eq!(index.for_line(0), (0, 0));
                assert_eq!(select(text, 0), Some(0));
                let mut rank = 0;
                for (i, &byte) in text.iter().enumerate() {
                    verify_byte(&index, text, i, rank);
                    if i == 0 || text[i - 1] == b'\n' {
                        verify_line(&index, text, rank + 1, i);
                    }
                    if byte == b'\n' {
                        rank += 1;
                        assert_eq!(select(text, rank), Some(i + 1));
                    }
                }
                assert_eq!(index.prefix(), (text.len() as u64, rank));
                assert_eq!(index.for_byte(text.len() as u64), index.prefix());
                assert_eq!(index.for_byte(u64::MAX), index.prefix());
                assert_eq!(index.for_line(rank + 2), index.prefix());
                assert_eq!(select(text, rank + 1), None);
                if text.ends_with(b"\n") {
                    // The caller rejects this offset at EOF.
                    assert_eq!(select(text, rank), Some(text.len()));
                }
            }
        }
    }
}

#[test]
fn an_interrupted_lookup_resumes_from_the_prefix_without_skipping_a_start() {
    let mut index = Index::new();
    let mut first = [b'x'; MAX_FEED];
    first[0] = b'\n';
    assert!(index.feed(0, &first));
    let pending = index.for_line(3);
    assert_eq!(pending, (MAX_FEED as u64, 1));
    assert_eq!(index.for_byte(pending.0 + 10), pending);
    assert!(index.feed(pending.0, b"\n"));
    // A read can stop exactly at the next line's start. The line is real
    // only after the caller establishes that the source continues.
    let at = pending.0 + 1;
    assert_eq!(index.for_line(3), pending);
    index.remember_line(3, at);
    assert!(index.feed(at, b"more"));
    assert_eq!(index.for_line(2), (0, 0));
    assert_eq!(index.for_line(3), (at, 2));
    assert_eq!(index.for_line(4), (at + 4, 2));
}

#[test]
fn lanes_flush_before_overflow_and_keep_the_last_hit() {
    #[expect(
        clippy::disallowed_macros,
        reason = "test two complete lane flushes without a large stack frame"
    )]
    let mut bytes = vec![b'\n'; MAX_FEED * 2 + 1];
    for end in [
        63, 64, 65, 511, 512, 513, 16_319, 16_320, 16_321, 16_384, 32_641,
    ] {
        let data = &bytes[1..=end];
        assert_eq!(count(data), end as u64);
        assert_eq!(select(data, end as u64), Some(end));
        assert_eq!(select(data, u64::MAX), None);
    }
    bytes.fill(255);
    for i in [
        0, 1, 62, 63, 64, 65, 511, 512, 513, 16_319, 16_320, 16_383, 16_384, 32_640,
    ] {
        bytes[i] = b'\n';
    }
    let mut rank = 0;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            rank += 1;
            assert_eq!(select(&bytes, rank), Some(i + 1));
        }
    }
    assert_eq!(count(&bytes), rank);
    assert_eq!(select(&bytes, rank + 1), None);
}

#[test]
fn skipping_complete_blocks_leaves_one_scalar_block_at_most() {
    // The public answer would still be correct if select scanned the entire
    // input byte by byte. Check the residual work without timing the loop.
    let mut bytes = [0; MAX_FEED];
    bytes[0] = b'\n';
    bytes[511] = b'\n';
    for len in [MAX_FEED - 1, MAX_FEED] {
        bytes[len - 1] = b'\n';
        let mut remaining = 3;
        let start = super::skip::<64>(&bytes[..len], &mut remaining);
        assert!(start < len && len - start <= 64);
        assert_eq!(remaining, 1);
        assert_eq!(select(&bytes[start..len], remaining), Some(len - start));
        bytes[len - 1] = 0;
    }
}

#[test]
fn equal_ranks_in_a_long_line_cannot_stand_in_for_its_start() {
    let mut bytes = [b'x'; MAX_FEED];
    bytes[0] = b'\n';
    bytes[8193..8196].copy_from_slice(b"\n\r\n");
    let mut index = Index::new();
    assert!(index.feed(0, &bytes));
    assert_eq!(index.for_line(2), (0, 0));
    assert_eq!(index.for_line(3), (8192, 1));
    assert_eq!(index.for_line(4), (8192, 1));
    assert_eq!(index.for_line(5), index.prefix());
    index.remember_line(2, 1);
    index.remember_line(3, 8194);
    index.remember_line(3, 8194);
    // Revisiting the implicit first line must not evict either useful start.
    index.remember_line(1, 0);
    index.remember_line(4, u64::MAX);
    assert_eq!(index.for_line(1), (0, 0));
    assert_eq!(index.for_line(2), (1, 1));
    assert_eq!(index.for_line(3), (8194, 2));
    index.remember_line(4, 8196);
    assert_eq!(index.for_line(2), (0, 0));
    assert_eq!(index.for_line(4), (8196, 3));
    assert_eq!(index.for_byte(8196), (8192, 1));
}

#[test]
fn dense_mebibyte_revisits_need_at_most_two_kibibytes_of_replay() {
    // R15's dense input gives one physical line per byte. Measure work
    // from the returned positions, independently of the internal grid.
    const LEN: u64 = 1 << 20;
    let mut index = Index::new();
    for at in (0..LEN).step_by(MAX_FEED) {
        assert!(index.feed(at, &[b'\n'; MAX_FEED]));
    }
    for byte in (2047..LEN).step_by(2048) {
        for (start, rank) in [index.for_byte(byte), index.for_line(byte + 1)] {
            assert_eq!(rank, start);
            assert!(start <= byte && byte - start <= 2048);
        }
    }
}

#[test]
fn rejected_chunks_do_not_change_state() {
    let mut index = Index::new();
    assert!(index.feed(0, &[b'\n'; MAX_FEED]));
    let saved = index.prefix();
    let ranks = index.ranks;
    assert!(!index.feed(0, b"\n"));
    assert!(!index.feed(saved.0 + 1, b""));
    #[expect(clippy::disallowed_macros, reason = "oversized test input")]
    let over = vec![0; MAX_FEED + 1];
    assert!(!index.feed(saved.0, &over));
    assert_eq!(index.prefix(), saved);
    assert_eq!(index.ranks, ranks);
    assert!(index.feed(saved.0, b""));
    assert!(index.feed(saved.0, b"x"));
    assert_eq!(index.prefix(), (saved.0 + 1, saved.1));
}

#[test]
#[expect(
    clippy::disallowed_macros,
    reason = "a test corpus large enough to trigger four compactions"
)]
fn arbitrary_feeds_and_revisits_match_a_single_forward_walk() {
    let mut text = vec![0_u8; (2 << 20) + 13];
    let mut seed = 31_u32;
    let mut random = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed.to_be_bytes()[0]
    };
    for (i, byte) in text.iter_mut().enumerate() {
        *byte = match i {
            0..8192 | 880_000..1_380_000 => b'\n',
            10_000..550_000 => b'x',
            _ => random(),
        };
    }
    let mut index = Index::new();
    let mut at = 0;
    let mut rank = 0;
    while at < text.len() {
        let width = usize::from(u16::from_be_bytes([random(), random()])) % MAX_FEED + 1;
        let end = (at + width).min(text.len());
        assert!(index.feed(at as u64, &text[at..end]));
        // Even the longest prefix here needs at most 4 KiB of replay.
        let (restart, _) = index.for_byte(end as u64 - 1);
        assert!(end as u64 - restart <= 4096);
        for i in at..end {
            if i == at || i % 251 == 0 {
                verify_byte(&index, &text, i, rank);
            }
            rank += u64::from(text[i] == b'\n');
        }
        assert_eq!(index.prefix(), (end as u64, rank));
        at = end;
    }
    rank = 0;
    for (i, &byte) in text.iter().enumerate() {
        if i % 257 == 0 {
            verify_byte(&index, &text, i, rank);
        }
        if byte == b'\n' {
            rank += 1;
            if rank % 83 == 1 || rank == 8192 {
                verify_line(&index, &text, rank + 1, i + 1);
            }
        }
    }
    assert_eq!(index.for_line(rank + 2), index.prefix());
    assert_eq!(index.for_line(u64::MAX), index.prefix());
}

// Construct the exact table of an all-LF prefix without allocating GiB.
// The expected rank equals the byte at every grid point.
fn dense(shift: u32, len: u64) -> Index {
    let mut index = Index::new();
    index.shift = shift;
    index.prefix = (len, len);
    for i in 0..index.slots(len) {
        index.push(i, ((i + 1) as u64) << shift);
    }
    index
}

#[test]
fn coarsening_widens_before_packed_ranks_can_wrap() {
    for shift in [8, PACKED_SHIFT - 1, PACKED_SHIFT, PACKED_SHIFT + 1, 55] {
        let size = if shift <= PACKED_SHIFT { 1008 } else { 504 };
        let end = size << shift;
        let mut index = dense(shift, end);
        assert!(index.feed(end, b"\n"));
        let step = 1_u64 << index.shift;
        for i in 0..=end / step {
            let at = i * step;
            assert_eq!(index.for_byte(at), (at, at));
            assert_eq!(index.for_line(at + 2), (at, at));
        }
        assert_eq!(index.prefix(), (end + 1, end + 1));
    }
}

#[test]
fn last_addressable_byte_is_accepted_but_overflow_is_atomic() {
    let end = u64::MAX - 1;
    let mut index = dense(56, end);
    assert!(!index.feed(end, b"\n\n"));
    assert_eq!(index.prefix(), (end, end));
    assert!(index.feed(end, b"\n"));
    assert_eq!(index.prefix(), (u64::MAX, u64::MAX));
    assert!(!index.feed(u64::MAX, b"x"));
    let at = 255_u64 << 56;
    assert_eq!(index.for_line(u64::MAX), (at, at));
    assert_eq!(index.for_byte(u64::MAX - 1), (at, at));
}

#[test]
fn cursor_matches_one_byte_walk_across_replay_and_extension() {
    use super::Goal;

    let text = b"\nabc\n\n\r\0\xff\nand a final line";
    for cut in 0..=text.len() {
        for target in 0..=text.len() as u64 + 1 {
            for goal in [Goal::Line(target), Goal::Byte(target)] {
                let mut index = Index::new();
                assert!(index.feed(0, &text[..cut]));
                let mut point = goal.start(&index);
                while !goal.reached(point) && offset(point.0) < text.len() {
                    let start = offset(point.0);
                    let end = text.len().min(start + 3);
                    point = goal
                        .advance(point, &text[start..end], Some(&mut index))
                        .expect("step");
                    assert!(offset(point.0) > start && offset(point.0) <= end);
                }
                let mut expected = (0, 0);
                for &byte in text {
                    if match goal {
                        Goal::Line(n) => expected.1 == n.saturating_sub(1),
                        Goal::Byte(at) => expected.0 == at,
                    } {
                        break;
                    }
                    expected.0 += 1;
                    expected.1 += u64::from(byte == b'\n');
                }
                assert_eq!(point, expected);
                let (len, rank) = index.prefix();
                assert!((cut as u64..=text.len() as u64).contains(&len));
                assert_eq!(rank, count(&text[..offset(len)]));
            }
        }
    }
}

#[test]
fn cursor_keeps_live_origin_and_leaves_eof_to_the_caller() {
    use super::Goal::{Byte, Line};

    let origin = (4096, 92);
    let tail = b"rest\n\n";
    assert_eq!(Line(27).advance(origin, tail, None), Some(origin));
    assert_eq!(Byte(1).advance(origin, tail, None), Some(origin));
    assert_eq!(Byte(4100).advance(origin, tail, None), Some((4100, 92)));
    assert_eq!(Line(94).advance(origin, tail, None), Some((4101, 93)));
    assert_eq!(Line(95).advance(origin, tail, None), Some((4102, 94)));
    assert_eq!(Line(96).advance(origin, tail, None), Some((4102, 94)));
    assert!(!Line(96).reached((4102, 94)));
}

#[test]
fn cursor_limits_and_failed_advances() {
    use super::Goal::{Byte, Line};

    let mut index = Index::new();
    let goal = Line(u64::MAX);
    for (point, data) in [
        ((0, 0), b"".as_slice()),
        ((0, 0), vec![0; MAX_FEED + 1].as_slice()),
        ((0, 1), b"\n"),
        ((1, 0), b"\n"),
        ((u64::MAX, 0), b"x"),
    ] {
        assert_eq!(goal.advance(point, data, Some(&mut index)), None);
        assert_eq!(index.prefix(), (0, 0));
    }
    let window = [b'\n'; MAX_FEED];
    assert_eq!(
        Byte(1).advance((0, 0), &window, Some(&mut index)),
        Some((1, 1))
    );
    assert_eq!(index.prefix(), (1, 1));
    // A cursor pointing into a different prefix must not publish the suffix.
    assert_eq!(goal.advance((0, 0), b"x!", Some(&mut index)), None);
    assert_eq!(goal.advance((1, 0), b"!", Some(&mut index)), None);
    assert_eq!(index.prefix(), (1, 1));
    assert_eq!(
        Line(2).advance((0, 0), &window, Some(&mut index)),
        Some((1, 1))
    );
    assert_eq!(index.prefix(), (MAX_FEED as u64, MAX_FEED as u64));
    assert_eq!(goal.advance((u64::MAX, 0), b"x", None), None);
}
