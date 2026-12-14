//! The opt-in ordered merge at its edges: what it refuses, how its storage
//! pushes back, what it releases at the end and how a worker stops.
//! [The schedule sweep](schedules.rs) compares its answers with the serial run.
use lodestone_pipeline::ordered::{Physical, Pulled, Refused, Tick, Unit};
use lodestone_pipeline::{
    Action, Chain, Error, Failure, Limits, MAX_STAGES, Operator, Plan, Stage, Step, source,
};
use std::cell::Cell;
use std::num::NonZeroUsize;

thread_local! {
    /// Outputs made by the stage and not yet dropped, on this thread.
    static LIVE: Cell<usize> = const { Cell::new(0) };
}

const FULL: NonZeroUsize = NonZeroUsize::MAX;
const CAPS: Limits = Limits {
    work: 100,
    outputs: 100,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bad;

struct Token(u8);

impl Drop for Token {
    fn drop(&mut self) {
        LIVE.set(LIVE.get() - 1);
    }
}

/// One step of charged progress, then one token per count, then done.
/// Nine fails after the first step.
struct Spread;

impl Stage<u8, Bad> for Spread {
    type Output = Token;
    type State = (bool, u8);
    const NAME: &'static str = "spread";
    const VERSION: u32 = 1;

    fn start(&self, input: u8) -> Self::State {
        (false, input)
    }

    fn step(
        &self,
        (warm, left): &mut Self::State,
        _: &mut dyn FnMut() -> bool,
    ) -> Result<Action<Token>, Bad> {
        if !*warm {
            *warm = true;
            return Ok(Action::Continue);
        }
        if *left == 9 {
            return Err(Bad);
        }
        if *left == 0 {
            return Ok(Action::Done);
        }
        *left -= 1;
        LIVE.set(LIVE.get() + 1);
        Ok(Action::Emit(Token(*left)))
    }
}

/// Passes each token on once.
struct Relay;

impl Stage<Token, Bad> for Relay {
    type Output = Token;
    type State = Option<Token>;
    const NAME: &'static str = "relay";
    const VERSION: u32 = 1;

    fn start(&self, input: Token) -> Self::State {
        Some(input)
    }

    fn step(
        &self,
        state: &mut Self::State,
        _: &mut dyn FnMut() -> bool,
    ) -> Result<Action<Token>, Bad> {
        Ok(state.take().map_or(Action::Done, Action::Emit))
    }
}

fn plan() -> Plan<impl Chain<Input = u8, Error = Bad, Output = Token>> {
    source::<u8, Bad>().then(Spread).expect("bind")
}

type Store = Vec<Option<Unit<Token, Bad>>>;

fn store(units: usize) -> Store {
    (0..units).map(|_| None).collect()
}

fn unit(tick: Tick<Token, Bad>) -> Unit<Token, Bad> {
    match tick {
        Tick::Unit(unit) => unit,
        Tick::Over => panic!("over"),
    }
}

#[test]
fn a_plan_that_cannot_be_split_is_refused_before_any_work() {
    let data = [Ok(1), Ok(2)];
    let limited = plan().limit(1).expect("bind");
    let refused = |result: Result<_, Refused>| result.err();
    assert_eq!(
        refused(
            limited
                .merge::<1>(&data, &[], &mut store(1), CAPS)
                .map(|_| ())
        ),
        Some(Refused::Limit)
    );
    let plan = plan();
    assert_eq!(
        refused(plan.merge::<2>(&data, &[], &mut store(1), CAPS).map(|_| ())),
        Some(Refused::Storage)
    );
    assert_eq!(
        refused(plan.merge::<0>(&data, &[], &mut store(4), CAPS).map(|_| ())),
        Some(Refused::Storage)
    );
    // The source, one host stage and fourteen limits fill the plan.
    let limits = [1; MAX_STAGES];
    assert_eq!(
        refused(
            plan.merge::<1>(&data, &limits[..15], &mut store(1), CAPS)
                .map(|_| ())
        ),
        Some(Refused::Stages)
    );
    assert!(
        plan.merge::<1>(&data, &limits[..14], &mut store(1), CAPS)
            .is_ok()
    );
    assert_eq!(LIVE.get(), 0, "refusals evaluated nothing");
}

/// A record has one worker. Units go only to the merge that issued it.
#[test]
fn units_of_another_plan_input_or_run_are_foreign() {
    let data = [Ok(2), Ok(1)];
    let other = [Ok(1), Ok(2)];
    let (plan, longer) = (plan(), plan().then(Relay).expect("bind"));
    let (mut here, mut there, mut wide, mut again) = (store(4), store(4), store(4), store(4));
    let mut merge = plan
        .merge::<2>(&data, &[1], &mut here, CAPS)
        .expect("merge");
    let mut elsewhere = plan
        .merge::<2>(&other, &[1], &mut there, CAPS)
        .expect("merge");
    let mut deeper = longer
        .merge::<2>(&data, &[1], &mut wide, CAPS)
        .expect("merge");
    let before = (merge.physical(), merge.reads(), merge.remaining());

    // The same plan over another slice of equal length.
    let mut stray = elsewhere.worker(0).expect("worker");
    let Err((Refused::Foreign, stray_read)) = merge.offer(unit(stray.tick(|| false))) else {
        panic!("a unit of another input was accepted");
    };
    // A plan with one more stage. Its later units name a stage this plan lacks.
    let mut extra = deeper.worker(0).expect("worker");
    for _ in 0..5 {
        let piece = unit(extra.tick(|| false));
        assert!(matches!(merge.offer(piece), Err((Refused::Foreign, _))));
    }
    assert_eq!(before, (merge.physical(), merge.reads(), merge.remaining()));
    assert_eq!(merge.passed(), [0, 0, 0]);
    assert!(matches!(
        merge.pull(FULL, || false),
        Ok(Pulled::Wait { record: 0 })
    ));

    // The unit is still good where it was made.
    assert!(elsewhere.offer(stray_read).is_ok());

    // One worker for each record. A second is refused before it exists.
    let mut first = merge.worker(0).expect("worker");
    assert_eq!(merge.worker(0).err(), Some(Refused::Issued));
    assert_eq!(merge.worker(2).err(), Some(Refused::Outside));
    let kept = unit(first.tick(|| false));

    // The merge ends. A fresh one over the same plan and input is another run.
    merge.cancel();
    assert_eq!(merge.worker(1).err(), Some(Refused::Closed));
    let mut fresh = plan
        .merge::<2>(&data, &[1], &mut again, CAPS)
        .expect("merge");
    let Err((Refused::Foreign, kept)) = fresh.offer(kept) else {
        panic!("a unit outlived its run");
    };
    assert!(matches!(merge.offer(kept), Err((Refused::Closed, _))));
    assert_eq!(fresh.physical(), Physical::default());
    assert_eq!(LIVE.get(), 0);
}

/// The consumer stays away. Workers fill the window and are pushed back.
/// A stop then charges nothing and empties the store.
#[test]
fn a_blocked_consumer_fills_the_window_and_a_stop_empties_it() {
    let data = [Ok(2), Ok(2), Ok(1)];
    let plan = plan();
    let mut storage = store(4);
    let mut merge = plan
        .merge::<2>(&data, &[], &mut storage, CAPS)
        .expect("merge");
    let mut parked = Vec::new();
    for record in 0..2 {
        let mut worker = merge.worker(record).expect("worker");
        let held = loop {
            match merge.offer(unit(worker.tick(|| false))) {
                Ok(()) => (),
                Err((Refused::Full, held)) => break held,
                Err((why, _)) => panic!("record {record}: {why:?}"),
            }
        };
        // Still full, however often the host asks.
        let Err((Refused::Full, held)) = merge.offer(held) else {
            panic!("a full share took another unit");
        };
        parked.push(held);
    }
    // The window is two records wide. The third has no worker yet.
    assert_eq!(merge.worker(2).err(), Some(Refused::Outside));
    assert_eq!((merge.room(0), merge.room(1), merge.wanted()), (0, 0, 0..2));
    let full = Physical {
        units: 4,
        opened: 2,
        waiting: 4,
        unused: 0,
    };
    assert_eq!(merge.physical(), full);
    assert_eq!((merge.reads(), merge.remaining()), (0, CAPS));
    // Each worker holds the first token it could not hand over.
    assert_eq!(LIVE.get(), 2);

    let stopped = Error {
        stage: 0,
        record: 0,
        ordinal: 0,
        failure: Failure::Cancelled,
    };
    assert_eq!(merge.pull(FULL, || true).err(), Some(stopped));
    assert_eq!((merge.reads(), merge.remaining()), (0, CAPS));
    let emptied = Physical { unused: 4, ..full };
    assert_eq!((merge.physical(), merge.wanted()), (emptied, 0..0));
    for held in parked {
        assert!(matches!(merge.offer(held), Err((Refused::Closed, _))));
    }
    assert_eq!(LIVE.get(), 0);
}

/// Nothing replaces a lost worker. The host ends the run instead.
#[test]
fn a_lost_worker_ends_the_run_by_explicit_cancellation() {
    let data = [Ok(2), Ok(1)];
    let plan = plan();
    let mut storage = store(8);
    let mut merge = plan
        .merge::<2>(&data, &[], &mut storage, CAPS)
        .expect("merge");
    let mut second = merge.worker(1).expect("worker");
    while let Tick::Unit(piece) = second.tick(|| false) {
        assert!(merge.offer(piece).is_ok());
    }
    let mut first = merge.worker(0).expect("worker");
    assert!(merge.offer(unit(first.tick(|| false))).is_ok());
    drop(first);
    for _ in 0..2 {
        assert!(matches!(
            merge.pull(FULL, || false),
            Ok(Pulled::Wait { record: 0 })
        ));
        assert_eq!(merge.worker(0).err(), Some(Refused::Issued));
    }
    let paid = (merge.reads(), merge.remaining());
    assert_eq!(paid, (1, Limits { work: 99, ..CAPS }));
    merge.cancel();
    // The first read was charged. The second record's read, warm step,
    // token and completion were not.
    let ended = Physical {
        units: 5,
        opened: 2,
        waiting: 5,
        unused: 4,
    };
    assert_eq!((merge.physical(), merge.wanted()), (ended, 0..0));
    assert!(matches!(
        merge.pull(FULL, || panic!("polled after the end")),
        Ok(Pulled::Step(Step::Closed))
    ));
    assert_eq!(paid, (merge.reads(), merge.remaining()));
    assert_eq!(LIVE.get(), 0);
}

#[test]
fn storage_pushes_back_and_the_end_releases_what_waited() {
    let data = [Ok(2), Ok(2), Ok(1)];
    let plan = plan();
    let mut storage = store(4);
    let mut merge = plan
        .merge::<2>(&data, &[2], &mut storage, CAPS)
        .expect("merge");
    assert_eq!((merge.wanted(), merge.room(0), merge.room(2)), (0..2, 2, 0));
    // Beyond the window no worker exists yet.
    assert_eq!(merge.worker(2).err(), Some(Refused::Outside));

    // Out of order, then in order, then one more than the record's share.
    let mut second = merge.worker(1).expect("worker");
    let read = unit(second.tick(|| false));
    let warm = unit(second.tick(|| false));
    let Err((Refused::Order, warm)) = merge.offer(warm) else {
        panic!("a unit overtook its predecessor");
    };
    assert!(merge.offer(read).is_ok());
    assert!(merge.offer(warm).is_ok());
    let Err((Refused::Full, held)) = merge.offer(unit(second.tick(|| false))) else {
        panic!("a third unit fitted a share of two");
    };
    assert_eq!((merge.room(1), merge.room(0), LIVE.get()), (0, 2, 1));
    let waiting = Physical {
        units: 2,
        opened: 1,
        waiting: 2,
        unused: 0,
    };
    assert_eq!(merge.physical(), waiting);

    // The first record has offered nothing. The answer has paid nothing.
    assert!(matches!(
        merge.pull(FULL, || false),
        Ok(Pulled::Wait { record: 0 })
    ));
    assert_eq!((merge.reads(), merge.remaining()), (0, CAPS));

    let mut first = merge.worker(0).expect("worker");
    assert!(merge.offer(unit(first.tick(|| false))).is_ok());
    assert!(matches!(
        merge.pull(FULL, || false),
        Ok(Pulled::Wait { record: 0 })
    ));
    assert_eq!((merge.reads(), merge.remaining().work), (1, 99));
    assert!(merge.offer(unit(first.tick(|| false))).is_ok());
    assert!(merge.offer(unit(first.tick(|| false))).is_ok());
    let Ok(Pulled::Step(Step::Output {
        record: 0,
        ordinal: 0,
        value: one,
    })) = merge.pull(FULL, || false)
    else {
        panic!("no first output");
    };
    assert!(merge.offer(unit(first.tick(|| false))).is_ok());
    let Ok(Pulled::Step(Step::Output {
        record: 0,
        ordinal: 1,
        value: two,
    })) = merge.pull(FULL, || false)
    else {
        panic!("no second output");
    };
    assert_eq!((one.0, two.0, merge.passed()), (1, 0, &[1, 2, 2][..]));

    // The limit ends the merge. Units that waited are discarded and counted.
    assert!(matches!(
        merge.pull(FULL, || false),
        Ok(Pulled::Step(Step::Limit(2)))
    ));
    let ended = Physical {
        units: 6,
        opened: 2,
        waiting: 4,
        unused: 2,
    };
    assert_eq!(merge.physical(), ended);
    let spent = Limits {
        work: 96,
        outputs: 98,
    };
    assert_eq!((merge.reads(), merge.remaining()), (1, spent));
    assert_eq!((merge.wanted(), merge.room(0), merge.room(1)), (0..0, 0, 0));
    let Err((Refused::Closed, held)) = merge.offer(held) else {
        panic!("a unit was accepted after the end");
    };
    assert!(matches!(
        merge.pull(FULL, || panic!("polled after the end")),
        Ok(Pulled::Step(Step::Closed))
    ));
    assert!(storage.iter().all(Option::is_none));
    // Two published tokens and the refused unit's token are the caller's.
    assert_eq!(LIVE.get(), 3);
    drop((one, two, held));
    assert_eq!(LIVE.get(), 0);
}

#[test]
fn a_failure_ends_its_record_and_waits_its_turn() {
    let data = [Ok(1), Ok(9)];
    let plan = plan();
    let mut storage = store(8);
    let mut merge = plan
        .merge::<2>(&data, &[], &mut storage, CAPS)
        .expect("merge");
    // The later record fails before the earlier one has offered anything.
    let mut failing = merge.worker(1).expect("worker");
    for _ in 0..3 {
        assert_eq!(merge.room(1), 4 - merge.physical().units);
        assert!(merge.offer(unit(failing.tick(|| false))).is_ok());
    }
    assert!(matches!(failing.tick(|| false), Tick::Over));
    assert_eq!(
        (merge.room(1), merge.room(0)),
        (0, 4),
        "a failed record wants nothing"
    );
    assert!(matches!(
        merge.pull(FULL, || false),
        Ok(Pulled::Wait { record: 0 })
    ));
    let mut first = merge.worker(0).expect("worker");
    while let Tick::Unit(unit) = first.tick(|| false) {
        assert!(merge.offer(unit).is_ok());
    }
    assert!(matches!(
        merge.pull(FULL, || false),
        Ok(Pulled::Step(Step::Output {
            record: 0,
            ordinal: 0,
            ..
        }))
    ));
    let failed = Error {
        stage: 1,
        record: 1,
        ordinal: 0,
        failure: Failure::Host(Bad),
    };
    assert_eq!(merge.pull(FULL, || false).err(), Some(failed));
    // Read, warm, token, done. Then read, warm, failure. All were charged.
    assert_eq!((merge.reads(), merge.remaining().work), (2, 93));
    assert_eq!((merge.physical().units, merge.physical().unused), (7, 0));
    assert_eq!(LIVE.get(), 0);
}

#[test]
fn a_source_alone_commits_its_values_errors_and_explanation() {
    let data = [Ok(4), Err(Bad), Ok(6)];
    let plan = source::<u8, Bad>();
    let mut storage = (0..3).map(|_| None).collect::<Vec<_>>();
    let mut merge = plan
        .merge::<3>(&data, &[5, 2], &mut storage, CAPS)
        .expect("merge");
    let mut ops = Vec::new();
    merge.explain(|op| ops.push(op));
    assert_eq!(
        ops,
        [Operator::Source, Operator::Limit(5), Operator::Limit(2)]
    );
    // Latest first. Each record is one read and an end marker.
    for record in (0..3).rev() {
        let mut worker = merge.worker(record).expect("worker");
        while let Tick::Unit(unit) = worker.tick(|| false) {
            assert!(merge.offer(unit).is_ok());
        }
    }
    assert_eq!(
        merge.pull(FULL, || false),
        Ok(Pulled::Step(Step::Output {
            record: 0,
            ordinal: 0,
            value: 4
        }))
    );
    let broken = Error {
        stage: 0,
        record: 1,
        ordinal: 0,
        failure: Failure::Source(Bad),
    };
    assert_eq!(merge.pull(FULL, || false), Err(broken));
    assert_eq!((merge.reads(), merge.passed()), (2, &[1, 1, 1][..]));
    let seen = merge.physical();
    assert_eq!((seen.units, seen.opened, seen.unused), (3, 3, 1));
}

#[test]
fn a_resumed_pull_keeps_the_grant_it_was_given() {
    let data = [Ok(2)];
    let plan = plan();
    let mut storage = store(8);
    let mut merge = plan
        .merge::<1>(&data, &[], &mut storage, CAPS)
        .expect("merge");
    let two = NonZeroUsize::new(2).expect("positive");
    assert!(matches!(
        merge.pull(two, || false),
        Ok(Pulled::Wait { record: 0 })
    ));
    let mut worker = merge.worker(0).expect("worker");
    let mut pieces = 0;
    loop {
        match worker.tick(|| false) {
            Tick::Unit(unit) => assert!(merge.offer(unit).is_ok()),
            Tick::Over => break,
        }
        pieces += 1;
    }
    // The read, the warm step, two tokens, the completion and the end marker.
    assert_eq!((pieces, merge.physical().units), (6, 5));
    // A fresh grant of everything would reach the first token.
    assert!(matches!(
        merge.pull(FULL, || false),
        Ok(Pulled::Step(Step::Yield))
    ));
    assert_eq!(merge.remaining().work, 98);
    assert!(matches!(
        merge.pull(two, || false),
        Ok(Pulled::Step(Step::Output { ordinal: 0, .. }))
    ));
    assert!(matches!(
        merge.pull(two, || false),
        Ok(Pulled::Step(Step::Output { ordinal: 1, .. }))
    ));
    assert!(matches!(
        merge.pull(two, || false),
        Ok(Pulled::Step(Step::End))
    ));
    assert_eq!((merge.remaining().work, merge.physical().unused), (95, 0));
    assert_eq!(LIVE.get(), 0);
}

/// Asks twice inside every step whether to stop. Emits one token, then is
/// done. Like the example's matcher, a stopped step publishes nothing.
struct Asks;

impl Stage<u8, Bad> for Asks {
    type Output = Token;
    type State = bool;
    const NAME: &'static str = "asks";
    const VERSION: u32 = 1;

    fn start(&self, _: u8) -> bool {
        false
    }

    fn step(&self, spent: &mut bool, stop: &mut dyn FnMut() -> bool) -> Result<Action<Token>, Bad> {
        if stop() || stop() || *spent {
            return Ok(Action::Done);
        }
        *spent = true;
        LIVE.set(LIVE.get() + 1);
        Ok(Action::Emit(Token(0)))
    }
}

fn asking() -> Plan<impl Chain<Input = u8, Error = Bad, Output = Token>> {
    source::<u8, Bad>().then(Asks).expect("bind")
}

/// What the serial run reports when the stop is raised at one poll,
/// counted from one across the whole run. Also the polls it made.
fn serial<C: Chain<Input = u8, Error = Bad, Output = Token>>(
    plan: &Plan<C>,
    data: &[Result<u8, Bad>],
    caps: Limits,
    raised: usize,
) -> (Option<Error<Bad>>, usize, Limits, usize) {
    let mut run = plan.run(data, caps);
    let mut asked = 0;
    let failure = loop {
        let pulled = run.pull(FULL, || {
            asked += 1;
            asked >= raised
        });
        match pulled {
            Ok(Step::Output { .. } | Step::Yield) => (),
            Ok(_) => break None,
            Err(failure) => break Some(failure),
        }
    };
    (failure, run.reads(), run.remaining(), asked)
}

/// A worker is asked before each unit and inside its step, never about
/// publication. Only the merge publishes.
#[test]
fn a_worker_is_not_asked_about_publication() {
    let data = [Ok(1)];
    let plan = asking();
    let mut storage = store(4);
    let mut merge = plan
        .merge::<1>(&data, &[], &mut storage, CAPS)
        .expect("merge");
    let mut worker = merge.worker(0).expect("worker");
    let mut asked = Vec::new();
    loop {
        let mut polls = 0;
        // A request raised at a fourth poll of one tick is never heard.
        let Tick::Unit(piece) = worker.tick(|| {
            polls += 1;
            polls >= 4
        }) else {
            break;
        };
        asked.push(polls);
        assert!(merge.offer(piece).is_ok());
    }
    // The read. The step that emits: once before and twice inside. The
    // step that finishes. The end marker.
    assert_eq!(asked, [1, 3, 3, 0]);
    assert!(matches!(
        merge.pull(FULL, || false),
        Ok(Pulled::Step(Step::Output { .. }))
    ));
    assert!(matches!(
        merge.pull(FULL, || false),
        Ok(Pulled::Step(Step::End))
    ));
    // The serial run asks once more, as it publishes the value.
    let (failure, reads, remaining, polls) = serial(&plan, &data, CAPS, usize::MAX);
    assert_eq!((failure, polls), (None, 8));
    assert_eq!((reads, remaining), (merge.reads(), merge.remaining()));
    assert_eq!(LIVE.get(), 0);
}

/// One run of one record whose worker is asked to stop at `poll` of
/// `tick`. Returns what the consumer is told and the accounts.
fn stopped_worker(
    caps: Limits,
    (tick, poll): (usize, usize),
    consumer_stops: bool,
) -> (Option<Error<Bad>>, usize, Limits, Physical) {
    let data = [Ok(1)];
    let plan = asking();
    let mut storage = store(4);
    let mut merge = plan
        .merge::<1>(&data, &[], &mut storage, caps)
        .expect("merge");
    let mut worker = merge.worker(0).expect("worker");
    for at in 0.. {
        let mut polls = 0;
        let Tick::Unit(piece) = worker.tick(|| {
            polls += 1;
            at == tick && polls >= poll
        }) else {
            break;
        };
        assert!(merge.offer(piece).is_ok());
    }
    assert_eq!(merge.room(0), 0, "a stopped record wants nothing");
    let failure = loop {
        match merge.pull(FULL, || consumer_stops) {
            Ok(Pulled::Step(Step::Output { .. } | Step::Yield)) => (),
            Ok(Pulled::Step(_)) => break None,
            Ok(Pulled::Wait { record }) => panic!("record {record} starved"),
            Err(failure) => break Some(failure),
        }
    };
    (failure, merge.reads(), merge.remaining(), merge.physical())
}

/// A worker's stop is reported where the serial run reports a stop raised
/// at the same poll, with the same charge.
#[test]
fn a_stopped_worker_reports_the_serial_stop_at_its_place() {
    let data = [Ok(1)];
    let plan = asking();
    let at = |stage| Error {
        stage,
        record: 0,
        ordinal: 0,
        failure: Failure::Cancelled,
    };
    // (worker tick, poll of that tick), the serial poll, then the answer:
    // stage, reads and work charged, and units the workers made.
    for (place, raised, stage, reads, work, units) in [
        // Before the read. Nothing is paid.
        ((0, 1), 1, 0, 0, 0, 0),
        // Before the first step. The read is paid.
        ((1, 1), 2, 1, 1, 1, 1),
        // Inside the first step, at either question. The step is paid.
        ((1, 2), 3, 1, 1, 2, 2),
        ((1, 3), 4, 1, 1, 2, 2),
    ] {
        let (failure, read, remaining, physical) = stopped_worker(CAPS, place, false);
        let spent = Limits {
            work: CAPS.work - work,
            ..CAPS
        };
        assert_eq!((failure, read, remaining), (Some(at(stage)), reads, spent));
        assert_eq!((physical.units, physical.unused), (units, 0), "{place:?}");
        let (same, read, remaining, _) = serial(&plan, &data, CAPS, raised);
        assert_eq!(
            (same, read, remaining),
            (failure, reads, spent),
            "{place:?}"
        );
    }
    // After the value, before the second step: the ordinal has moved on.
    // The serial run is asked about publication in between, at its fifth poll.
    let (failure, read, remaining, _) = stopped_worker(CAPS, (2, 1), false);
    let later = Error {
        ordinal: 1,
        ..at(1)
    };
    assert_eq!((failure, read, remaining.work), (Some(later), 1, 98));
    let (same, _, left, _) = serial(&plan, &data, CAPS, 6);
    assert_eq!((same, left), (failure, remaining));
    assert_eq!(LIVE.get(), 0);
}

/// The consumer's own request and the work cap keep their places ahead of
/// a worker's stop.
#[test]
fn a_stopped_worker_does_not_reorder_the_stop_or_the_cap() {
    let data = [Ok(1)];
    let plan = asking();
    let at = |stage, failure| Error {
        stage,
        record: 0,
        ordinal: 0,
        failure,
    };
    // The worker was stopped inside its first step. The consumer asks first
    // and has paid nothing. The step the worker began is discarded.
    let (failure, reads, remaining, physical) = stopped_worker(CAPS, (1, 2), true);
    assert_eq!(failure, Some(at(0, Failure::Cancelled)));
    assert_eq!((reads, remaining), (0, CAPS));
    assert_eq!((physical.units, physical.unused), (2, 2));
    let (same, read, left, _) = serial(&plan, &data, CAPS, 1);
    assert_eq!((same, read, left), (failure, reads, remaining));

    // Work for the read only. The cap is reached where the serial run
    // reaches it, before the step the worker had already begun.
    let tight = Limits { work: 1, ..CAPS };
    let (failure, reads, remaining, physical) = stopped_worker(tight, (1, 2), false);
    assert_eq!(failure, Some(at(1, Failure::Work)));
    assert_eq!((reads, remaining.work, physical.unused), (1, 0, 1));
    let (same, read, left, _) = serial(&plan, &data, tight, 3);
    assert_eq!((same, read, left), (failure, reads, remaining));

    // Stopped before the step with no work left: the stop is asked first.
    let (failure, _, remaining, _) = stopped_worker(tight, (1, 1), false);
    assert_eq!(failure, Some(at(1, Failure::Cancelled)));
    let (same, _, left, _) = serial(&plan, &data, tight, 2);
    assert_eq!((same, left), (failure, remaining));
    assert_eq!(LIVE.get(), 0);
}

/// A stop is a place in the grant sequence too. A pull whose grant is
/// spent yields first, as the serial run does before it asks.
#[test]
fn a_stopped_worker_is_reported_only_within_a_grant() {
    let data = [Ok(1)];
    let plan = asking();
    let mut storage = store(4);
    let mut merge = plan
        .merge::<1>(&data, &[], &mut storage, CAPS)
        .expect("merge");
    let mut worker = merge.worker(0).expect("worker");
    assert!(merge.offer(unit(worker.tick(|| false))).is_ok());
    // Stopped before the first step: a marker, not work.
    assert!(merge.offer(unit(worker.tick(|| true))).is_ok());
    let one = NonZeroUsize::MIN;
    // The grant pays for the read and is spent.
    assert!(matches!(
        merge.pull(one, || false),
        Ok(Pulled::Step(Step::Yield))
    ));
    assert_eq!((merge.reads(), merge.remaining().work), (1, 99));
    let stopped = Error {
        stage: 1,
        record: 0,
        ordinal: 0,
        failure: Failure::Cancelled,
    };
    assert_eq!(merge.pull(one, || false).err(), Some(stopped));
    assert_eq!((merge.reads(), merge.remaining().work), (1, 99));

    // The serial run at the same grant, stopped at its second poll.
    let mut run = plan.run(&data, CAPS);
    let mut asked = 0;
    let mut ask = || {
        asked += 1;
        asked >= 2
    };
    assert!(matches!(run.pull(one, &mut ask), Ok(Step::Yield)));
    assert_eq!(run.pull(one, &mut ask).err(), Some(stopped));
    assert_eq!((run.reads(), run.remaining()), (1, merge.remaining()));
    assert_eq!(LIVE.get(), 0);
}

/// A later record stopped first is reported only when its turn comes.
#[test]
fn a_stop_in_a_later_record_waits_its_turn() {
    let data = [Ok(1), Ok(1)];
    let plan = asking();
    let mut storage = store(8);
    let mut merge = plan
        .merge::<2>(&data, &[], &mut storage, CAPS)
        .expect("merge");
    let mut second = merge.worker(1).expect("worker");
    assert!(merge.offer(unit(second.tick(|| true))).is_ok());
    assert!(matches!(second.tick(|| false), Tick::Over));
    // A stop before the read is a marker. It is not work.
    assert_eq!((merge.physical().units, merge.room(1)), (0, 0));
    assert!(matches!(
        merge.pull(FULL, || false),
        Ok(Pulled::Wait { record: 0 })
    ));
    let mut first = merge.worker(0).expect("worker");
    while let Tick::Unit(piece) = first.tick(|| false) {
        assert!(merge.offer(piece).is_ok());
    }
    assert!(matches!(
        merge.pull(FULL, || false),
        Ok(Pulled::Step(Step::Output { record: 0, .. }))
    ));
    let stopped = Error {
        stage: 0,
        record: 1,
        ordinal: 0,
        failure: Failure::Cancelled,
    };
    assert_eq!(merge.pull(FULL, || false).err(), Some(stopped));
    assert_eq!((merge.reads(), merge.remaining().work), (1, 97));
    // The first record asked eight times. The ninth poll precedes the read.
    let (same, reads, remaining, _) = serial(&plan, &data, CAPS, 9);
    assert_eq!(
        (same, reads, remaining),
        (Some(stopped), 1, merge.remaining())
    );
    assert_eq!(merge.worker(1).err(), Some(Refused::Closed));
    assert_eq!(LIVE.get(), 0);
}
