//! R62. Heap retained by a full window of workers, through a stop inside a
//! real stage and through release. Single thread, no timing. Figures are
//! requested bytes from the allocation probe, not process footprint.
//!
//! Each worker fills its record's share of the store and is pushed back
//! with its decoded text and matcher scratch alive. Then one of three
//! things happens. The stop reaches every worker inside its next step,
//! which is the step that finds the first hit. Or it reaches the workers
//! and the consumer never asks. Or only the consumer hears it. Charges are
//! compared with the serial run stopped at the same poll.
#[path = "matcher/heap.rs"]
mod heap;
#[path = "../examples/pipeline/host.rs"]
mod host;

use host::{Fault, Hit, Matches, Select};
use lodestone_jq::Query;
use lodestone_pipeline::ordered::{Pulled, Refused, Tick, Unit, Worker};
use lodestone_pipeline::{Chain, Error, Failure, Limits, Plan, Step, source};
use lodestone_regex::Regex;
use std::num::NonZeroUsize;

const CAPS: Limits = Limits {
    work: 1 << 20,
    outputs: 1 << 20,
};
const LIMIT: usize = 1 << 20;
const LARGE: NonZeroUsize = NonZeroUsize::MAX;

type Piece = Unit<Hit, Fault>;
type Record<'a> = Result<&'a [u8], Fault>;

fn live() -> usize {
    heap::counters().2
}

/// Two IDs with filler between them. The second is spelt with an escape.
fn document(filler: usize) -> Vec<u8> {
    let mut text = br#"{"content":"id=0001;"#.to_vec();
    text.resize(text.len() + filler, b'x');
    text.extend_from_slice(br#"id=\u0030002;"}"#);
    text
}

fn prefix<'a>(
    query: &Query<'_>,
    regex: &Regex,
) -> Plan<impl Chain<Input = &'a [u8], Output = Hit, Error = Fault>> {
    source()
        .then(Select(query))
        .expect("jq binds")
        .then(Matches(regex))
        .expect("matches binds")
}

/// Stop polls of each unit of the first record, on a run nobody stops.
fn polls<C: Chain<Output = Hit, Error = Fault>>(
    prefix: &Plan<C>,
    input: &[Result<C::Input, Fault>],
) -> Vec<usize> {
    let mut storage: Vec<Option<Piece>> = (0..4096).map(|_| None).collect();
    let mut merge = prefix
        .merge::<1>(input, &[LIMIT], &mut storage, CAPS)
        .expect("merge");
    let mut worker = merge.worker(0).expect("worker");
    let mut asked = Vec::new();
    loop {
        let mut count = 0;
        let Tick::Unit(piece) = worker.tick(|| {
            count += 1;
            false
        }) else {
            return asked;
        };
        asked.push(count);
        assert!(merge.offer(piece).is_ok(), "the probe store is too small");
    }
}

/// What the consumer was told, and what the answer paid.
#[derive(Debug, PartialEq, Eq)]
struct Answer {
    stopped: Error<Fault>,
    reads: usize,
    remaining: Limits,
}

