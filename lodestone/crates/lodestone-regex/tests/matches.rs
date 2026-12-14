//! Iteration selects among whole-domain winners. One fresh anchored call
//! per boundary is an intentionally slow independent reference.
use lodestone_regex::{CaptureRegex, Order, Overlap, Progress, Regex};
use std::ops::Range;

fn hits(pattern: &[u8], data: &[u8], order: Order, overlap: Overlap, spans: &[Range<usize>]) {
    let re = Regex::new(pattern).expect("pattern");
    let mut walk = re.matches(data, order, overlap);
    for span in spans {
        assert_eq!(walk.resume(100_000), Progress::Hit(span.clone()));
    }
    assert_eq!(walk.resume(100_000), Progress::Miss);
    assert_eq!(walk.resume(0), Progress::Miss);
}

#[test]
fn advancing_preserves_branch_priority_and_the_original_domain() {
    use Order::{At, Backward, Forward};
    use Overlap::{Allow, Disallow};
    hits(b"aa|a", b"aaa", Forward, Allow, &[0..2, 1..3, 2..3]);
    hits(b"aa|a", b"aaa", Forward, Disallow, &[0..2, 2..3]);
    hits(b"aa|a", b"aaa", Backward, Allow, &[2..3, 1..3, 0..2]);
    // At 1 the winning aa overlaps. Trying a shorter a would invent a hit.
    hits(b"aa|a", b"aaa", Backward, Disallow, &[2..3, 0..2]);
    hits(b"a*", b"aaa", Forward, Disallow, &[0..3, 3..3]);
    hits(b"a*", b"aaa", Backward, Disallow, &[3..3, 2..3]);
    hits(b"^a|a$", b"aaa", Forward, Disallow, &[0..1, 2..3]);
    hits(b"(?<=a)a(?=a)", b"aaaa", Backward, Disallow, &[2..3, 1..2]);
    for overlap in [Allow, Disallow] {
        hits(b"|a", b"a\xff", Forward, overlap, &[0..0, 1..1, 2..2]);
        hits(b"|a", b"a\xff", Backward, overlap, &[2..2, 1..1, 0..0]);
        hits(b"$", b"", At(0), overlap, std::slice::from_ref(&(0..0)));
        hits(
            b"aa",
            b"aaaa",
            At(1),
            overlap,
            std::slice::from_ref(&(1..3)),
        );
        hits(b"", b"a", At(usize::MAX), overlap, &[]);
    }
}

#[test]
fn reverse_overlap_rejection_costs_the_entire_skipped_search() {
    let re = CaptureRegex::new(b"(?<long>aa)|(a)").expect("compile");
    let data = b"aaaaa";
    let mut walk = re.matches(data, Order::Backward, Overlap::Disallow);
    let mut expected = 10_000;
    let mut credit = expected;
    for start in (0..data.len()).rev() {
        // The first search also tries EOF. Each later one starts its
        // descent immediately before the previous winning start.
        let upper = if start + 1 == data.len() {
            data.len()
        } else {
            start
        };
        let mut candidate = re.stream(Order::Backward, 0..=upper);
        let end = (start + 2).min(data.len());
        let hit = Progress::Hit(start..end);
        assert_eq!(
            candidate.feed_with_grant(0, data, true, &mut expected),
            Ok(hit.clone())
        );
        if start % 2 == 0 {
            assert_eq!(walk.resume_with_grant(&mut credit), hit);
            assert_eq!(credit, expected);
            assert_eq!(walk.get(1), candidate.get(1));
            assert_eq!(walk.get(2), candidate.get(2));
        }
    }
    assert_eq!(walk.resume_with_grant(&mut credit), Progress::Miss);
    assert_eq!(credit, expected);
}

