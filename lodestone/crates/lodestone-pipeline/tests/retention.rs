//! Once a limit has passed its last permitted item, no later pull can
//! reach the stages before it. Their state must not outlive that item.

use lodestone_pipeline::{Action, Error, Failure, Limits, Stage, Step, source};
use std::{cell::Cell, convert::Infallible, num::NonZeroUsize};

const GRANT: NonZeroUsize = NonZeroUsize::MAX;
const LIMITS: Limits = Limits {
    work: 64,
    outputs: 64,
};
const INPUT: [Result<u8, Infallible>; 2] = [Ok(1), Ok(2)];

/// Emits its input once. The state stays pending until a later step
/// reports the end, and counts itself as live until it is dropped.
struct Holder<'a>(&'a Cell<usize>);

struct Held<'a> {
    live: &'a Cell<usize>,
    item: Option<u8>,
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.live.set(self.live.get() - 1);
    }
}

impl<'a> Stage<u8, Infallible> for Holder<'a> {
    type Output = u8;
    type State = Held<'a>;

    const NAME: &'static str = "holder";
    const VERSION: u32 = 1;

    fn start(&self, input: u8) -> Held<'a> {
        self.0.set(self.0.get() + 1);
        Held {
            live: self.0,
            item: Some(input),
        }
    }

    fn step(
        &self,
        state: &mut Held<'a>,
        _: &mut dyn FnMut() -> bool,
    ) -> Result<Action<u8>, Infallible> {
        Ok(state.item.take().map_or(Action::Done, Action::Emit))
    }
}

/// Two outputs for each input, so one upstream item spans several pulls.
struct Twice;

impl Stage<u8, Infallible> for Twice {
    type Output = u8;
    type State = (u8, u8);

    const NAME: &'static str = "twice";
    const VERSION: u32 = 1;

    fn start(&self, input: u8) -> (u8, u8) {
        (input, 2)
    }

    fn step(
        &self,
        state: &mut (u8, u8),
        _: &mut dyn FnMut() -> bool,
    ) -> Result<Action<u8>, Infallible> {
        if state.1 == 0 {
            return Ok(Action::Done);
        }
        state.1 -= 1;
        Ok(Action::Emit(state.0))
    }
}

const fn output(ordinal: usize) -> Step<u8> {
    Step::Output {
        record: 0,
        ordinal,
        value: 1,
    }
}

#[test]
fn a_limit_at_the_sink_releases_upstream_with_its_last_item() {
    let live = Cell::new(0);
    let plan = source().then(Holder(&live)).expect("stage");
    let plan = plan.limit(1).expect("limit");
    let mut run = plan.run(&INPUT, LIMITS);
    assert_eq!(run.pull(GRANT, || false), Ok(output(0)));
    assert_eq!(live.get(), 0, "held until the consumer pulls again");
    assert_eq!(run.pull(GRANT, || false), Ok(Step::Limit(2)));
    assert_eq!(run.reads(), 1);
}

#[test]
fn a_limit_before_fan_out_releases_upstream_while_downstream_continues() {
    let live = Cell::new(0);
    let plan = source().then(Holder(&live)).expect("stage");
    let plan = plan.limit(1).expect("limit").then(Twice).expect("fan-out");
    let mut run = plan.run(&INPUT, LIMITS);
    assert_eq!(run.pull(GRANT, || false), Ok(output(0)));
    assert_eq!(live.get(), 0, "held across the downstream outputs");
    assert_eq!(run.pull(GRANT, || false), Ok(output(1)));
    assert_eq!(run.pull(GRANT, || false), Ok(Step::Limit(2)));
    assert_eq!(run.reads(), 1);
}

// The witness is alive while its stage can still be stepped. Abandoning
// the run releases it without another pull.
#[test]
fn abandoning_a_run_after_one_output_releases_pending_state() {
    let live = Cell::new(0);
    let plan = source().then(Holder(&live)).expect("stage");
    let plan = plan.then(Twice).expect("fan-out");
    let mut run = plan.run(&INPUT, LIMITS);
    assert_eq!(run.pull(GRANT, || false), Ok(output(0)));
    assert_eq!(live.get(), 1, "no limit: the stage may be stepped again");
    drop(run);
    assert_eq!(live.get(), 0);
}

// A limit between two retaining stages releases its upstream side with
// the last permitted item, before the downstream stage has stepped. A
// cancellation found with no work left then releases the downstream side.
#[test]
fn a_crossing_limit_releases_each_side_independently() {
    let (a, b) = (Cell::new(0), Cell::new(0));
    let plan = source().then(Holder(&a)).expect("stage");
    let plan = plan
        .limit(1)
        .expect("limit")
        .then(Holder(&b))
        .expect("stage");
    let mut run = plan.run(
        &INPUT,
        Limits {
            work: 2,
            outputs: 1,
        },
    );
    let two = NonZeroUsize::new(2).expect("positive");
    assert_eq!(run.pull(two, || false), Ok(Step::Yield));
    assert_eq!((a.get(), b.get()), (0, 1), "upstream held past its limit");
    assert_eq!(run.reads(), 1);
    assert_eq!(run.passed(), [1, 1, 1, 0]);
    assert_eq!(
        run.remaining(),
        Limits {
            work: 0,
            outputs: 1
        }
    );
    let stop = Error {
        stage: 3,
        record: 0,
        ordinal: 0,
        failure: Failure::Cancelled,
    };
    assert_eq!(run.pull(NonZeroUsize::MIN, || true), Err(stop));
    assert_eq!((a.get(), b.get()), (0, 0), "state survived cancellation");
    let later = run.pull(GRANT, || panic!("polled after cancellation"));
    assert_eq!(later, Ok(Step::Closed));
}
