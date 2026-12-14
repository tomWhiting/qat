//! A capture is an original byte span on the winning path. Provisional
//! hits and branches abandoned after a later failure cannot leak registers.
use lodestone_regex::{CaptureRegex, ErrorKind, GROUP_LIMIT, Order, Progress, Regex};
use std::ops::Range;

fn check(pat: &str, data: &[u8], order: Order, expected: &[Option<Range<usize>>]) {
    let re = CaptureRegex::new(pat.as_bytes()).expect("compile");
    assert_eq!(re.group_count() + 1, expected.len());
    let mut cursor = re.scan(data, order);
    assert_eq!(cursor.get(0), None);
    let answer = expected[0].clone().map_or(Progress::Miss, Progress::Hit);
    assert_eq!(cursor.resume(1_000_000), answer, "{pat}");
    assert_eq!(cursor.resume(0), answer);
    for (i, span) in expected.iter().enumerate() {
        assert_eq!(&cursor.get(i), span, "{pat} {data:?} group {i}");
    }
    assert_eq!(cursor.get(expected.len()), None);
    assert_eq!(cursor.get(usize::MAX), None);
}

#[test]
fn paths_restore_failed_siblings_and_keep_last_participation() {
    check(
        "(?<whole>(a)(b)|a)(c?)()",
        b"aa",
        Order::Forward,
        &[Some(0..1), Some(0..1), None, None, Some(1..1), Some(1..1)],
    );
    check(
        "((a)?b)+",
        b"abb",
        Order::Forward,
        &[Some(0..3), Some(2..3), Some(0..1)],
    );
    check(
        "((a)?b)+",
        b"abb",
        Order::Backward,
        &[Some(2..3), Some(2..3), None],
    );
    check(
        "(?:(a)|(b))+b",
        b"aabb",
        Order::At(0),
        &[Some(0..4), Some(1..2), Some(2..3)],
    );
    check(
        "(a)?(b*)",
        b"ab",
        Order::Backward,
        &[Some(2..2), None, Some(2..2)],
    );
    check(
        "(a+?)(a*)",
        b"aaa",
        Order::Forward,
        &[Some(0..3), Some(0..1), Some(1..3)],
    );
    check(
        "((b?)+|a)*",
        b"ba",
        Order::Forward,
        &[Some(0..1), Some(1..1), Some(1..1)],
    );
    check(
        "((a?)|b){1,3}a",
        b"baa",
        Order::At(0),
        &[Some(0..2), Some(0..1), Some(0..0)],
    );
    check(
        "(a)(?!b)|(ab)",
        b"xxab",
        Order::Forward,
        &[Some(2..4), None, Some(2..4)],
    );
    check("(a?){2}b", b"ab", Order::At(0), &[Some(0..2), Some(1..1)]);
    check(
        "(a){0}()",
        b"",
        Order::At(0),
        &[Some(0..0), None, Some(0..0)],
    );
    check(
        "(?<=^x)(.)(?=y$)",
        b"x\xffy",
        Order::Backward,
        &[Some(1..2), Some(1..2)],
    );
    check(
        "^((a)*)z$",
        &[b'a'; 512],
        Order::Forward,
        &[None, None, None],
    );
}

#[test]
fn a_failed_empty_exit_cannot_supply_an_inner_group() {
    // At 1 the lookbehind succeeds, but the trailing b cannot follow it.
    // The consuming ab arm goes too far. The winner takes a, then an
    // empty outer iteration at 2 with zero inner iterations.
    check(
        "(((?<=b)|ab)*|a)+b",
        b"bab",
        Order::At(1),
        &[Some(1..3), Some(2..2), None],
    );
}