#[test]
fn exhaustion_cannot_manufacture_an_empty_suffix_or_revive_a_hit() {
    let re = CaptureRegex::new(b"(a*)").expect("compile");
    let mut walk = re.matches(b"aa", Order::Forward, Overlap::Disallow);
    assert_eq!(walk.resume(100), Progress::Hit(0..2));
    assert_eq!(walk.get(1), Some(0..2));
    let mut capped = walk.with_budget(0);
    assert_eq!(capped.resume(0), Progress::Exhausted);
    assert_eq!(capped.get(1), None);
    assert_eq!(capped.resume(100), Progress::Exhausted);
    assert_eq!(capped.get(0), None);
}

#[test]
fn cancellation_discards_progress_after_a_late_reverse_hit() {
    let re = CaptureRegex::new(b"(?<run>a+)").expect("compile");
    let data = &[b'a'; 4096];
    let mut walk = re.matches(data, Order::Backward, Overlap::Disallow);
    let mut credit = 500_000;
    assert_eq!(
        walk.resume_with_grant(&mut credit),
        Progress::Hit(4095..4096)
    );
    assert_eq!(walk.get(1), Some(4095..4096));
    // Every earlier winner also runs to the end. Cancel after several
    // discarded candidates. None may become a visible hit on yield.
    let mut until_cancel = 200_000;
    assert_eq!(walk.resume_with_grant(&mut until_cancel), Progress::Yield);
    assert_eq!(until_cancel, 0);
    assert_eq!(walk.get(1), None);
    drop(walk);
    let mut fresh = re.matches(data, Order::At(4094), Overlap::Allow);
    assert_eq!(fresh.resume(100), Progress::Hit(4094..4096));
    assert_eq!(fresh.get(1), Some(4094..4096));
}

type Slots = Vec<Option<Range<usize>>>;

fn at(re: &CaptureRegex, data: &[u8], pos: usize) -> Option<(Range<usize>, Slots)> {
    let mut cursor = re.scan(data, Order::At(pos));
    match cursor.resume(100_000) {
        Progress::Hit(span) => Some((
            span,
            (0..=re.group_count()).map(|i| cursor.get(i)).collect(),
        )),
        Progress::Miss => None,
        other => panic!("unexpected {other:?}"),
    }
}

fn compare(plain: &Regex, tag: &CaptureRegex, data: &[u8], order: Order, overlap: Overlap) {
    // Build the list first, then filter it. Never slice away assertion
    // context or try another alternative when a winner overlaps.
    let mut answers: Vec<_> = (0..=data.len()).filter_map(|i| at(tag, data, i)).collect();
    if order == Order::Backward {
        answers.reverse();
    }
    let mut accepted: Vec<Range<usize>> = vec![];
    let mut ordinary = plain.matches(data, order, overlap);
    let mut groups = tag.matches(data, order, overlap);
    for (span, slots) in answers {
        if overlap == Overlap::Disallow
            && accepted
                .iter()
                .any(|prev| span.start < prev.end && prev.start < span.end)
        {
            continue;
        }
        accepted.push(span.clone());
        assert_eq!(
            ordinary.resume(100_000),
            Progress::Hit(span.clone()),
            "{order:?} {overlap:?} {data:?}"
        );
        assert_eq!(
            groups.resume(100_000),
            Progress::Hit(span),
            "{order:?} {overlap:?} {data:?}"
        );
        for (index, expected) in slots.iter().enumerate() {
            assert_eq!(&groups.get(index), expected);
        }
        assert_eq!(groups.get(slots.len()), None);
    }
    assert_eq!(ordinary.resume(100_000), Progress::Miss);
    assert_eq!(groups.resume(100_000), Progress::Miss);
    assert!((0..=tag.group_count()).all(|i| groups.get(i).is_none()));
}

