use lodestone_regex::{InputError, Order, Progress, Regex};

fn partition(re: &Regex, data: &[u8], order: Order, cuts: usize, budget: usize) -> Progress {
    let mut stream = re.stream(order, 0..=usize::MAX).with_budget(budget);
    let mut end = stream.next_offset();
    let mut eof = false;
    for _ in 0..10000 {
        let pos = stream.next_offset();
        let status = stream
            .feed(pos, &data[pos..end], eof, 1)
            .expect("valid read");
        match status {
            Progress::Yield => (),
            Progress::NeedInput => {
                assert!(!eof);
                assert_eq!(stream.next_offset(), end);
                let mut left = 1;
                assert_eq!(
                    stream.feed_with_grant(end, b"", false, &mut left),
                    Ok(Progress::NeedInput)
                );
                assert_eq!(left, 1);
                if end == data.len() {
                    eof = true;
                } else {
                    end += 1;
                    while end < data.len() && cuts & (1 << end) == 0 {
                        end += 1;
                    }
                }
            }
            result => return result,
        }
    }
    panic!("stalled");
}

#[test]
fn every_partition_and_single_step_preserve_order_and_exact_work() {
    for (pat, data) in [
        (&br"(?<=id=)[0-9]{4}(?=;)"[..], &b"id=9021;"[..]),
        (b"(?<!x)a(?!bb)", b"xaaab"),
        (b"(?=ab$)a|a+", b"aaab"),
        (b"(?<=^aa)b$", b"aab"),
        (b"(a?|b)*?b", b"abab"),
        (b"^|$", b""),
        (b"a+|", b"aa"),
        (b"(?<=a$)|b", b"a"),
        (b"(?=ab)c", b"aba"),
        (b"a+b", b"aaaa"),
        (b"ab|a", b"a"),
    ] {
        let re = Regex::new(pat).expect("compile");
        for order in [Order::Forward, Order::Backward, Order::At(data.len() / 2)] {
            let mut reference = re.scan(data, order);
            let mut steps = 1;
            while reference.resume(1) == Progress::Yield {
                steps += 1;
            }
            let answer = reference.resume(0);
            for cuts in 0..1 << data.len().saturating_sub(1) {
                assert_eq!(
                    partition(&re, data, order, cuts, steps),
                    answer,
                    "{pat:?} {order:?} {cuts}"
                );
                assert_eq!(
                    partition(&re, data, order, cuts, steps - 1),
                    Progress::Exhausted
                );
            }
        }
    }
}

#[test]
fn wait_only_for_unsettled_priority_or_context() {
    for (pat, answer) in [
        (&b"a|ab"[..], Progress::Hit(0..1)),
        (b"ab|a", Progress::NeedInput),
        (b"a(?!b)", Progress::NeedInput),
        (b"a$", Progress::NeedInput),
        (b"a+", Progress::NeedInput),
        (b"a+?", Progress::Hit(0..1)),
        (b"(?!ba)a", Progress::Hit(0..1)),
    ] {
        let mut s = Regex::new(pat)
            .expect("compile")
            .stream(Order::Forward, 0..=usize::MAX);
        assert_eq!(s.feed(0, b"a", false, 100), Ok(answer));
        assert_eq!(s.feed(1, b"", true, 100), Ok(Progress::Hit(0..1)));
    }
}

#[test]
fn starts_do_not_clip_assertions_or_fabricate_boundaries() {
    let base = 1usize << 34;
    let re = Regex::new(b"^a|(?<=b)a+(?=x)").expect("compile");
    let mut s = re.stream(Order::Backward, base..=base + 1);
    assert_eq!(s.next_offset(), base - 1);
    assert_eq!(
        s.feed(base, b"a", true, 8),
        Err(InputError::Offset { expected: base - 1 })
    );
    assert_eq!(
        s.feed(base - 1, b"aba", false, 100),
        Ok(Progress::NeedInput)
    );
    assert_eq!(s.earliest_start(), base + 1);
    assert_eq!(
        s.feed(base + 2, b"ax", false, 100),
        Ok(Progress::Hit(base + 1..base + 3))
    );
    let mut s = re.stream(Order::Forward, 0..=2);
    assert_eq!(s.feed(0, b"ba", true, 0), Ok(Progress::Yield));
    assert_eq!(s.feed(0, b"bax", false, 12), Err(InputError::ChangedEnd));
    assert_eq!(s.feed(0, b"ba", false, 100), Ok(Progress::Miss));
    let mut s = re.stream(Order::At(usize::MAX), 0..=usize::MAX);
    assert_eq!(
        s.feed(usize::MAX - 1, b"ab", false, 4),
        Err(InputError::Overflow)
    );
}