#[test]
fn names_rejections_and_independent_budgets() {
    let re = CaptureRegex::new(br"(?<item>(?:v|w)(_?))(?<_id2>\d+)").expect("named");
    assert_eq!(re.group_count(), 3);
    assert_eq!(re.group_index("item"), Some(1));
    assert_eq!(re.group_index("_id2"), Some(3));
    assert_eq!(re.group_index("_ID2"), None);
    assert_eq!(re.group_index(""), None);
    assert_eq!(
        Regex::new(b"(?<name>a)").expect_err("ordinary").kind,
        ErrorKind::Unsupported
    );
    for (pat, kind, span) in [
        ("(?<1>x)", ErrorKind::Syntax, 0..4),
        ("(?<>x)", ErrorKind::Syntax, 0..4),
        ("(?<x", ErrorKind::Syntax, 0..4),
        ("(?<x>a)(?<x>b)", ErrorKind::Syntax, 7..12),
        ("(?=(b))", ErrorKind::Unsupported, 3..4),
        ("(?!(?<x>a)){0}", ErrorKind::Unsupported, 3..8),
        (r"(a)\1", ErrorKind::Unsupported, 3..5),
        ("(?P<x>a)", ErrorKind::Unsupported, 0..3),
        ("((?=a+)){0}", ErrorKind::VariableWidth, 1..7),
        ("(?<=((?:a)))", ErrorKind::Unsupported, 4..5),
    ] {
        let err = CaptureRegex::new(pat.as_bytes()).expect_err(pat);
        assert_eq!((err.kind, err.span), (kind, span), "{pat}");
    }
    let longest = "x".repeat(4091);
    let pattern = format!("(?<{longest}>)");
    let named = CaptureRegex::new(pattern.as_bytes()).expect("at pattern length limit");
    assert_eq!(named.group_index(&longest), Some(1));
    let long = CaptureRegex::new(format!("{pattern}x").as_bytes()).expect_err("one over");
    assert_eq!((long.kind, long.span), (ErrorKind::Limit, 4096..4097));
    let groups = "()".repeat(GROUP_LIMIT);
    check(
        &groups,
        b"",
        Order::Forward,
        &vec![Some(0..0); GROUP_LIMIT + 1],
    );
    let err = CaptureRegex::new(format!("{groups}()").as_bytes()).expect_err("too many");
    assert_eq!(err.kind, ErrorKind::Limit);
    assert_eq!(err.span, groups.len()..groups.len() + 1);
    CaptureRegex::new(b"(a{4093})").expect("two tags, body and accept");
    assert_eq!(
        CaptureRegex::new(b"(a{4094})").expect_err("tag cost").kind,
        ErrorKind::Limit
    );
    assert!(Regex::new(b"(a{4095})").is_ok());
}

#[test]
fn a_pair_of_tags_costs_two_steps_at_a_fixed_start() {
    // byte, advance, accept, settle. The tagged path also opens and closes.
    let mut plain = Regex::new(b"(a)")
        .expect("plain")
        .stream(Order::At(0), 0..=0);
    let mut tags = CaptureRegex::new(b"(a)")
        .expect("tagged")
        .stream(Order::At(0), 0..=0);
    let mut grant = 10;
    assert_eq!(
        plain.feed_with_grant(0, b"a", true, &mut grant),
        Ok(Progress::Hit(0..1))
    );
    assert_eq!(grant, 6);
    assert_eq!(
        tags.feed_with_grant(0, b"a", true, &mut grant),
        Ok(Progress::Hit(0..1))
    );
    assert_eq!(grant, 0);
    assert_eq!(tags.get(1), Some(0..1));
}

fn partition(
    re: &CaptureRegex,
    data: &[u8],
    order: Order,
    cuts: usize,
    mut left: usize,
    expected: &Progress,
    groups: &[Option<Range<usize>>],
) {
    let mut stream = re.stream(order, 0..=usize::MAX).with_budget(left);
    let mut end = stream.next_offset();
    let mut eof = false;
    for _ in 0..10000 {
        let pos = stream.next_offset();
        for slot in 0..=re.group_count() {
            assert_eq!(stream.get(slot), None, "premature match");
        }
        let mut grant = 1;
        let reply = stream
            .feed_with_grant(pos, &data[pos..end], eof, &mut grant)
            .expect("valid cut");
        left -= 1 - grant;
        match reply {
            Progress::Yield => assert_eq!(grant, 0),
            Progress::NeedInput => {
                assert!(!eof);
                assert_eq!(grant, 1);
                assert_eq!(stream.next_offset(), end);
                if end == data.len() {
                    eof = true;
                } else {
                    end += 1;
                    while end < data.len() && cuts & (1 << (end - 1)) == 0 {
                        end += 1;
                    }
                }
            }
            result => {
                assert_eq!(&result, expected);
                assert_eq!(left, 0);
                for (i, span) in groups.iter().enumerate() {
                    assert_eq!(&stream.get(i), span);
                }
                return;
            }
        }
    }
    panic!("stalled capture");
}

