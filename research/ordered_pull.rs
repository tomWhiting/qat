//! F6. Expected serial trace for `source | generator | limit | …`, built
//! only from std iterators, with no engine or JSON dependency.
//!
//! ```sh
//! rustc --edition 2024 --test research/ordered_pull.rs -o "$work/ordered_pull"
//! "$work/ordered_pull"
//! ```
//!
//! The first error ends the query. jq's CLI instead continues with the next
//! input. Positions are ordinals only: no generation, span or work units.
//! The [pipeline comparison](../lodestone/crates/lodestone-pipeline/tests/ordered.rs)
//! includes this file as a module.
use std::cell::{Cell, RefCell};

/// One source position. `Broken` means the source cannot supply it.
#[derive(Clone, Copy, Debug)]
pub enum Input {
    Record(&'static [Emit]),
    Broken,
}

/// One generator step. Steps after `Fail` are unreachable.
#[derive(Clone, Copy, Debug)]
pub enum Emit {
    Value(u32),
    Fail,
}

/// Equal values keep distinct record and occurrence ordinals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub record: usize,
    pub occurrence: usize,
    pub value: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Every record was consumed. A known end needs no further request.
    Exhausted,
    /// The most downstream limit to reach its bound ended the query.
    Limit(usize),
    /// The consumer met its demand and made no further pull.
    Stopped,
    /// The generator failed in `record` after `occurrence` outputs.
    Failed { record: usize, occurrence: usize },
    /// The source could not supply this ordinal.
    Input(usize),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Trace {
    /// Source requests in order. An in-memory slice has a known end, so
    /// reaching it is not a request. Unknown-length sources would charge one.
    pub pulled: Vec<usize>,
    pub rows: Vec<Row>,
    /// Rows passed by each limit, upstream first.
    pub counts: Vec<usize>,
    pub outcome: Outcome,
}

/// Zero, one and many emissions, a repeated ID, then a failure after a prefix.
pub const RECORDS: &[Input] = &[
    Input::Record(&[]),
    Input::Record(&[Emit::Value(7)]),
    Input::Record(&[Emit::Value(7), Emit::Value(9), Emit::Value(7)]),
    Input::Record(&[Emit::Value(4), Emit::Fail, Emit::Value(5)]),
];

/// The source fails at ordinal 1. Ordinal 2 is never requested.
pub const BROKEN: &[Input] = &[
    Input::Record(&[Emit::Value(7)]),
    Input::Broken,
    Input::Record(&[Emit::Value(8)]),
];

/// Serial answer when the consumer pulls at most `demand` rows.
#[must_use]
pub fn expected(inputs: &[Input], limits: &[usize], demand: usize) -> Trace {
    let pulled = RefCell::new(Vec::new());
    let counts: Vec<Cell<usize>> = limits.iter().map(|_| Cell::new(0)).collect();
    let mut next = 0;
    // A known end needs no request. A Broken ordinal still counts. The
    // consumer stops at the first error, so nothing is pulled after it.
    let source = std::iter::from_fn(|| {
        let input = inputs.get(next)?;
        pulled.borrow_mut().push(next);
        next += 1;
        Some((next - 1, input))
    });
    // Flat-map fuses the source and drains one record's steps lazily.
    let generated = source.flat_map(|(record, input)| {
        let (steps, broken) = match input {
            Input::Record(steps) => (*steps, false),
            Input::Broken => (&[Emit::Fail][..], true),
        };
        steps
            .iter()
            .enumerate()
            .map(move |(occurrence, step)| match step {
                &Emit::Value(value) => Ok(Row {
                    record,
                    occurrence,
                    value,
                }),
                Emit::Fail if broken => Err(Outcome::Input(record)),
                Emit::Fail => Err(Outcome::Failed { record, occurrence }),
            })
    });
    // Take never pulls after its bound. An error is terminal, so letting
    // it occupy a slot cannot change which rows pass.
    let mut stream: Box<dyn Iterator<Item = Result<Row, Outcome>> + '_> = Box::new(generated);
    for (&limit, count) in limits.iter().zip(&counts) {
        stream = Box::new(stream.take(limit).inspect(move |item| {
            count.set(count.get() + usize::from(item.is_ok()));
        }));
    }
    let mut rows = Vec::new();
    let outcome = loop {
        if rows.len() == demand {
            break Outcome::Stopped;
        }
        match stream.next() {
            Some(Ok(row)) => rows.push(row),
            Some(Err(error)) => break error,
            None => {
                let full = counts.iter().zip(limits).rposition(|(c, &l)| c.get() == l);
                break full.map_or(Outcome::Exhausted, Outcome::Limit);
            }
        }
    };
    drop(stream);
    let counts = counts.iter().map(Cell::get).collect();
    Trace {
        pulled: pulled.into_inner(),
        rows,
        counts,
        outcome,
    }
}

#[cfg(test)]
fn trace(pulled: &[usize], rows: &[(usize, usize, u32)], counts: &[usize], end: Outcome) -> Trace {
    let rows = rows.iter().map(|&(record, occurrence, value)| Row {
        record,
        occurrence,
        value,
    });
    Trace {
        pulled: pulled.to_vec(),
        rows: rows.collect(),
        counts: counts.to_vec(),
        outcome: end,
    }
}

#[test]
fn hand_labelled_traces() {
    use Outcome::{Exhausted, Failed, Input as Bad, Limit, Stopped};
    let r = [(1, 0, 7), (2, 0, 7), (2, 1, 9), (2, 2, 7), (3, 0, 4)];
    let all = usize::MAX;
    // One hand-labelled case per row: inputs, limits, demand, then the trace.
    #[rustfmt::skip]
    let cases = [
        // R33 page: both counters advance and nothing is pulled past row two.
        (RECORDS, &[3, 4][..], 2, trace(&[0, 1, 2], &r[..2], &[2, 2], Stopped)),
        // The same rows end at different stages before record 3 is requested.
        (RECORDS, &[3, 4], all, trace(&[0, 1, 2], &r[..3], &[3, 3], Limit(0))),
        (RECORDS, &[4, 3], all, trace(&[0, 1, 2], &r[..3], &[3, 3], Limit(1))),
        // With equal bounds the downstream limit stops first.
        (RECORDS, &[3, 3], all, trace(&[0, 1, 2], &r[..3], &[3, 3], Limit(1))),
        // The prefix precedes the failure. The next ordinal is never requested.
        (RECORDS, &[], all, trace(&[0, 1, 2, 3], &r, &[], Failed { record: 3, occurrence: 1 })),
        // A satisfied limit never evaluates the failing step.
        (RECORDS, &[5], all, trace(&[0, 1, 2, 3], &r, &[5], Limit(0))),
        // Reaching the known end pulls nothing more and is distinct from a limit.
        (&RECORDS[..3], &[], all, trace(&[0, 1, 2], &r[..4], &[], Exhausted)),
        (BROKEN, &[], all, trace(&[0, 1], &[(0, 0, 7)], &[], Bad(1))),
        (BROKEN, &[1], all, trace(&[0], &[(0, 0, 7)], &[1], Limit(0))),
        (RECORDS, &[0, 2], all, trace(&[], &[], &[0, 0], Limit(0))),
    ];
    for (inputs, limits, demand, want) in cases {
        let got = expected(inputs, limits, demand);
        assert_eq!(got, want, "{limits:?} {demand}");
    }
}