#[test]
fn crossing_many_reads_keeps_only_assertion_context() {
    let re = Regex::new(b"(?<=aaa)a+(?=bbb$)").expect("compile");
    let mut s = re.stream(Order::Forward, 0..=usize::MAX);
    for i in 0..128 {
        assert_eq!(
            s.feed(i * 512, &[b'a'; 512], false, usize::MAX),
            Ok(Progress::NeedInput)
        );
        assert!(s.retained() <= 7);
        assert_eq!(s.earliest_start(), 3);
    }
    assert_eq!(s.feed(65536, b"bbb", false, 100), Ok(Progress::NeedInput));
    assert_eq!(s.retained(), 6);
    assert_eq!(s.feed(65539, b"", true, 100), Ok(Progress::Hit(3..65536)));
}

#[test]
fn exhausted_start_range_does_not_revisit_its_last_boundary() {
    let mut starts = 2..=2;
    assert_eq!(starts.next(), Some(2));
    let mut s = Regex::new(b"$")
        .expect("compile")
        .stream(Order::Forward, starts);
    assert_eq!(s.feed(s.next_offset(), b"", true, 5), Ok(Progress::Miss));
}

#[test]
fn restart_discards_history_pending_assertions_end_and_budget() {
    let re = Regex::new(br"(?<=b)a+(?=xy)|^z$").expect("compile");
    let mut cursor = re.stream(Order::Forward, 0..=55);
    assert_eq!(cursor.feed(0, b"baax", false, 100), Ok(Progress::NeedInput));
    assert!(cursor.retained() > 0);
    for (order, lo, data, budget) in [
        (Order::At(0), 0, b"z".as_slice(), 500),
        (Order::Forward, 1, b"baaxy", 0),
        (Order::Backward, 1, b"baaxybaxy", 500),
        (Order::Forward, 0, b"", 500),
        (Order::Forward, 1, b"baaxy", 500),
    ] {
        let range = lo..=data.len();
        let mut fresh = re.stream(order, range.clone()).with_budget(budget);
        cursor.restart(order, range, budget);
        assert_eq!(cursor.retained(), 0);
        // Count one-step calls on an independent cursor and compare
        // with the charge for running the same domain in one grant.
        let mut left = 1_000;
        let pos = cursor.next_offset();
        let actual = cursor
            .feed_with_grant(pos, &data[pos..], true, &mut left)
            .expect("closed");
        let mut spent = 0;
        cursor.restart(order, lo..=data.len(), budget);
        for _ in 0..=budget {
            let pos = fresh.next_offset();
            assert_eq!(cursor.next_offset(), pos);
            assert_eq!(cursor.earliest_start(), fresh.earliest_start());
            let expected = fresh.feed(pos, &data[pos..], true, 1).expect("closed");
            assert_eq!(
                cursor.feed(pos, &data[pos..], true, 1),
                Ok(expected.clone())
            );
            spent += usize::from(budget > 0);
            if expected != Progress::Yield {
                assert_eq!(actual, expected);
                assert_eq!(left, 1_000 - spent);
                break;
            }
        }
    }
    // Abandon after a single step with a closed end. The next domain has a different end.
    cursor.restart(Order::Forward, 0..=5, 500);
    assert_eq!(cursor.feed(0, b"baaxy", true, 1), Ok(Progress::Yield));
    cursor.restart(Order::At(0), 0..=1, 500);
    assert_eq!(cursor.feed(0, b"z", true, 500), Ok(Progress::Hit(0..1)));
}
