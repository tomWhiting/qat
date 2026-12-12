use lodestone_regex::{ErrorKind, LIMIT, Order, Progress, Regex};

#[test]
fn reject_expansion_even_without_emitting_a_byte() {
    for pattern in [
        &vec![b'a'; LIMIT + 1][..],
        b"a{4097}",
        b"a{4096}", // The accept instruction also counts.
        b"(a{100}){100}",
        b"(?:(?:){4096}){4096}",
        b"(?=(?:ab){4096})",
    ] {
        let err = Regex::new(pattern).expect_err("finite compiler budget");
        assert_eq!(err.kind, ErrorKind::Limit);
        assert!(err.span.start < err.span.end && err.span.end <= pattern.len());
    }
    let re = Regex::new(b"a{4095}").expect("exactly full");
    assert_eq!(re.at(&[b'a'; LIMIT], 0), Some(0..LIMIT - 1));
    let err = Regex::new(b"(?=a+){0}").expect_err("dead assertion still validated");
    assert_eq!(err.kind, ErrorKind::VariableWidth);
    assert_eq!(err.span, 0..6);
}

#[test]
fn every_step_can_yield_and_exhaustion_never_commits_a_provisional_match() {
    for (pattern, input) in [
        (&br"(?<=id|no)d{2}(?!d)"[..], &b"id123no90"[..]),
        (b"a+|", b"aaab"),
        (b"((b?)+|a)*", b"ba"),
        (b"(?=a{30})a", &[b'a'; 30]),
        (b"(?<!b)b$", b"bb"),
        (b"", b""),
    ] {
        let re = Regex::new(pattern).expect("compiled");
        for order in [
            Order::Forward,
            Order::Backward,
            Order::At(0),
            Order::At(input.len()),
            Order::At(usize::MAX),
        ] {
            let expected = re.scan(input, order).resume(10000);
            assert!(matches!(expected, Progress::Hit(_) | Progress::Miss));
            let mut cursor = re.scan(input, order);
            let mut steps = 1;
            assert_eq!(cursor.resume(0), Progress::Yield);
            while cursor.resume(1) == Progress::Yield {
                steps += 1;
                assert!(steps <= 10000);
            }
            assert_eq!(cursor.resume(0), expected);
            assert_eq!(
                re.scan(input, order).with_budget(steps).resume(steps),
                expected
            );
            let mut short = re
                .scan(input, order)
                .with_budget(steps - 1)
                .with_budget(steps);
            assert_eq!(short.resume(steps), Progress::Exhausted);
            assert_eq!(short.resume(1), Progress::Exhausted);
        }
    }
}

#[test]
fn bounded_repeats_expand_in_priority_order_even_when_nullable() {
    let re = Regex::new(b"(?:a?|b){1,3}a").expect("bounded");
    assert_eq!(re.at(b"baa", 0), Some(0..2));
}

#[test]
fn long_failure_shares_work_between_candidate_starts() {
    let re = Regex::new(b"a+b").expect("simple");
    let input = [b'a'; 10_000];
    for order in [Order::Forward, Order::Backward] {
        let mut cursor = re.scan(&input, order).with_budget(input.len() * 12);
        assert_eq!(cursor.resume(usize::MAX), Progress::Miss);
    }
}

#[test]
fn maximum_nesting_keeps_the_empty_iteration_tag_distinct() {
    let pattern = format!("{}a*{}b", "(".repeat(32), ")*".repeat(32));
    let re = Regex::new(pattern.as_bytes()).expect("maximum group depth");
    for (input, answer) in [(&b"b"[..], 0..1), (b"aaab", 0..4)] {
        let mut cursor = re.scan(input, Order::Forward).with_budget(100_000);
        assert_eq!(cursor.resume(100_000), Progress::Hit(answer));
    }
}