#[test]
fn every_read_cut_preserves_registers_and_exact_step_budget() {
    for (pat, data) in [
        (r"(((?<=b)|ab)*|a)+b", "bab"),
        (r"(?<=id=)(?<d>\d+)(?=;)", "id=012;"),
        (r"((a)?b)+?", "abb"),
        (r"((b|a??)*|a)*?(b)", "aabb"),
        (r"(?<g>a+)|()", "aaa"),
        (r"^(?:(a)|(b?)){1,3}(?<!a)$", "abb"),
        (r"((b?)+|a)*(?<!a)", "ba"),
        (r"((?:|a)*)b", "aab"),
        (r"^()$", ""),
        (r"^(())z", "a"),
    ] {
        let re = CaptureRegex::new(pat.as_bytes()).expect("compile");
        for order in [Order::Forward, Order::Backward, Order::At(data.len() / 2)] {
            let mut cursor = re.scan(data.as_bytes(), order);
            let mut cost = 1;
            while cursor.resume(1) == Progress::Yield {
                cost += 1;
                assert!(cost < 10000);
                assert!((0..=re.group_count()).all(|i| cursor.get(i).is_none()));
            }
            let expected = cursor.resume(0);
            let groups: Vec<_> = (0..=re.group_count()).map(|i| cursor.get(i)).collect();
            assert!(matches!(expected, Progress::Hit(_) | Progress::Miss));
            let mut short = re
                .scan(data.as_bytes(), order)
                .with_budget(cost - 1)
                .with_budget(cost);
            assert_eq!(short.resume(cost), Progress::Exhausted);
            assert_eq!(short.resume(1), Progress::Exhausted);
            assert!((0..=re.group_count()).all(|i| short.get(i).is_none()));
            for cuts in 0..1 << data.len().saturating_sub(1) {
                partition(&re, data.as_bytes(), order, cuts, cost, &expected, &groups);
                partition(
                    &re,
                    data.as_bytes(),
                    order,
                    cuts,
                    cost - 1,
                    &Progress::Exhausted,
                    &vec![None; groups.len()],
                );
            }
        }
    }
}

#[test]
fn rejected_feeds_and_restart_do_not_publish_stale_groups() {
    use lodestone_regex::InputError;
    let mut s = CaptureRegex::new(b"(?<=x)(a+)(?=y$)|()$")
        .expect("compile")
        .stream(Order::Forward, 1..=1);
    assert_eq!(s.feed(0, b"xaa", false, 100), Ok(Progress::NeedInput));
    assert_eq!(s.get(1), None);
    let mut left = 100;
    assert_eq!(
        s.feed_with_grant(7, b"", false, &mut left),
        Err(InputError::Offset { expected: 3 })
    );
    assert_eq!(left, 100);
    assert_eq!(s.feed(3, b"y", true, 100), Ok(Progress::Hit(1..3)));
    assert_eq!(s.get(1), Some(1..3));
    assert_eq!(s.feed(4, b"z", true, 100), Err(InputError::ChangedEnd));
    assert_eq!(s.get(1), Some(1..3));
    s.restart(Order::Forward, usize::MAX..=usize::MAX, 100);
    assert_eq!(s.get(0), None);
    assert_eq!(s.get(1), None);
    let pos = usize::MAX - 1;
    assert_eq!(s.feed(pos, b"xx", true, 100), Err(InputError::Overflow));
    assert_eq!(
        s.feed(pos, b"x", true, 100),
        Ok(Progress::Hit(usize::MAX..usize::MAX))
    );
    assert_eq!(s.get(2), Some(usize::MAX..usize::MAX));
    assert_eq!(s.get(1), None);
    s.restart(Order::At(0), 0..=0, 0);
    assert_eq!(s.feed(0, b"", true, 1), Ok(Progress::Exhausted));
    assert_eq!(s.get(2), None);
}

#[test]
fn long_capture_keeps_offsets_without_retaining_the_matched_bytes() {
    let mut stream = CaptureRegex::new(b"(?<body>a+)(?=b)")
        .expect("compile")
        .stream(Order::Forward, 0..=usize::MAX);
    for i in 0..128 {
        assert_eq!(
            stream.feed(i * 512, &[b'a'; 512], false, 10000),
            Ok(Progress::NeedInput)
        );
        assert_eq!(stream.earliest_start(), 0);
        assert_eq!(stream.get(1), None);
        assert!(stream.retained() <= 2);
    }
    assert_eq!(
        stream.feed(65536, b"b", false, 100),
        Ok(Progress::Hit(0..65536))
    );
    assert_eq!(stream.get(1), Some(0..65536));
}

#[test]
fn a_settled_match_releases_the_streams_history_floor() {
    let mut plain = Regex::new(b"((a)|b)+")
        .expect("compile")
        .stream(Order::Forward, 0..=usize::MAX);
    let mut tagged = CaptureRegex::new(b"((a)|b)+")
        .expect("compile")
        .stream(Order::Forward, 0..=usize::MAX);
    assert_eq!(plain.feed(0, b"aaa", true, 100), Ok(Progress::Hit(0..3)));
    assert_eq!(tagged.feed(0, b"aaa", true, 100), Ok(Progress::Hit(0..3)));
    assert_eq!(plain.earliest_start(), 3);
    assert_eq!(tagged.earliest_start(), 3);
    assert_eq!(tagged.get(2), Some(2..3));
}
