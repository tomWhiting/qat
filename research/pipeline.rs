//! R30. Can a pull executor fuse adjacent limits without changing demand?
//! rustc --edition 2024 --test research/pipeline.rs -o "$work/pipeline"
//! "$work/pipeline" --nocapture
//! Tiny closed inputs. One grant pays for one source request, including EOF.
//! Production execution would also meter work inside each operator.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    record: usize,
    occurrence: usize,
}

type Item = Result<Row, usize>;
type Trace = (Vec<Item>, usize);

enum Step {
    Yield,
    Emit(Item),
    End,
}

#[derive(Default)]
struct Meter {
    grants: usize,
    requests: usize,
}

trait Pull {
    fn next(&mut self, meter: &mut Meter) -> Step;
}

type Stream = Box<dyn Pull>;
type Extension = fn(Stream) -> Stream;

struct Source(std::vec::IntoIter<Item>);

impl Pull for Source {
    fn next(&mut self, meter: &mut Meter) -> Step {
        if meter.grants == 0 {
            return Step::Yield;
        }
        meter.grants -= 1;
        meter.requests += 1;
        self.0.next().map_or(Step::End, Step::Emit)
    }
}

struct Take(Stream, usize);

impl Pull for Take {
    fn next(&mut self, meter: &mut Meter) -> Step {
        if self.1 == 0 {
            return Step::End;
        }
        let step = self.0.next(meter);
        if matches!(step, Step::Emit(Ok(_))) {
            self.1 -= 1;
        }
        step
    }
}

// Planning knows only limits and opaque host factories. A pending limit
// must be placed before crossing an unknown stage.
#[derive(Clone, Copy)]
enum Node {
    Limit(usize),
    Host(Extension),
}

fn plan(mut input: Stream, nodes: &[Node]) -> Stream {
    let mut pending = None;
    for &node in nodes {
        match node {
            Node::Limit(n) => pending = Some(n.min(pending.unwrap_or(n))),
            Node::Host(factory) => {
                if let Some(n) = pending.take() {
                    input = Box::new(Take(input, n));
                }
                input = factory(input);
            }
        }
    }
    if let Some(n) = pending {
        input = Box::new(Take(input, n));
    }
    input
}

// Host examples. A generator may suspend mid-record. A selective stage
// may yield many times before producing the next result.
struct Twice(Stream, Option<Row>);

impl Pull for Twice {
    fn next(&mut self, meter: &mut Meter) -> Step {
        if let Some(row) = self.1.take() {
            return Step::Emit(Ok(row));
        }
        match self.0.next(meter) {
            Step::Emit(Ok(row)) => {
                self.1 = Some(Row {
                    occurrence: 1,
                    ..row
                });
                Step::Emit(Ok(row))
            }
            step => step,
        }
    }
}

struct Odd(Stream);

impl Pull for Odd {
    fn next(&mut self, meter: &mut Meter) -> Step {
        loop {
            match self.0.next(meter) {
                Step::Emit(Ok(row)) if row.record % 2 == 0 => (),
                step => return step,
            }
        }
    }
}

const EXPAND: Node = Node::Host(|s| Box::new(Twice(s, None)));
const FILTER: Node = Node::Host(|s| Box::new(Odd(s)));
use Node::Limit;

fn source(failure: usize) -> Vec<Item> {
    (0..5)
        .map(|record| {
            if record == failure {
                Err(record)
            } else {
                Ok(Row {
                    record,
                    occurrence: 0,
                })
            }
        })
        .collect()
}

fn run(nodes: &[Node], failure: usize, quantum: usize, stop: usize) -> Trace {
    let mut stream = plan(Box::new(Source(source(failure).into_iter())), nodes);
    let mut meter = Meter::default();
    let mut rows = Vec::new();
    while rows.len() < stop {
        match stream.next(&mut meter) {
            Step::End => break,
            Step::Yield => {
                assert_eq!(meter.grants, 0);
                meter.grants = quantum;
            }
            Step::Emit(item) => {
                rows.push(item);
                if item.is_err() {
                    break;
                }
            }
        }
    }
    (rows, meter.requests)
}

fn direct(failure: usize, a: usize, b: usize, c: usize, stop: usize) -> Trace {
    let mut input = source(failure).into_iter();
    let mut requests = 0;
    let mut rows = Vec::new();
    for item in std::iter::from_fn(|| {
        requests += 1;
        input.next()
    })
    .filter(|v| !matches!(v, Ok(r) if r.record % 2 == 0))
    .flat_map(|v| [v, v.map(|r| Row { occurrence: 1, ..r })])
    .take(a)
    .take(b)
    .take(c)
    .take(stop)
    {
        rows.push(item);
        if item.is_err() {
            break;
        }
    }
    (rows, requests)
}

#[test]
fn adjacent_limits_preserve_demand_and_terminal_errors() {
    let mut cases = 0;
    for failure in 0..=5 {
        for [a, b, c] in (0..216).map(|n| [n % 6, n / 6 % 6, n / 36]) {
            for stop in 0..=5 {
                let reference = direct(failure, a, b, c, stop);
                for quantum in [1, 2, 8] {
                    let actual = run(
                        &[FILTER, EXPAND, Limit(a), Limit(b), Limit(c)],
                        failure,
                        quantum,
                        stop,
                    );
                    assert_eq!(actual, reference);
                    cases += 1;
                }
            }
        }
    }
    println!("{cases} traces");
}

#[test]
fn crossing_an_extension_can_change_results_or_hide_failure() {
    let after = run(&[EXPAND, Limit(1)], 5, 1, 10);
    let before = run(&[Limit(1), EXPAND], 5, 1, 10);
    assert_eq!((after.0.len(), before.0.len()), (1, 2));
    assert_eq!(run(&[FILTER, Limit(1)], 1, 1, 10), (vec![Err(1)], 2));
    assert_eq!(run(&[Limit(1), FILTER], 1, 1, 10), (vec![], 1));
}
