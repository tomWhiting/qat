//! R35. Pure host models. Durable positions are scoped to one partition
//! or attempt. History is inclusive, live delivery preserves commit order.
//! The subscription buffers every event committed after registration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Durable(usize),
    LiveOnly,
}
use Item::{Durable, LiveOnly};

fn pages(log: &[usize], size: usize, by_count: bool) -> Vec<usize> {
    let mut from = 0usize;
    let mut output = Vec::new();
    loop {
        let mut page = log
            .iter()
            .copied()
            .filter(|&id| id >= from)
            .take(size)
            .peekable();
        if page.peek().is_none() {
            return output;
        }
        let previous = output.len();
        output.extend(page);
        from = if by_count {
            from + output.len() - previous
        } else {
            output.last().unwrap().checked_add(1).unwrap()
        };
    }
}

#[test]
fn sparse_positions_cannot_be_inferred_from_the_page_length() {
    assert_eq!(pages(&[0, 2], 2, true), [0, 2, 2]);
    for mask in 0..256 {
        let log: Vec<_> = (0..8).filter(|i| mask & (1 << i) != 0).collect();
        for size in 1..=8 {
            assert_eq!(pages(&log, size, false), log);
        }
    }
}

fn join(history: &[Item], live: &[Item], floor: usize) -> Vec<Item> {
    let mut out = history.to_vec();
    out.extend(
        live.iter()
            .copied()
            .filter(|e| !matches!(e, Durable(n) if *n <= floor)),
    );
    out
}

#[test]
fn a_commit_between_subscribe_and_snapshot_can_arrive_twice() {
    let live = [Durable(5), LiveOnly, Durable(6)];
    let replay = [Durable(5)];
    assert_eq!(
        join(&replay, &live, 4),
        [Durable(5), Durable(5), LiveOnly, Durable(6)]
    );
    assert_eq!(join(&replay, &live, 5), live);
    let expected: Vec<_> = (5..=12).map(Durable).collect();
    for subscribed in 0..=expected.len() {
        for captured in subscribed..=expected.len() {
            let history = &expected[..captured];
            let queue = &expected[subscribed..];
            assert_eq!(join(history, queue, 4 + captured), expected);
        }
    }
}