#[test]
fn matches_the_list_of_independent_anchored_winners() {
    let mut cases = 0;
    for pattern in [
        "",
        "()",
        "((a)|a)",
        "(a+?)|(ba*)",
        "(a?){1,3}",
        "((a)|b)*",
        "(aa)|(a)",
        "(a+)|()",
        "(.*?)(b|$)",
        "(aa|a)(?=b)|()",
        "(?<=a)(.)(?!a)",
        "(?<!b)(a*)(?=b|a)",
        "^(a*)|b$",
        "(?<=^a)((a|b)*)$",
        "(?:|a)*b",
        "(((?<=b)|ab)*|a)+b",
        "(\\xff*)(.?)",
        "([a\\xff]+)|(b+)",
    ] {
        let plain = Regex::new(pattern.as_bytes()).expect("plain");
        let tag = CaptureRegex::new(pattern.as_bytes()).expect("tagged");
        for len in 0..=4 {
            for mut bits in 0..3_usize.pow(len) {
                let data: Vec<_> = (0..len)
                    .map(|_| {
                        let ch = b"ab\xff"[bits % 3];
                        bits /= 3;
                        ch
                    })
                    .collect();
                for order in [Order::Forward, Order::Backward] {
                    for overlap in [Overlap::Allow, Overlap::Disallow] {
                        compare(&plain, &tag, &data, order, overlap);
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 8712);
}

#[test]
fn a_single_budget_survives_hits_yields_and_discarded_candidates() {
    for (pattern, data, order, overlap) in [
        (
            "(?<word>aa)|(a)",
            "aaaaa",
            Order::Backward,
            Overlap::Disallow,
        ),
        ("(.+)", "aaaaa", Order::Backward, Overlap::Disallow),
        (
            "(?<=a)(a?)(?=b|a)",
            "aabaa",
            Order::Backward,
            Overlap::Allow,
        ),
        ("(a*)", "aaaa", Order::Forward, Overlap::Disallow),
        ("(a+)", "aaaa", Order::Forward, Overlap::Allow),
        ("(a*)$", "", Order::At(0), Overlap::Allow),
        ("^(a+)$", "baaa", Order::Forward, Overlap::Allow),
    ] {
        let data = data.as_bytes();
        let re = CaptureRegex::new(pattern.as_bytes()).expect("compile");
        let mut walk = re.matches(data, order, overlap);
        let mut grant = 10000;
        let mut log = Vec::new();
        loop {
            let before = grant;
            let result = walk.resume_with_grant(&mut grant);
            let slots: Slots = (0..=re.group_count()).map(|i| walk.get(i)).collect();
            let finished = result == Progress::Miss;
            assert!(finished || matches!(result, Progress::Hit(_)));
            log.push((before - grant, result, slots));
            if finished {
                break;
            }
            assert!(log.len() <= data.len() + 1);
        }
        let cost = 10000 - grant;
        // Exhaust at every possible instruction, including precisely
        // after a hit. Growing a hard cap later cannot buy more work.
        for cap in 0..=cost {
            let mut limited = re
                .matches(data, order, overlap)
                .with_budget(cap)
                .with_budget(cost);
            let mut remaining = cap;
            for (steps, want, slots) in &log {
                let mut credit = cost + 1;
                let result = limited.resume_with_grant(&mut credit);
                assert_eq!(credit, cost + 1 - remaining.min(*steps));
                if remaining < *steps {
                    assert_eq!(result, Progress::Exhausted);
                    assert_eq!(limited.resume(usize::MAX), Progress::Exhausted);
                    assert!((0..=re.group_count()).all(|i| limited.get(i).is_none()));
                    break;
                }
                remaining -= steps;
                assert_eq!(&result, want);
                for (i, slot) in slots.iter().enumerate() {
                    assert_eq!(&limited.get(i), slot);
                }
            }
        }
        let mut slow = re.matches(data, order, overlap).with_budget(cost);
        for (steps, result, slots) in log {
            if steps > 0 {
                assert_eq!(slow.resume(0), Progress::Yield);
                assert!((0..=re.group_count()).all(|i| slow.get(i).is_none()));
                for _ in 1..steps {
                    assert_eq!(slow.resume(1), Progress::Yield);
                    assert!((0..=re.group_count()).all(|i| slow.get(i).is_none()));
                }
            }
            assert_eq!(slow.resume(steps.min(1)), result);
            for (i, slot) in slots.iter().enumerate() {
                assert_eq!(&slow.get(i), slot);
            }
        }
        assert_eq!(slow.resume(0), Progress::Miss);
    }
}