/// The serial run with the stop raised at one poll of the whole run,
/// counted from one. Also its scratch after `units` units and at the end.
fn serial<C: Chain<Output = Hit, Error = Fault>>(
    plan: &Plan<C>,
    input: &[Result<C::Input, Fault>],
    units: usize,
    raised: usize,
) -> (Answer, usize, usize) {
    let mark = live();
    let mut run = plan.run(input, CAPS);
    let mut asked = 0;
    for _ in 0..units {
        let step = run.pull(NonZeroUsize::MIN, || {
            asked += 1;
            asked >= raised
        });
        if raised > asked {
            assert!(matches!(step, Ok(Step::Yield | Step::Output { .. })));
        }
    }
    let held = live() - mark;
    let stopped = loop {
        let step = run.pull(LARGE, || {
            asked += 1;
            asked >= raised
        });
        match step {
            Ok(Step::Yield | Step::Output { .. }) => (),
            Ok(other) => panic!("the serial run ended with {other:?}"),
            Err(stopped) => break stopped,
        }
    };
    let answer = Answer {
        stopped,
        reads: run.reads(),
        remaining: run.remaining(),
    };
    (answer, held, live() - mark)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Path {
    /// Every worker is stopped inside its next step. The consumer asks too.
    Heard,
    /// Every worker is stopped inside its next step. The consumer is silent.
    WorkersOnly,
    /// Only the consumer hears the stop.
    ConsumerOnly,
}

/// Scratch in bytes at each point, and the answer.
#[derive(Debug)]
struct Row {
    store: usize,
    full: usize,
    after_stop: usize,
    after_answer: usize,
    after_return: usize,
    after_drop: usize,
    handed_back: usize,
    answer: Answer,
}

fn window<C: Chain<Output = Hit, Error = Fault>, const W: usize>(
    prefix: &Plan<C>,
    input: &[Result<C::Input, Fault>],
    depth: usize,
    path: Path,
) -> Row {
    let before = live();
    let mut storage: Vec<Option<Piece>> = (0..W * depth).map(|_| None).collect();
    let store = live() - before;
    let mut merge = prefix
        .merge::<W>(input, &[LIMIT], &mut storage, CAPS)
        .expect("merge");
    let mut hands: Vec<(Worker<'_, C>, Option<Piece>)> = Vec::with_capacity(W);
    let mark = live();

    // Fill the window. Every worker is pushed back between two steps.
    for record in 0..W {
        let mut worker = merge.worker(record).expect("worker");
        for _ in 0..depth {
            let Tick::Unit(piece) = worker.tick(|| false) else {
                panic!("record {record} ended inside its share");
            };
            assert!(merge.offer(piece).is_ok());
        }
        assert_eq!(merge.room(record), 0);
        hands.push((worker, None));
    }
    let full = live() - mark;
    assert_eq!((merge.reads(), merge.remaining()), (0, CAPS));

    // The stop arrives while each worker is inside the step that finds the
    // first hit. The store has no room for what it hands over.
    if path != Path::ConsumerOnly {
        for (worker, held) in &mut hands {
            let mut asked = 0;
            let Tick::Unit(piece) = worker.tick(|| {
                asked += 1;
                asked >= 2
            }) else {
                panic!("a stopped worker handed nothing over");
            };
            assert!(asked >= 2, "the step never asked");
            let Err((Refused::Full, piece)) = merge.offer(piece) else {
                panic!("a full share took the stop");
            };
            *held = Some(piece);
            assert!(matches!(worker.tick(|| false), Tick::Over));
        }
    }
    let after_stop = live() - mark;

    let consumer = path != Path::WorkersOnly;
    let stopped = loop {
        match merge.pull(LARGE, || consumer) {
            Ok(Pulled::Wait { record }) => {
                let piece = hands[record].1.take().expect("the stop it held");
                assert!(merge.offer(piece).is_ok());
            }
            Ok(Pulled::Step(Step::Yield | Step::Output { .. })) => (),
            Ok(Pulled::Step(other)) => panic!("the merge ended with {other:?}"),
            Err(stopped) => break stopped,
        }
    };
    let answer = Answer {
        stopped,
        reads: merge.reads(),
        remaining: merge.remaining(),
    };
    let after_answer = live() - mark;

    // The run is over. What the workers still hold is handed back.
    let mut handed_back = 0;
    for (_, held) in &mut hands {
        if let Some(piece) = held.take() {
            assert!(matches!(merge.offer(piece), Err((Refused::Closed, _))));
            handed_back += 1;
        }
    }
    let after_return = live() - mark;
    hands.clear();
    let after_drop = live() - mark;
    Row {
        store,
        full,
        after_stop,
        after_answer,
        after_return,
        after_drop,
        handed_back,
        answer,
    }
}

fn windowed<C: Chain<Output = Hit, Error = Fault>>(
    prefix: &Plan<C>,
    input: &[Result<C::Input, Fault>],
    (width, depth): (usize, usize),
    path: Path,
) -> Row {
    match width {
        1 => window::<C, 1>(prefix, input, depth, path),
        2 => window::<C, 2>(prefix, input, depth, path),
        4 => window::<C, 4>(prefix, input, depth, path),
        8 => window::<C, 8>(prefix, input, depth, path),
        other => panic!("no window of {other}"),
    }
}

fn main() {
    let query = Query::compile(".content").expect("filter");
    let regex = Regex::new(br"(?<=id=)[0-9]{4}(?=;)").expect("pattern");
    println!(
        "# filler width depth path | store full after_stop after_answer after_return after_drop \
         | serial_held serial_end | stage record reads work handed_back"
    );
    for filler in [4 << 10, 64 << 10] {
        let text = document(filler);
        let input: Vec<Record<'_>> = (0..8).map(|_| Ok(text.as_slice())).collect();
        let prefix = prefix(&query, &regex);
        let plan = host::plan(&query, &regex, LIMIT).expect("plan");
        // The share ends just before the step that finds the first hit,
        // which asks twice inside.
        let asked = polls(&prefix, &input);
        let depth = asked
            .iter()
            .position(|&count| count == 3)
            .expect("a step that asks inside");
        let inside = asked[..depth].iter().sum::<usize>() + 2;
        let mut single = None;
        for width in [1, 2, 4, 8] {
            for path in [Path::Heard, Path::WorkersOnly, Path::ConsumerOnly] {
                let row = windowed(&prefix, &input, (width, depth), path);
                // The serial run stopped at the same place: inside the hit
                // step of the first record, or before anything.
                let raised = if path == Path::WorkersOnly { inside } else { 1 };
                let units = if path == Path::WorkersOnly { depth } else { 0 };
                let (want, serial_held, serial_end) = serial(&plan, &input, units, raised);
                assert_eq!(row.answer, want, "{filler} {width} {path:?}");
                assert_eq!(row.answer.stopped.failure, Failure::Cancelled);
                assert!(
                    row.answer
                        .stopped
                        .failure
                        .is_incomplete(Fault::is_incomplete)
                );

                // A worker pushed back keeps its scratch. One stopped
                // inside its step has released it before anything is
                // dropped. The answer and the hand-back free nothing more.
                let alone = *single.get_or_insert(row.full);
                assert_eq!(row.full, width * alone, "scratch per record");
                let kept = if path == Path::ConsumerOnly {
                    row.full
                } else {
                    0
                };
                assert_eq!(row.after_stop, kept, "{filler} {width} {path:?}");
                assert_eq!(row.after_answer, kept, "{filler} {width} {path:?}");
                assert_eq!(row.after_return, kept, "{filler} {width} {path:?}");
                assert_eq!(row.after_drop, 0, "{filler} {width} {path:?}");
                assert_eq!(serial_end, 0, "the serial stop released its state");
                if path == Path::WorkersOnly {
                    assert_eq!(serial_held, alone, "one record of scratch");
                }
                println!(
                    "{filler} {width} {depth} {path:?} | {} {} {} {} {} {} | {serial_held} \
                     {serial_end} | {} {} {} {} {}",
                    row.store,
                    row.full,
                    row.after_stop,
                    row.after_answer,
                    row.after_return,
                    row.after_drop,
                    row.answer.stopped.stage,
                    row.answer.stopped.record,
                    row.answer.reads,
                    CAPS.work - row.answer.remaining.work,
                    row.handed_back,
                );
            }
        }
    }
}
