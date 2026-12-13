//! Differential check of the typed pull pipeline against the iterator
//! reference in `research/ordered_pull.rs`. Compare outputs, first failure,
//! reads, logical counts and work at grants 1, 2 and 64 and several demands.
//! No cancellation, safety caps or timing.
#[path = "../../../../research/ordered_pull.rs"]
mod reference;

use lodestone_pipeline::{
    Action, Chain, Error, Failure, Limits, Operator, Plan, Stage, Step, source,
};
use reference::{BROKEN, Emit, Input, Outcome, RECORDS, Row, Trace, expected};
use std::num::NonZeroUsize;

type Steps = &'static [Emit];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    Broken,
    Fail,
}

/// Drains one record's emissions, one bounded step per call.
struct Generate;

impl Stage<Steps, Fault> for Generate {
    type Output = u32;
    type State = std::slice::Iter<'static, Emit>;
    const NAME: &'static str = "generate";
    const VERSION: u32 = 1;

    fn start(&self, input: Steps) -> Self::State {
        input.iter()
    }

    fn step(
        &self,
        state: &mut Self::State,
        _: &mut dyn FnMut() -> bool,
    ) -> Result<Action<u32>, Fault> {
        match state.next() {
            None => Ok(Action::Done),
            Some(&Emit::Value(value)) => Ok(Action::Emit(value)),
            Some(Emit::Fail) => Err(Fault::Fail),
        }
    }
}

fn plan() -> Plan<impl Chain<Input = Steps, Error = Fault, Output = u32>> {
    source::<Steps, Fault>().then(Generate).expect("bind")
}

/// Expected logical charge from the reference: one unit per source read and
/// per host step, including the step that finishes or fails a record. A
/// record left open by a limit or the consumer costs nothing further.
fn work(trace: &Trace, inputs: &[Input]) -> usize {
    let finished = matches!(trace.outcome, Outcome::Exhausted | Outcome::Failed { .. });
    let steps = trace.pulled.iter().map(|&record| {
        if matches!(inputs[record], Input::Broken) {
            return 0;
        }
        let rows = trace.rows.iter().filter(|row| row.record == record).count();
        rows + usize::from(finished || trace.pulled.last() != Some(&record))
    });
    trace.pulled.len() + steps.sum::<usize>()
}

/// A consumer pulling at most `demand` outputs. Returns the trace and work.
fn observe<C>(
    plan: &Plan<C>,
    data: &[Result<Steps, Fault>],
    grant: usize,
    demand: usize,
    context: &str,
) -> (Trace, usize)
where
    C: Chain<Input = Steps, Error = Fault, Output = u32>,
{
    let limits = Limits {
        work: 64,
        outputs: usize::MAX,
    };
    let mut run = plan.run(data, limits);
    let positive = NonZeroUsize::new(grant).expect("positive grant");
    let mut rows = Vec::new();
    let outcome = loop {
        if rows.len() == demand {
            break Outcome::Stopped;
        }
        let before = run.remaining().work;
        let step = run.pull(positive, || false);
        let used = before - run.remaining().work;
        assert!(used <= grant, "{context}: {used} units from one grant");
        match step {
            Ok(Step::Yield) => assert_eq!(used, grant, "{context}: yield left grant unused"),
            Ok(Step::Output {
                record,
                ordinal,
                value,
            }) => rows.push(Row {
                record,
                occurrence: ordinal,
                value,
            }),
            Ok(Step::End) => break Outcome::Exhausted,
            Ok(Step::Limit(stage)) => {
                break Outcome::Limit(stage.checked_sub(2).expect("limit after host"));
            }
            Ok(Step::Closed) => panic!("{context}: closed before a terminal result"),
            Err(Error {
                stage: 0,
                record,
                ordinal: 0,
                failure: Failure::Source(Fault::Broken),
            }) => break Outcome::Input(record),
            Err(Error {
                stage: 1,
                record,
                ordinal,
                failure: Failure::Host(Fault::Fail),
            }) => {
                break Outcome::Failed {
                    record,
                    occurrence: ordinal,
                };
            }
            Err(error) => panic!("{context}: unexpected {error:?}"),
        }
    };
    let passed = run.passed().to_vec();
    let broken = usize::from(matches!(outcome, Outcome::Input(_)));
    assert_eq!(passed[0], run.reads() - broken, "{context}: records read");
    assert_eq!(passed[1], rows.len(), "{context}: host outputs");
    let spent = limits.work - run.remaining().work;
    if outcome != Outcome::Stopped {
        let after = run.pull(positive, || panic!("{context}: polled after the end"));
        assert_eq!(after, Ok(Step::Closed), "{context}");
        assert_eq!(limits.work - run.remaining().work, spent, "{context}");
    }
    let trace = Trace {
        pulled: (0..run.reads()).collect(),
        rows,
        counts: passed[2..].to_vec(),
        outcome,
    };
    (trace, spent)
}

fn compare<C>(plan: &Plan<C>, inputs: &[Input], limits: &[usize])
where
    C: Chain<Input = Steps, Error = Fault, Output = u32>,
{
    let mut stages = Vec::new();
    plan.explain(|op| stages.push(op));
    let mut described = vec![
        Operator::Source,
        Operator::Host {
            name: "generate",
            version: 1,
        },
    ];
    described.extend(limits.iter().copied().map(Operator::Limit));
    assert_eq!(stages, described);
    let data: Vec<_> = inputs
        .iter()
        .map(|input| match *input {
            Input::Record(steps) => Ok(steps),
            Input::Broken => Err(Fault::Broken),
        })
        .collect();
    for demand in [0, 1, 2, usize::MAX] {
        let want = expected(inputs, limits, demand);
        let charge = work(&want, inputs);
        for grant in [1, 2, 64] {
            let context = format!(
                "{} inputs, limits {limits:?}, grant {grant}, demand {demand}",
                inputs.len()
            );
            let (got, spent) = observe(plan, &data, grant, demand, &context);
            assert_eq!(got, want, "{context}");
            assert_eq!(spent, charge, "{context}: work");
        }
    }
}

#[test]
fn pipeline_matches_the_iterator_reference() {
    // Repeated IDs at distinct positions, then a failure after a prefix.
    compare(&plan(), RECORDS, &[]);
    // A satisfied limit never reaches the failing step.
    compare(&plan().limit(5).expect("bind"), RECORDS, &[5]);
    // The same rows stop at different logical stages, including a tie.
    for (a, b) in [(3, 4), (4, 3), (3, 3), (0, 2)] {
        let limited = plan().limit(a).expect("bind").limit(b).expect("bind");
        compare(&limited, RECORDS, &[a, b]);
    }
    // A known end, no input and a source failure.
    compare(&plan(), &RECORDS[..3], &[]);
    compare(&plan(), &[], &[]);
    compare(&plan(), BROKEN, &[]);
    compare(&plan().limit(1).expect("bind"), BROKEN, &[1]);
}
