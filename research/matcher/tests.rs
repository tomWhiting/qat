use super::*;

fn check<const REV: bool>(h: &[u8], pattern: &Pattern, starts: Range<usize>, cuts: &[usize]) {
    let p = pattern.bytes();
    let expected = reference::<REV>(h, p, starts.clone());
    let factor = Factor::new::<REV>(p);
    let current = qat_fast::Pattern::new(p).unwrap();
    for &method in METHODS {
        let mut budgets = cuts.iter().copied().cycle();
        let got = search::<REV>(method, h, pattern, factor, starts.clone(), &current, || {
            budgets.next().unwrap()
        });
        assert_eq!(
            got,
            expected,
            "{method:?} reverse={REV} len={} m={} starts={starts:?} cuts={cuts:?} heads={:?} {:?}",
            h.len(),
            p.len(),
            &h[..h.len().min(24)],
            &p[..p.len().min(24)]
        );
    }
}

fn both(h: &[u8], p: &Pattern, starts: Range<usize>, cuts: &[usize]) {
    check::<false>(h, p, starts.clone(), cuts);
    check::<true>(h, p, starts, cuts);
}

fn binary(n: usize, bits: usize) -> Vec<u8> {
    (0..n)
        .map(|i| if (bits >> i) & 1 != 0 { 0xff } else { 0 })
        .collect()
}

#[test]
fn binary_all_partitions() {
    for m in 1..=4 {
        for bits in 0..1 << m {
            let p = Pattern::new(&binary(m, bits)).unwrap();
            for n in m..=7 {
                for data in 0..1 << n {
                    let h = binary(n, data);
                    for mask in 0..1 << (n - 1) {
                        let mut last = 0;
                        let mut cuts = Vec::new();
                        for i in 1..=n {
                            if i == n || mask & (1 << (i - 1)) != 0 {
                                cuts.push(i - last);
                                last = i;
                            }
                        }
                        both(&h, &p, 0..n + 1 - m, &cuts);
                    }
                }
            }
        }
    }
}

#[test]
fn all_lanes_and_tails() {
    for m in [1, 2, 3, 4, 7, 8, 9, 15, 16, 17, 32, 33] {
        let mut needle = vec![0x81; m];
        needle[0] = 0;
        if m > 1 {
            needle[m - 1] = 255;
        }
        let p = Pattern::new(&needle).unwrap();
        for n in 1..=49 {
            for i in 0..n {
                let mut h = vec![1; n + m - 1];
                h[i..i + m].copy_from_slice(&needle);
                both(&h, &p, 0..n, &[WINDOW]);
                both(&h, &p, i + 1..n, &[7, 8, 16, 31]);
                both(&h, &p, 0..i, &[17, 9, 1]);
            }
        }
    }
}

#[test]
fn directional_masks_are_exact() {
    for b in 0..=255u8 {
        let h: [u8; 16] = std::array::from_fn(|i| b.wrapping_add(i as u8));
        for i in 0..16 {
            if i < 8 {
                assert_eq!(word(&h, &[h[i]]), 0x80 << (8 * i));
            }
            if METHODS.contains(&Method::Neon) {
                assert_eq!(neon(&h, &[h[i]]), 1 << (4 * i));
            }
        }
    }
    let h = [0xff; 16];
    assert_eq!(word(&h, &[255]), 0x8080_8080_8080_8080);
    if METHODS.contains(&Method::Neon) {
        assert_eq!(neon(&h, &[255]), 0x1111_1111_1111_1111);
    }
}

#[test]
fn arbitrary_ranges_cuts_and_invalid_bytes() {
    let mut seed = 0x8888_ffff_0042_0202;
    for i in 0..25_000 {
        let m = 1 + random(&mut seed) as usize;
        let n = 1 + random(&mut seed) as usize * 4;
        let mask = [1, 3, 0x81, 0xff][i % 4];
        let h: Vec<_> = (0..n + m - 1).map(|_| random(&mut seed) & mask).collect();
        let pos = random(&mut seed) as usize % n;
        let mut p = h[pos..pos + m].to_vec();
        if i % 3 == 0 {
            p[m / 2] ^= 1;
        }
        let start = (random(&mut seed) as usize) % (n + 1);
        let end = n - (random(&mut seed) as usize) % (n + 1 - start);
        let cuts: [usize; 6] = std::array::from_fn(|_| random(&mut seed) as usize + 1);
        let pattern = Pattern::new(&p).unwrap();
        both(&h, &pattern, start..end, &cuts);
        both(&h, &pattern, 0..n, &[WINDOW]);
    }
}

#[test]
fn maximum_query_and_window_edges() {
    for m in [
        1,
        2,
        64,
        1023,
        1024,
        1025,
        WINDOW - 1,
        WINDOW,
        WINDOW + 1,
        65536,
    ] {
        let mut h = vec![0; 5 * WINDOW + m];
        let p = vec![255; m];
        let pattern = Pattern::new(&p).unwrap();
        let starts = 0..h.len() + 1 - m;
        both(&h, &pattern, starts.clone(), &[WINDOW]);
        for pos in [1, WINDOW - 1, WINDOW, WINDOW + 1, 4 * WINDOW - 1] {
            h[pos..pos + m].copy_from_slice(&p);
            both(&h, &pattern, starts.clone(), &[WINDOW]);
            both(
                &h,
                &pattern,
                starts.clone(),
                &[3, WINDOW, 1, 9, 70, WINDOW - 1],
            );
            h[pos..pos + m].fill(0);
        }
    }
}

#[test]
fn dense_false_endpoints_and_overlapping_hits() {
    for m in [3, 4, 5, 13, 64, 129, 512] {
        let mut h = vec![b'a'; WINDOW * 2 + 61];
        let mut p = vec![b'a'; m];
        p[m / 2] = b'b';
        let pattern = Pattern::new(&p).unwrap();
        let n = h.len() + 1 - m;
        both(&h, &pattern, 0..n, &[WINDOW]);
        for pos in [2, 57, WINDOW - m / 2, n - 3] {
            h[pos..pos + m].copy_from_slice(&p);
            both(&h, &pattern, 0..n, &[WINDOW]);
            h[pos..pos + m].fill(b'a');
        }
        for i in 0..h.len() {
            h[i] = (i % 2) as u8;
        }
        let p = Pattern::new(&h[..m]).unwrap();
        for i in 0..=40 {
            both(&h, &p, i..n - i, &[m - 1, 1, WINDOW]);
        }
    }
}

#[test]
fn oracle_rejects_missing_seam_before_local_hit() {
    let p = b"aaa";
    let data = b"xaaaaax";
    let pattern = Pattern::new(p).unwrap();
    let faulty = data
        .chunks(3)
        .enumerate()
        .find_map(|(i, c)| c.windows(3).position(|w| w == p).map(|j| i * 3 + j));
    assert_eq!(faulty, Some(3));
    assert_eq!(reference::<false>(data, p, 0..5), Some(1));
    both(data, &pattern, 0..5, &[3]);
}
