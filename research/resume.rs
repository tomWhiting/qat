//! Can adjacent limits share a stop check without losing logical progress?
//! rustc --edition 2024 --test research/resume.rs -o "$work/resume"
//! "$work/resume" --nocapture
//!
//! Events in one immutable generation each produce zero or more values.
//! Charge one unit for opening an event and one for emitting a value. The
//! length is known, so EOF costs no read. Only the host acknowledges events.
//! The host retains an exact cursor in memory. No wire format or recovery
//! after process loss is modelled.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Read(usize),
    Emit(usize, usize),
}

use Action::{Emit, Read};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cursor {
    generation: u64,
    plan: u64,
    limits: [usize; 2],
    passed: [usize; 2],
    reads: usize,
    // First unsettled event and next output within it. reads > event
    // means that the input is already available across the suspension.
    event: usize,
    ordinal: usize,
}

#[derive(Debug, PartialEq, Eq)]
enum Stop {
    Page,
    Yield,
    Done,
}

struct Host<'a> {
    input: &'a [usize],
    expected: Cursor,
    acknowledged: usize,
}

impl<'a> Host<'a> {
    const fn new(input: &'a [usize], limits: [usize; 2]) -> Self {
        Self {
            input,
            expected: Cursor {
                generation: 41,
                plan: 7,
                limits,
                passed: [0; 2],
                reads: 0,
                event: 0,
                ordinal: 0,
            },
            acknowledged: 0,
        }
    }

    fn acknowledge(&mut self, through: usize) -> bool {
        if !(self.acknowledged..=self.expected.event).contains(&through) {
            return false;
        }
        self.acknowledged = through;
        true
    }

    fn resume(
        &mut self,
        mut cursor: Cursor,
        mut page: usize,
        mut work: usize,
        log: &mut Vec<Action>,
    ) -> Option<Stop> {
        if cursor != self.expected || page == 0 || work == 0 {
            return None;
        }
        let stop_at = cursor.limits[0].min(cursor.limits[1]);
        let stop = loop {
            if cursor.event == self.input.len() || cursor.passed[0] == stop_at {
                break Stop::Done;
            }
            if page == 0 {
                break Stop::Page;
            }
            if work == 0 {
                break Stop::Yield;
            }
            work -= 1;
            if cursor.event == cursor.reads {
                log.push(Read(cursor.event));
                cursor.reads += 1;
            } else {
                log.push(Emit(cursor.event, cursor.ordinal));
                cursor.ordinal += 1;
                for count in &mut cursor.passed {
                    *count += 1;
                }
                page -= 1;
            }
            if cursor.ordinal == self.input[cursor.event] {
                cursor.event += 1;
                cursor.ordinal = 0;
            }
        };
        self.expected = cursor;
        Some(stop)
    }
}

// Independent unfused iterator. Log the actual reads as well as the
// emitted values, including any trailing events that give no output.
fn direct(input: &[usize], [a, b]: [usize; 2]) -> Vec<Action> {
    let log = std::cell::RefCell::new(Vec::new());
    input
        .iter()
        .enumerate()
        .inspect(|&(i, _)| log.borrow_mut().push(Read(i)))
        .flat_map(|(i, &n)| (0..n).map(move |k| Emit(i, k)))
        .take(a)
        .take(b)
        .for_each(|item| log.borrow_mut().push(item));
    log.into_inner()
}

fn check(input: &[usize], limits: [usize; 2], page: usize, work: usize, reference: &[Action]) {
    let mut host = Host::new(input, limits);
    let mut log = Vec::new();
    loop {
        let before = log.len();
        let stop = host
            .resume(host.expected, page, work, &mut log)
            .expect("fresh cursor");
        assert_eq!(log, &reference[..log.len()]);
        let produced = log.iter().filter(|a| matches!(a, Emit(..))).count();
        let cursor = host.expected;
        assert_eq!(cursor.passed, [produced; 2]);
        assert_eq!(cursor.reads, log.len() - produced);
        let position = match log.last() {
            Some(&Read(i)) if input[i] != 0 => (i, 0),
            Some(&Emit(i, k)) if k + 1 < input[i] => (i, k + 1),
            _ => (cursor.reads, 0),
        };
        assert_eq!((cursor.event, cursor.ordinal), position);
        assert_eq!(host.acknowledged, 0);
        let delta = &log[before..];
        let outputs = delta.iter().filter(|a| matches!(a, Emit(..))).count();
        assert!(outputs <= page && delta.len() <= work);
        if log.len() == reference.len() {
            assert_eq!(stop, Stop::Done);
            return;
        }
        assert_ne!(delta, []);
        if outputs == page {
            assert_eq!(stop, Stop::Page);
        } else {
            assert_eq!(stop, Stop::Yield);
            assert_eq!(delta.len(), work);
        }
    }
}

#[test]
fn every_suspension_matches_unfused_demand() {
    const LIMITS: [usize; 6] = [0, 1, 2, 3, 5, 13];
    let mut cases = 0;
    for code in 0..256 {
        let input = [0, 2, 4, 6].map(|shift| (code >> shift) & 3);
        for a in LIMITS {
            for b in LIMITS {
                let reference = direct(&input, [a, b]);
                for page in [1, 2, 8] {
                    for work in [1, 3, 8] {
                        check(&input, [a, b], page, work, &reference);
                        cases += 1;
                    }
                }
            }
        }
    }
    println!("{cases} traces");
}

#[test]
fn reject_skips_duplicates_and_lost_logical_state_before_demand() {
    let mut host = Host::new(&[0, 3, 1], [5, 3]);
    let mut log = Vec::new();
    let start = host.expected;
    assert_eq!(host.resume(start, 1, 8, &mut log), Some(Stop::Page));
    let one = host.expected;
    assert_eq!(log, [Read(0), Read(1), Emit(1, 0)]);
    assert_eq!(host.acknowledged, 0);
    assert!(!host.acknowledge(2));
    assert!(host.acknowledge(1));
    for wrong in [
        start,
        Cursor { ordinal: 0, ..one },
        Cursor { ordinal: 2, ..one },
        Cursor { event: 2, ..one },
        Cursor {
            passed: [1, 0],
            ..one
        },
        Cursor {
            limits: [3, 5],
            ..one
        },
        Cursor {
            generation: 42,
            ..one
        },
        Cursor { plan: 8, ..one },
    ] {
        assert_eq!(host.resume(wrong, 3, 8, &mut log), None);
        assert_eq!(host.expected, one);
        assert_eq!(log.len(), 3);
    }
    assert_eq!(host.resume(one, 3, 8, &mut log), Some(Stop::Done));
    assert_eq!(host.expected.passed, [3, 3]);
    assert_eq!(host.acknowledged, 1);
    assert_eq!(&log[3..], [Emit(1, 1), Emit(1, 2)]);
}

#[test]
fn a_semantic_limit_can_finish_inside_an_unacknowledged_event() {
    let mut host = Host::new(&[3], [2, 5]);
    let mut log = Vec::new();
    let start = host.expected;
    assert_eq!(host.resume(start, 0, 8, &mut log), None);
    assert_eq!(host.resume(start, 2, 0, &mut log), None);
    assert_eq!(log, []);
    assert_eq!(host.resume(start, 2, 8, &mut log), Some(Stop::Done));
    assert_eq!((host.expected.event, host.expected.ordinal), (0, 2));
    assert!(!host.acknowledge(1));
}
