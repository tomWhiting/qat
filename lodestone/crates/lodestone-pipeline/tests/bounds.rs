//! Scheduling can split a run but must never replenish its safety budget.
use lodestone_pipeline::{
    Action, BindError, Error, Failure, Limits, Operator, Stage, Step, source,
};
use std::num::NonZeroUsize;

const ONE: NonZeroUsize = NonZeroUsize::MIN;
const FULL: NonZeroUsize = NonZeroUsize::MAX;

struct CountDown;
impl Stage<u8, ()> for CountDown {
    type State = u8;
    type Output = u8;
    const NAME: &'static str = "countdown";
    const VERSION: u32 = 1;

    fn start(&self, input: u8) -> u8 {
        input
    }

    fn step(&self, left: &mut u8, stop: &mut dyn FnMut() -> bool) -> Result<Action<u8>, ()> {
        // Even an extension ignoring a positive check cannot emit after it.
        let _ = stop();
        let _ = stop();
        Ok(left.checked_sub(1).map_or(Action::Done, |n| {
            *left = n;
            if n == 0 {
                Action::Emit(0)
            } else {
                Action::Continue
            }
        }))
    }
}

#[test]
fn one_grant_can_stop_before_a_stage_or_midway_through_it() {
    let plan = source()
        .then(CountDown)
        .expect("named")
        .limit(2)
        .expect("fits");
    let mut ops = Vec::new();
    plan.explain(|op| ops.push(op));
    assert_eq!(
        ops,
        [
            Operator::Source,
            Operator::Host {
                name: "countdown",
                version: 1
            },
            Operator::Limit(2)
        ]
    );
    let mut run = plan.run(
        &[Ok(2)],
        Limits {
            work: 4,
            outputs: 1,
        },
    );
    for left in [3, 2] {
        assert_eq!(run.pull(ONE, || false), Ok(Step::Yield));
        assert_eq!(run.remaining().work, left);
        assert_eq!(run.passed(), [1, 0, 0]);
    }
    assert_eq!(
        run.pull(ONE, || false),
        Ok(Step::Output {
            record: 0,
            ordinal: 0,
            value: 0
        })
    );
    assert_eq!(run.passed(), [1, 1, 1]);
    assert_eq!(run.pull(ONE, || false), Ok(Step::End));
    assert_eq!(
        run.remaining(),
        Limits {
            work: 0,
            outputs: 0
        }
    );
    assert_eq!(run.pull(FULL, || panic!()), Ok(Step::Closed));
}

#[test]
fn incomplete_attempts_keep_the_charge_and_close() {
    let plan = source().then(CountDown).expect("named");
    for (work, outputs, cancel_at, expected, spent) in [
        (2, 1, 0, Failure::Work, 2),
        (4, 0, 0, Failure::Outputs, 3),
        (4, 1, 1, Failure::Cancelled, 0), // source
        (4, 1, 6, Failure::Cancelled, 3), // first check within the emitting step
        (4, 1, 8, Failure::Cancelled, 3), // immediately before publication
    ] {
        let mut run = plan.run(&[Ok(2), Ok(1)], Limits { work, outputs });
        let mut calls = 0;
        let error = run
            .pull(FULL, || {
                calls += 1;
                calls == cancel_at
            })
            .expect_err("must stop");
        assert_eq!(
            error,
            Error {
                stage: usize::from(spent != 0),
                record: 0,
                ordinal: 0,
                failure: expected
            }
        );
        assert!(error.failure.is_incomplete(|()| panic!()));
        assert_eq!(
            run.remaining(),
            Limits {
                work: work - spent,
                outputs
            }
        );
        assert_eq!(run.reads(), usize::from(spent != 0));
        if cancel_at != 0 {
            assert_eq!(calls, cancel_at);
        }
        assert_eq!(run.pull(ONE, || panic!()), Ok(Step::Closed));
    }
    let mut short = plan.run(
        &[Ok(2)],
        Limits {
            work: 3,
            outputs: 1,
        },
    );
    assert!(matches!(
        short.pull(FULL, || false),
        Ok(Step::Output { .. })
    ));
    assert_eq!(
        short
            .pull(FULL, || false)
            .expect_err("done costs one")
            .failure,
        Failure::Work
    );
}

#[test]
fn zero_limit_and_stage_capacity_precede_demand() {
    macro_rules! five {
        ($plan:expr) => {
            $plan.limit(0)?.limit(1)?.limit(2)?.limit(3)?.limit(4)?
        };
    }
    fn check() -> Result<(), BindError> {
        let plan = five!(five!(five!(source::<u8, ()>())));
        let mut run = plan.run(
            &[Err(())],
            Limits {
                work: 0,
                outputs: 0,
            },
        );
        assert_eq!(run.pull(ONE, || panic!()), Ok(Step::Limit(11)));
        assert_eq!(run.reads(), 0);
        assert_eq!(run.pull(ONE, || panic!()), Ok(Step::Closed));
        assert!(matches!(
            plan.then(CountDown),
            Err(BindError::TooManyStages)
        ));
        Ok(())
    }
    check().expect("source and 15 limits fit");
}
