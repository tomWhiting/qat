use super::{Direction, ORDERS, Pattern, Scan, reference};
use crate::filter;
use std::io;

// Check the public cursor, both endpoint kernels and the surviving prefix
// on each feed. Resume after hits so a lost proper border is observable.
fn check(h: &[u8], needle: &[u8], budgets: &[usize]) -> io::Result<()> {
    let pattern = Pattern::new(needle)?;
    let starts = 0..(h.len() + 1 - needle.len()) as u64;
    for dir in ORDERS {
        let mut scan = Scan::new(dir, starts.clone(), needle.len());
        let mut hits = Vec::new();
        for budget in budgets.iter().cycle() {
            let Some(r) = scan.next_window(*budget) else {
                break;
            };
            let chunk = &h[usize::try_from(r.start).expect("offset")
                ..usize::try_from(r.end).expect("offset")];
            let mut matched = scan.matched;
            let expected = match dir {
                Direction::Forward => chunk
                    .iter()
                    .position(|&b| pattern.forward.accepts(&mut matched, b)),
                Direction::Backward => chunk
                    .iter()
                    .rev()
                    .position(|&b| pattern.backward.accepts(&mut matched, b)),
            };
            let mut portable = scan.matched;
            let word = match dir {
                Direction::Forward => filter::find::<false, 8>(&pattern, &mut portable, chunk),
                Direction::Backward => filter::find::<true, 8>(&pattern, &mut portable, chunk),
            };
            assert_eq!((word, portable), (expected, matched));
            let before = scan.remaining.end - scan.remaining.start;
            if let Some(hit) = scan.feed(&pattern, chunk) {
                hits.push(hit);
            }
            let after = scan.remaining.end - scan.remaining.start;
            assert_eq!(
                before - after,
                expected.map_or(chunk.len(), |i| i + 1) as u64
            );
            assert_eq!(scan.matched, matched);
        }
        assert_eq!(hits, reference(h, needle, starts.clone(), dir));
    }
    Ok(())
}

#[test]
fn every_lane_alignment_and_partial_tail() -> io::Result<()> {
    for m in [1, 2, 3, 4] {
        let p = &[0, 255, 129, 0][..m];
        for n in 64..80 {
            for i in 0..=n - m {
                let mut h = [1; 80];
                h[i..i + m].copy_from_slice(p);
                check(&h[..n], p, &[n])?;
            }
        }
    }
    Ok(())
}

#[test]
fn dense_false_endpoints_and_overlapping_hits() -> io::Result<()> {
    for m in [3, 4, 5, 7, 8, 13, 64, 512, 1024, 1025] {
        let mut h = vec![0xff; 32768 + 37];
        let mut p = vec![0xff; m];
        p[m / 2] = 0;
        check(&h, &p, &[16384])?;
        for i in [2, 67, 16384 - m / 2, h.len() - m - 3] {
            h[i..i + m].copy_from_slice(&p);
        }
        check(&h, &p, &[16384])?;
        check(&h, &p, &[1, 63, 64, 128, 1023, 16384])?;
    }
    for m in [1, 2, 3, 4, 7, 8, 16, 31] {
        let h: [u8; 1024] = std::array::from_fn(|i| u8::from(i % 2 == 0));
        check(&h, &h[..m], &[512, 128, 1, 17])?;
    }
    Ok(())
}

#[test]
fn crossing_hit_precedes_every_local_candidate() -> io::Result<()> {
    for m in [2, 3, 4, 8, 16, 17, 31] {
        let p: Vec<_> = (0..m)
            .map(|i| u8::try_from(i).expect("short pattern"))
            .collect();
        for split in 1..m {
            for local in [120, 700] {
                let mut h = [255; 1024];
                for at in [512 - split, local] {
                    h[at..at + m].copy_from_slice(&p);
                }
                check(&h, &p, &[512])?;
                check(&h, &p, &[512 - split, split, 512])?;
            }
        }
    }
    Ok(())
}

#[test]
fn seeded_arbitrary_windows_and_bytes() -> io::Result<()> {
    let mut seed = 0x4404_3131_8031_u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed.to_be_bytes()[0]
    };
    for i in 0..2048 {
        let mask = [1, 3, 15, 255][i % 4];
        let h: [u8; 513] = std::array::from_fn(|_| next() & mask);
        let start = usize::from(next());
        let end = start + 1 + usize::from(next() % 24);
        let cuts: [usize; 5] = std::array::from_fn(|_| usize::from(next()) + 1);
        check(&h, &h[start..end], &cuts)?;
    }
    Ok(())
}

// Two-byte hits rely entirely on the endpoint mask. Give each endpoint
// many plausible starts, then plant a single hit on either side of a cut.
#[test]
fn single_endpoint_decoys_are_not_two_byte_hits() -> io::Result<()> {
    let mut h: [u8; 192] = std::array::from_fn(|i| [0, 1, 254, 255][i % 4]);
    check(&h, &[0, 255], &[96])?;
    for i in [0, 15, 16, 94, 95, 96, 190] {
        let old = [h[i], h[i + 1]];
        h[i..i + 2].copy_from_slice(&[0, 255]);
        check(&h, &[0, 255], &[96])?;
        h[i..i + 2].copy_from_slice(&old);
    }
    Ok(())
}

#[test]
fn partial_vector_feeds_resume_at_last_representable_hit() -> io::Result<()> {
    let mut h = [0; 256];
    for i in [0, 120, 247] {
        h[i..i + 9].copy_from_slice(b"ababababa");
    }
    let pattern = Pattern::new(b"ababa")?;
    let base = u64::MAX - h.len() as u64;
    for dir in ORDERS {
        let mut scan = Scan::new(dir, base..u64::MAX, pattern.bytes().len());
        let mut expected = [0, 2, 4, 120, 122, 124, 247, 249, 251].map(|i| base + i);
        if dir == Direction::Backward {
            expected.reverse();
        }
        let mut hits = Vec::new();
        let mut previous = h.len() + 1;
        while let Some(window) = scan.next_window(256) {
            let lo = usize::try_from(window.start - base).expect("offset");
            let hi = usize::try_from(window.end - base).expect("offset");
            assert!(hi - lo < previous, "each feed advances");
            previous = hi - lo;
            let len = previous.min(128);
            let partial = match dir {
                Direction::Forward => &h[lo..lo + len],
                Direction::Backward => &h[hi - len..hi],
            };
            if let Some(hit) = scan.feed(&pattern, partial) {
                hits.push(hit);
            }
        }
        assert_eq!(hits, expected);
    }
    Ok(())
}
