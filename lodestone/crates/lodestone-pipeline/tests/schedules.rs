//! F6. Vary worker order against the serial trace.
//!
//! Simulated workers evaluate records of the limit-free prefix out of order,
//! one charged unit at a time, on a single thread. An ordered committer then
//! replays their logs in record order with the serial charges. Every pull,
//! error, origin, logical count and remaining cap must equal `Run::pull`.
//! Speculative reads and work are physical: counted and bounded separately,
//! never charged to the answer. Four plausible but wrong policies must each
//! differ from the serial trace on a named schedule.
//!
//! The model committer here carries those wrong policies. The shipped
//! `ordered::Merge` runs under the same schedules with one, two and ample
//! units of storage per record, fed by the shipped `ordered::Worker`.
//!
//! No threads, clock or timing. Host stages here never poll cancellation.
use lodestone_pipeline::ordered::{
    Merge, Physical as Exposure, Pulled, Tick, Unit as Piece, Worker as Hand,
};
use lodestone_pipeline::{
    Action, Chain, Error, Failure, Limits, Operator, Plan, Run, Stage, Step, source,
};
use std::cell::Cell;
use std::num::NonZeroUsize;

thread_local! {
    /// Logical index of the host stage that last took a step on this thread.
    static PROBE: Cell<usize> = const { Cell::new(0) };
}

const ONE: NonZeroUsize = NonZeroUsize::MIN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    Broken,
    Fail,
}

#[derive(Clone, Copy, Debug)]
enum Emit {
    Value(u32),
    /// Charged progress with no output.
    Skip,
    Fail,
}

#[derive(Clone, Copy, Debug)]
struct Record {
    base: u32,
    steps: &'static [Emit],
}

/// Equal values keep distinct origins: a synthetic span inside the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hit {
    value: u32,
    span: (u32, u32),
}

struct Generate;

impl Stage<Record, Fault> for Generate {
    type Output = Hit;
    type State = (Record, u32);
    const NAME: &'static str = "generate";
    const VERSION: u32 = 1;

    fn start(&self, input: Record) -> Self::State {
        (input, 0)
    }

    fn step(
        &self,
        (record, at): &mut Self::State,
        _: &mut dyn FnMut() -> bool,
    ) -> Result<Action<Hit>, Fault> {
        PROBE.set(1);
        let Some(step) = record.steps.get(*at as usize) else {
            return Ok(Action::Done);
        };
        *at += 1;
        match *step {
            Emit::Value(value) => Ok(Action::Emit(Hit {
                value,
                span: (record.base + *at - 1, record.base + *at),
            })),
            Emit::Skip => Ok(Action::Continue),
            Emit::Fail => Err(Fault::Fail),
        }
    }
}

/// Emits a hit `value % 3` times with one origin. Thirteen fails at once.
struct Repeat;

impl Stage<Hit, Fault> for Repeat {
    type Output = Hit;
    type State = (Hit, u32);
    const NAME: &'static str = "repeat";
    const VERSION: u32 = 1;

    fn start(&self, input: Hit) -> Self::State {
        (input, input.value % 3)
    }

    fn step(
        &self,
        (hit, left): &mut Self::State,
        _: &mut dyn FnMut() -> bool,
    ) -> Result<Action<Hit>, Fault> {
        PROBE.set(2);
        if hit.value == 13 {
            return Err(Fault::Fail);
        }
        if *left == 0 {
            return Ok(Action::Done);
        }
        *left -= 1;
        Ok(Action::Emit(*hit))
    }
}

type Data = Vec<Result<Record, Fault>>;

fn records(steps: &[Option<&'static [Emit]>]) -> Data {
    let mut base = 0;
    steps
        .iter()
        .map(|steps| {
            base += 100;
            steps
                .map(|steps| Record { base, steps })
                .ok_or(Fault::Broken)
        })
        .collect()
}

use Emit::{Fail, Skip, Value};

/// Zero, one and many emissions, a repeated value, a failure after a prefix
/// and a record the serial run never requests.
fn mixed() -> Data {
    records(&[
        Some(&[]),
        Some(&[Value(7)]),
        Some(&[Value(7), Skip, Value(9), Value(7)]),
        Some(&[Value(4), Fail, Value(5)]),
        Some(&[Value(8)]),
    ])
}

/// A slow first record, then a failure that any worker reaches sooner.
fn slow_then_fail() -> Data {
    records(&[
        Some(&[Skip, Skip, Skip, Skip, Skip, Skip, Value(1)]),
        Some(&[Value(2), Value(2)]),
        Some(&[Fail]),
        Some(&[Value(3)]),
    ])
}

fn broken() -> Data {
    records(&[Some(&[Value(7)]), None, Some(&[Value(8)])])
}

/// Clean with one host stage. The second host stage fails on thirteen.
fn clean() -> Data {
    records(&[
        Some(&[Value(5), Value(13), Value(2)]),
        Some(&[Value(4)]),
        Some(&[]),
    ])
}

/// One charged unit of a record's evaluation, as the worker observed it.
#[derive(Clone, Copy, Debug)]
struct Unit {
    stage: usize,
    /// The stage's logical count rose.
    passed: bool,
    out: Option<Hit>,
    fail: Option<Failure<Fault>>,
}

struct Worker<'a, C: Chain> {
    run: Run<'a, C>,
    done: bool,
}

impl<C: Chain<Input = Record, Error = Fault, Output = Hit>> Worker<'_, C> {
    /// At most one unit of the real engine over a one-record slice.
    fn tick(&mut self) -> Option<Unit> {
        let before = self.run.remaining().work;
        let was = self.run.passed().to_vec();
        PROBE.set(0);
        let step = self.run.pull(ONE, || false);
        let used = before - self.run.remaining().work;
        let stage = PROBE.get();
        let passed = self.run.passed()[stage] > was[stage];
        let unit = |out, fail| Unit {
            stage,
            passed,
            out,
            fail,
        };
        match step {
            Ok(Step::Yield) => {
                assert_eq!(used, 1, "a yielding worker tick charges one unit");
                Some(unit(None, None))
            }
            Ok(Step::Output {
                record: 0, value, ..
            }) => Some(unit(Some(value), None)),
            Ok(Step::End) => {
                self.done = true;
                (used == 1).then(|| unit(None, None))
            }
            Err(Error {
                stage: at,
                record: 0,
                failure: failure @ (Failure::Source(_) | Failure::Host(_)),
                ..
            }) => {
                assert_eq!(at, stage, "the probe names the failing stage");
                self.done = true;
                Some(unit(None, Some(failure)))
            }
            other => panic!("unexpected worker result {other:?}"),
        }
    }
}

/// What workers have produced so far, and what that physically cost.
#[derive(Default)]
struct Logs {
    units: Vec<Vec<Unit>>,
    /// Arrival stamp of each completed record.
    ended: Vec<Option<usize>>,
    /// Physical work: units evaluated by any worker.
    ticks: usize,
    /// Physical reads: records opened by any worker.
    started: usize,
    stamp: usize,
}

struct Board<'a, C: Chain> {
    plan: &'a Plan<C>,
    data: &'a [Result<Record, Fault>],
    workers: Vec<Option<Worker<'a, C>>>,
    logs: Logs,
}

impl<'a, C: Chain<Input = Record, Error = Fault, Output = Hit>> Board<'a, C> {
    fn new(plan: &'a Plan<C>, data: &'a [Result<Record, Fault>]) -> Self {
        Self {
            plan,
            data,
            workers: data.iter().map(|_| None).collect(),
            logs: Logs {
                units: vec![Vec::new(); data.len()],
                ended: vec![None; data.len()],
                ..Logs::default()
            },
        }
    }

    fn tick(&mut self, record: usize) {
        assert!(
            self.logs.ended[record].is_none(),
            "ticked a finished worker"
        );
        let worker = self.workers[record].get_or_insert_with(|| {
            self.logs.started += 1;
            let free = Limits {
                work: usize::MAX,
                outputs: usize::MAX,
            };
            Worker {
                run: self.plan.run(&self.data[record..=record], free),
                done: false,
            }
        });
        if let Some(unit) = worker.tick() {
            self.logs.ticks += 1;
            self.logs.units[record].push(unit);
        }
        if worker.done {
            self.logs.ended[record] = Some(self.logs.stamp);
            self.logs.stamp += 1;
            // A finished producer keeps no cursor.
            self.workers[record] = None;
        }
    }
}

/// How the committer turns worker logs into the consumer's trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Policy {
    /// Record order, logical charges, limits counted at commit.
    Serial,
    /// Wrong: commit records in the order their workers finished.
    Arrival,
    /// Wrong: surface the earliest failure any worker has reached.
    FirstFault,
    /// Wrong: report the workers' reads and work as the answer's.
    Physical,
    /// Wrong: count a limit when values arrive instead of when they commit.
    EagerLimit,
}

enum Ask {
    Wait(usize),
    Got(Result<Step<Hit>, Error<Fault>>),
}

struct Commit<'a> {
    policy: Policy,
    hosts: usize,
    limits: &'a [usize],
    /// Record and unit position being committed.
    cursor: Option<(usize, usize)>,
    committed: Vec<bool>,
    reads: usize,
    ordinal: usize,
    passed: Vec<usize>,
    remaining: Limits,
    closed: bool,
}

impl<'a> Commit<'a> {
    fn new(
        policy: Policy,
        hosts: usize,
        limits: &'a [usize],
        records: usize,
        caps: Limits,
    ) -> Self {
        Self {
            policy,
            hosts,
            limits,
            cursor: None,
            committed: vec![false; records],
            reads: 0,
            ordinal: 0,
            passed: vec![0; 1 + hosts + limits.len()],
            remaining: caps,
            closed: false,
        }
    }

    const fn end(&mut self, result: Result<Step<Hit>, Error<Fault>>) -> Ask {
        self.closed = true;
        Ask::Got(result)
    }

    /// Demand crosses every sink limit before any upstream unit. The most
    /// downstream closed limit answers.
    fn limit(&self, logs: &Logs) -> Option<usize> {
        let arrived = logs
            .units
            .iter()
            .flatten()
            .filter(|u| u.out.is_some())
            .count();
        (0..self.limits.len()).rev().find_map(|at| {
            let index = 1 + self.hosts + at;
            let count = if self.policy == Policy::EagerLimit {
                arrived
            } else {
                self.passed[index]
            };
            (count >= self.limits[at]).then_some(index)
        })
    }

    fn choose(&self, logs: &Logs) -> Option<Result<usize, usize>> {
        let mut open = (0..self.committed.len()).filter(|&r| !self.committed[r]);
        let lowest = open.next()?;
        if self.policy != Policy::Arrival {
            return Some(Ok(lowest));
        }
        let first = std::iter::once(lowest)
            .chain(open)
            .filter_map(|r| logs.ended[r].map(|stamp| (stamp, r)))
            .min();
        Some(first.map_or(Err(lowest), |(_, r)| Ok(r)))
    }

    /// One consumer pull, resumable after `Wait` with the unspent grant.
    fn pull(&mut self, grant: &mut usize, cancelled: &mut dyn FnMut() -> bool, logs: &Logs) -> Ask {
        if self.closed {
            return Ask::Got(Ok(Step::Closed));
        }
        loop {
            if self.policy == Policy::FirstFault {
                let early = logs.units.iter().enumerate().find_map(|(record, units)| {
                    let last = units.last()?;
                    let ordinal = units.iter().filter(|u| u.out.is_some()).count();
                    (!self.committed[record] && self.cursor.is_none_or(|(r, _)| r != record))
                        .then_some(last.fail.map(|failure| Error {
                            stage: last.stage,
                            record,
                            ordinal,
                            failure,
                        }))
                        .flatten()
                });
                if let Some(error) = early {
                    return self.end(Err(error));
                }
            }
            if let Some(index) = self.limit(logs) {
                return self.end(Ok(Step::Limit(index)));
            }
            let (record, at) = match self.cursor {
                Some(cursor) => cursor,
                None => match self.choose(logs) {
                    None => return self.end(Ok(Step::End)),
                    Some(Err(wanted)) => return Ask::Wait(wanted),
                    Some(Ok(record)) => {
                        self.cursor = Some((record, 0));
                        (record, 0)
                    }
                },
            };
            let Some(unit) = logs.units[record].get(at).copied() else {
                if logs.ended[record].is_none() {
                    return Ask::Wait(record);
                }
                // A finished record costs nothing more.
                self.committed[record] = true;
                self.cursor = None;
                continue;
            };
            if at == 0 {
                self.ordinal = 0;
            }
            let stage = unit.stage;
            let stop = |ordinal, failure| Error {
                stage,
                record,
                ordinal,
                failure,
            };
            if *grant == 0 {
                return Ask::Got(Ok(Step::Yield));
            }
            if cancelled() {
                return self.end(Err(stop(self.ordinal, Failure::Cancelled)));
            }
            if self.remaining.work == 0 {
                return self.end(Err(stop(self.ordinal, Failure::Work)));
            }
            *grant -= 1;
            self.remaining.work -= 1;
            self.cursor = Some((record, at + 1));
            self.reads += usize::from(stage == 0);
            if let Some(failure) = unit.fail {
                return self.end(Err(stop(self.ordinal, failure)));
            }
            self.passed[stage] += usize::from(unit.passed);
            let Some(value) = unit.out else { continue };
            for at in 0..self.limits.len() {
                self.passed[1 + self.hosts + at] += 1;
            }
            let sink = self.passed.len() - 1;
            let refuse = |ordinal, failure| Error {
                stage: sink,
                record,
                ordinal,
                failure,
            };
            if cancelled() {
                return self.end(Err(refuse(self.ordinal, Failure::Cancelled)));
            }
            if self.remaining.outputs == 0 {
                return self.end(Err(refuse(self.ordinal, Failure::Outputs)));
            }
            self.remaining.outputs -= 1;
            self.ordinal += 1;
            return Ask::Got(Ok(Step::Output {
                record,
                ordinal: self.ordinal - 1,
                value,
            }));
        }
    }
}

/// Which worker makes progress, and how far ahead of the commit frontier.
#[derive(Clone, Debug)]
enum Order {
    /// Every record is evaluated before the first pull.
    Ready,
    /// Only the unit the committer is waiting for.
    Lazy,
    /// Finish in-window records by priority, most urgent first.
    Ranked { rank: Vec<usize>, window: usize },
    /// One unit at a time from a pseudo-random in-window record.
    Mixed { seed: u64, window: usize },
}

/// Largest physical exposure seen during one run.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Physical {
    ticks: usize,
    started: usize,
    /// Most units held for records not yet committed.
    buffered: usize,
    /// Farthest record opened beyond the commit frontier.
    ahead: usize,
}

trait Pulls {
    fn pull(
        &mut self,
        grant: usize,
        cancelled: &mut dyn FnMut() -> bool,
    ) -> Result<Step<Hit>, Error<Fault>>;
    fn reads(&self) -> usize;
    fn passed(&self) -> Vec<usize>;
    fn remaining(&self) -> Limits;
}

impl<C: Chain<Input = Record, Error = Fault, Output = Hit>> Pulls for Run<'_, C> {
    fn pull(
        &mut self,
        grant: usize,
        cancelled: &mut dyn FnMut() -> bool,
    ) -> Result<Step<Hit>, Error<Fault>> {
        Run::pull(
            self,
            NonZeroUsize::new(grant).expect("positive grant"),
            cancelled,
        )
    }
    fn reads(&self) -> usize {
        Run::reads(self)
    }
    fn passed(&self) -> Vec<usize> {
        Run::passed(self).to_vec()
    }
    fn remaining(&self) -> Limits {
        Run::remaining(self)
    }
}

struct Partitioned<'a, C: Chain> {
    board: Board<'a, C>,
    commit: Commit<'a>,
    order: Order,
    caps: Limits,
    seen: Physical,
    over: bool,
}

impl<'a, C: Chain<Input = Record, Error = Fault, Output = Hit>> Partitioned<'a, C> {
    fn new(
        prefix: &'a Plan<C>,
        data: &'a [Result<Record, Fault>],
        limits: &'a [usize],
        caps: Limits,
        policy: Policy,
        order: Order,
    ) -> Self {
        let mut hosts = 0;
        prefix.explain(|op| hosts += usize::from(matches!(op, Operator::Host { .. })));
        let mut this = Self {
            board: Board::new(prefix, data),
            commit: Commit::new(policy, hosts, limits, data.len(), caps),
            order,
            caps,
            seen: Physical::default(),
            over: false,
        };
        if matches!(this.order, Order::Ready) {
            for record in 0..data.len() {
                while this.board.logs.ended[record].is_none() {
                    this.tick(record);
                }
            }
        }
        this
    }

    fn frontier(&self) -> usize {
        self.commit
            .committed
            .iter()
            .position(|done| !done)
            .unwrap_or(self.board.data.len())
    }

    const fn window(&self) -> usize {
        match self.order {
            Order::Ready => self.board.data.len(),
            Order::Lazy => 1,
            Order::Ranked { window, .. } | Order::Mixed { window, .. } => window,
        }
    }

    fn tick(&mut self, record: usize) {
        assert!(!self.over, "a worker ran after the terminal result");
        let frontier = self.frontier();
        assert!(
            record < frontier + self.window(),
            "worker beyond the window"
        );
        self.board.tick(record);
        let logs = &self.board.logs;
        let held: usize = (0..logs.units.len())
            .filter(|&r| !self.commit.committed[r])
            .map(|r| {
                logs.units[r].len()
                    - self
                        .commit
                        .cursor
                        .map_or(0, |(c, at)| if c == r { at } else { 0 })
            })
            .sum();
        self.seen = Physical {
            ticks: logs.ticks,
            started: logs.started,
            buffered: self.seen.buffered.max(held),
            ahead: self.seen.ahead.max(record - frontier),
        };
    }

    /// Make progress until `wanted` can supply its next unit or its end.
    fn feed(&mut self, wanted: usize) {
        let frontier = self.frontier();
        let end = (frontier + self.window()).min(self.board.data.len());
        let open: Vec<usize> = (frontier..end)
            .filter(|&r| self.board.logs.ended[r].is_none())
            .collect();
        assert!(
            open.contains(&wanted),
            "the wanted record is outside the window"
        );
        match &mut self.order {
            Order::Ready => unreachable!("everything was ready"),
            Order::Lazy => self.tick(wanted),
            Order::Ranked { rank, .. } => {
                let first = *open.iter().min_by_key(|&&r| rank[r]).expect("open record");
                while self.board.logs.ended[first].is_none() {
                    self.tick(first);
                }
            }
            Order::Mixed { seed, .. } => {
                *seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let pick = usize::try_from(*seed >> 33).expect("fits") % open.len();
                self.tick(open[pick]);
            }
        }
    }
}

impl<C: Chain<Input = Record, Error = Fault, Output = Hit>> Pulls for Partitioned<'_, C> {
    fn pull(
        &mut self,
        grant: usize,
        cancelled: &mut dyn FnMut() -> bool,
    ) -> Result<Step<Hit>, Error<Fault>> {
        let mut left = grant;
        loop {
            match self.commit.pull(&mut left, cancelled, &self.board.logs) {
                Ask::Wait(record) => self.feed(record),
                Ask::Got(result) => {
                    self.over = self.commit.closed;
                    return result;
                }
            }
        }
    }
    fn reads(&self) -> usize {
        if self.commit.policy == Policy::Physical {
            self.board.logs.started
        } else {
            self.commit.reads
        }
    }
    fn passed(&self) -> Vec<usize> {
        self.commit.passed.clone()
    }
    fn remaining(&self) -> Limits {
        let mut left = self.commit.remaining;
        if self.commit.policy == Policy::Physical {
            left.work = self.caps.work.saturating_sub(self.board.logs.ticks);
        }
        left
    }
}

/// The shipped merge fed by the workers it issues, under a test schedule.
struct Merged<'a, 's, C: Chain<Output = Hit, Error = Fault>, const W: usize> {
    hands: Vec<Option<Hand<'a, C>>>,
    over: Vec<bool>,
    merge: Merge<'a, 's, C, W>,
    order: Order,
}

impl<C: Chain<Input = Record, Error = Fault, Output = Hit>, const W: usize> Merged<'_, '_, C, W> {
    /// Hand one piece of `record` to the merge, if it has room for one.
    fn tick(&mut self, record: usize) -> bool {
        if self.over[record] || self.merge.room(record) == 0 {
            return false;
        }
        // One worker for each record. A second request would be refused.
        let hand =
            self.hands[record].get_or_insert_with(|| self.merge.worker(record).expect("worker"));
        match hand.tick(|| false) {
            Tick::Unit(piece) => {
                assert_eq!(piece.record(), record);
                let offered = self.merge.offer(piece).map_err(|(why, _)| why);
                assert_eq!(offered, Ok(()), "room was checked");
                true
            }
            Tick::Over => {
                self.over[record] = true;
                self.hands[record] = None;
                false
            }
        }
    }

    fn open(&self) -> Vec<usize> {
        self.merge
            .wanted()
            .filter(|&r| !self.over[r] && self.merge.room(r) > 0)
            .collect()
    }

    fn fill(&mut self) {
        for record in self.open() {
            while self.tick(record) {}
        }
    }

    fn feed(&mut self, wanted: usize) {
        let open = self.open();
        assert!(
            open.contains(&wanted),
            "the merge waits on a record it refuses"
        );
        match &mut self.order {
            Order::Ready => self.fill(),
            Order::Lazy => {
                self.tick(wanted);
            }
            Order::Ranked { rank, .. } => {
                let first = *open.iter().min_by_key(|&&r| rank[r]).expect("open record");
                while self.tick(first) {}
            }
            Order::Mixed { seed, .. } => {
                *seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let pick = usize::try_from(*seed >> 33).expect("fits") % open.len();
                self.tick(open[pick]);
            }
        }
    }
}

impl<C: Chain<Input = Record, Error = Fault, Output = Hit>, const W: usize> Pulls
    for Merged<'_, '_, C, W>
{
    fn pull(
        &mut self,
        grant: usize,
        cancelled: &mut dyn FnMut() -> bool,
    ) -> Result<Step<Hit>, Error<Fault>> {
        if matches!(self.order, Order::Ready) {
            // Work ahead of demand fills the store, is not charged and
            // stops there while the consumer stays away.
            let before = (self.merge.reads(), self.merge.remaining());
            self.fill();
            let settled = self.merge.physical();
            self.fill();
            let idle = (self.merge.reads(), self.merge.remaining());
            assert_eq!((settled, before), (self.merge.physical(), idle));
            assert!(self.open().is_empty(), "a full store still has room");
        }
        let grant = NonZeroUsize::new(grant).expect("positive grant");
        loop {
            match self.merge.pull(grant, &mut *cancelled)? {
                Pulled::Step(step) => return Ok(step),
                Pulled::Wait { record } => self.feed(record),
            }
        }
    }
    fn reads(&self) -> usize {
        self.merge.reads()
    }
    fn passed(&self) -> Vec<usize> {
        self.merge.passed().to_vec()
    }
    fn remaining(&self) -> Limits {
        self.merge.remaining()
    }
}

/// One run of the shipped merge with `depth` units of storage per record.
fn merged<C, const W: usize>(
    prefix: &Plan<C>,
    data: &[Result<Record, Fault>],
    (limits, caps): (&[usize], Limits),
    (order, depth): (&Order, usize),
    (grant, demand, cancel): (usize, usize, Option<usize>),
) -> (Vec<Seen>, Exposure, usize)
where
    C: Chain<Input = Record, Error = Fault, Output = Hit>,
{
    let mut storage: Vec<Option<Piece<Hit, Fault>>> = (0..W * depth).map(|_| None).collect();
    let merge = prefix
        .merge::<W>(data, limits, &mut storage, caps)
        .expect("merge");
    let (mut logical, mut serial) = (Vec::new(), Vec::new());
    merge.explain(|op| logical.push(op));
    prefix.explain(|op| serial.push(op));
    serial.extend(limits.iter().copied().map(Operator::Limit));
    assert_eq!(
        logical, serial,
        "the schedule is no part of the logical plan"
    );
    let mut run = Merged {
        hands: data.iter().map(|_| None).collect(),
        over: vec![false; data.len()],
        merge,
        order: order.clone(),
    };
    let (trace, _) = observe(&mut run, grant, demand, cancel);
    let ended = !matches!(
        trace.last().map(|seen| seen.event),
        None | Some(Ok(Step::Yield | Step::Output { .. }))
    );
    if ended {
        assert!(run.merge.wanted().is_empty(), "demand after the end");
        assert!(run.open().is_empty(), "room after the end");
    }
    (trace, run.merge.physical(), run.merge.reads())
}

/// Everything a caller can observe at one pull.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Seen {
    event: Result<Step<Hit>, Error<Fault>>,
    reads: usize,
    passed: Vec<usize>,
    remaining: Limits,
}

/// Pull until `demand` outputs or a terminal result. Cancellation turns true
/// after `cancel` polls. Returns the trace and the number of polls.
fn observe(
    run: &mut dyn Pulls,
    grant: usize,
    demand: usize,
    cancel: Option<usize>,
) -> (Vec<Seen>, usize) {
    let mut polls = 0;
    let mut cancelled = || {
        polls += 1;
        cancel.is_some_and(|after| polls > after)
    };
    let mut trace = Vec::new();
    let mut outputs = 0;
    while outputs < demand {
        assert!(trace.len() < 4096, "no terminal result");
        let event = run.pull(grant, &mut cancelled);
        trace.push(Seen {
            event,
            reads: run.reads(),
            passed: run.passed(),
            remaining: run.remaining(),
        });
        match event {
            Ok(Step::Yield) => (),
            Ok(Step::Output { .. }) => outputs += 1,
            _ => {
                let after = run.pull(grant, &mut || panic!("polled after the end"));
                assert_eq!(after, Ok(Step::Closed));
                let last = trace.last().expect("terminal");
                assert_eq!(
                    (run.reads(), run.passed(), run.remaining()),
                    (last.reads, last.passed.clone(), last.remaining),
                    "a closed pull changed the account"
                );
                break;
            }
        }
    }
    (trace, polls)
}

/// First observable difference, named by pull and field.
fn differ(serial: &[Seen], other: &[Seen]) -> Option<String> {
    for (at, (want, got)) in serial.iter().zip(other).enumerate() {
        let field = if want.event != got.event {
            "event"
        } else if want.reads != got.reads {
            "reads"
        } else if want.passed != got.passed {
            "passed"
        } else if want.remaining != got.remaining {
            "remaining"
        } else {
            continue;
        };
        return Some(format!("pull {at} {field}: serial {want:?}, got {got:?}"));
    }
    (serial.len() != other.len()).then(|| format!("{} pulls, serial {}", other.len(), serial.len()))
}

const ROOMY: Limits = Limits {
    work: 256,
    outputs: 256,
};

fn permutations(n: usize) -> Vec<Vec<usize>> {
    let mut all = vec![Vec::new()];
    for _ in 0..n {
        let mut longer = Vec::new();
        for head in &all {
            for r in (0..n).filter(|r| !head.contains(r)) {
                longer.push([head.as_slice(), &[r]].concat());
            }
        }
        all = longer;
    }
    all
}

/// How many schedules a sweep tries.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Breadth {
    /// Every completion order at three windows, and eight mixed seeds.
    Every,
    /// Forward, reverse and rotated orders, and two mixed seeds.
    Some,
    /// Ready, lazy, one reverse order and one mixed seed.
    Few,
}

fn orders(n: usize, breadth: Breadth) -> Vec<Order> {
    let mut orders = vec![Order::Ready, Order::Lazy];
    let reverse: Vec<usize> = (0..n).rev().collect();
    if breadth == Breadth::Few {
        orders.push(Order::Ranked {
            rank: reverse,
            window: 2,
        });
        orders.push(Order::Mixed { seed: 1, window: 2 });
        return orders;
    }
    let windows = [1, 2, n.max(1)];
    let ranks = if breadth == Breadth::Every {
        permutations(n)
    } else {
        vec![
            (0..n).collect(),
            reverse,
            (0..n).map(|r| (r + 1) % n.max(1)).collect(),
        ]
    };
    for rank in ranks {
        for window in windows {
            orders.push(Order::Ranked {
                rank: rank.clone(),
                window,
            });
        }
    }
    for seed in 0..if breadth == Breadth::Every { 8 } else { 2 } {
        for window in windows {
            orders.push(Order::Mixed { seed, window });
        }
    }
    orders
}

struct Case<'a, P0: Chain, P: Chain> {
    prefix: &'a Plan<P0>,
    full: &'a Plan<P>,
    limits: &'a [usize],
    data: &'a [Result<Record, Fault>],
    name: &'a str,
}

impl<P0, P> Case<'_, P0, P>
where
    P0: Chain<Input = Record, Error = Fault, Output = Hit>,
    P: Chain<Input = Record, Error = Fault, Output = Hit>,
{
    fn serial(
        &self,
        caps: Limits,
        grant: usize,
        demand: usize,
        cancel: Option<usize>,
    ) -> (Vec<Seen>, usize) {
        observe(&mut self.full.run(self.data, caps), grant, demand, cancel)
    }

    /// The committed trace and its physical exposure under one schedule.
    fn committed(
        &self,
        policy: Policy,
        order: &Order,
        caps: Limits,
        (grant, demand, cancel): (usize, usize, Option<usize>),
    ) -> (Vec<Seen>, Physical, usize) {
        let mut run = Partitioned::new(
            self.prefix,
            self.data,
            self.limits,
            caps,
            policy,
            order.clone(),
        );
        let (trace, _) = observe(&mut run, grant, demand, cancel);
        (trace, run.seen, run.commit.reads)
    }

    /// The shipped merge under one schedule, with its window as a constant.
    fn shipped(
        &self,
        order: &Order,
        depth: usize,
        caps: Limits,
        pulls: (usize, usize, Option<usize>),
    ) -> (Vec<Seen>, Exposure, usize, usize) {
        let window = match *order {
            Order::Ready => self.data.len().max(1),
            Order::Lazy => 1,
            Order::Ranked { window, .. } | Order::Mixed { window, .. } => window,
        };
        let bind = (self.limits, caps);
        let how = (order, depth);
        let (trace, exposure, reads) = match window {
            1 => merged::<_, 1>(self.prefix, self.data, bind, how, pulls),
            2 => merged::<_, 2>(self.prefix, self.data, bind, how, pulls),
            3 => merged::<_, 3>(self.prefix, self.data, bind, how, pulls),
            4 => merged::<_, 4>(self.prefix, self.data, bind, how, pulls),
            5 => merged::<_, 5>(self.prefix, self.data, bind, how, pulls),
            _ => panic!("no fixture has a window of {window}"),
        };
        (trace, exposure, reads, window)
    }

    /// Every schedule must reproduce the serial trace and stay in its bounds.
    fn agree(&self, caps: Limits, cancel: Option<usize>, breadth: Breadth) -> usize {
        let longest = {
            let mut board = Board::new(self.prefix, self.data);
            (0..self.data.len())
                .map(|record| {
                    while board.logs.ended[record].is_none() {
                        board.tick(record);
                    }
                    board.logs.units[record].len()
                })
                .max()
                .unwrap_or(0)
        };
        let mut compared = 0;
        for demand in [0, 1, 2, usize::MAX] {
            for grant in [1, 2, 64] {
                let (want, _) = self.serial(caps, grant, demand, cancel);
                for order in orders(self.data.len(), breadth) {
                    let context = format!(
                        "{} {:?} {caps:?} cancel {cancel:?} grant {grant} demand {demand} {order:?}",
                        self.name, self.limits
                    );
                    let pulls = (grant, demand, cancel);
                    // The exhaustive pass tries the smallest and an ample share of
                    // storage. Narrower passes add the one between.
                    let shares = if breadth == Breadth::Every {
                        vec![1, longest.max(1)]
                    } else {
                        vec![1, 2, longest.max(1)]
                    };
                    for depth in shares {
                        let (got, seen, reads, window) = self.shipped(&order, depth, caps, pulls);
                        assert_eq!(differ(&want, &got), None, "{context} depth {depth}");
                        let spent = caps.work - got.last().map_or(caps.work, |s| s.remaining.work);
                        let context = format!("{context} depth {depth}: {seen:?}");
                        // Speculation is bounded by the storage and is never charged.
                        assert!(seen.units >= spent, "{context}");
                        assert!(seen.units - spent <= window * depth, "{context}");
                        assert!(seen.waiting <= window * depth, "{context}");
                        assert!(
                            seen.opened <= (reads + window).min(self.data.len()),
                            "{context}"
                        );
                        assert!(seen.unused <= seen.units - spent, "{context}");
                        if matches!(order, Order::Lazy) {
                            // One unit of lookahead names the next stage. No more.
                            assert!(seen.units <= spent + 1, "{context}");
                            assert!(seen.opened <= reads + 1, "{context}");
                        }
                        compared += 1;
                    }
                    if breadth != Breadth::Every {
                        continue;
                    }
                    let (got, seen, reads) = self.committed(Policy::Serial, &order, caps, pulls);
                    assert_eq!(differ(&want, &got), None, "{context}");
                    let window = match order {
                        Order::Ready => self.data.len(),
                        Order::Lazy => 1,
                        Order::Ranked { window, .. } | Order::Mixed { window, .. } => window,
                    };
                    let spent = caps.work - got.last().map_or(caps.work, |s| s.remaining.work);
                    assert!(seen.ahead < window.max(1), "{context}: {seen:?}");
                    assert!(seen.buffered <= window * longest, "{context}: {seen:?}");
                    assert!(
                        seen.started <= (reads + window).min(self.data.len()),
                        "{context}: {seen:?}"
                    );
                    assert!(seen.ticks >= spent, "{context}: {seen:?}");
                    if matches!(order, Order::Lazy) {
                        // One unit of lookahead names the next stage. No more.
                        assert!(seen.ticks <= spent + 1, "{context}: {seen:?}");
                        assert!(seen.started <= reads + 1, "{context}: {seen:?}");
                    }
                    compared += 1;
                }
            }
        }
        compared
    }

    /// The policy is caught at `field` under `order`, where the right policy
    /// still agrees. Without speculation it hides, or shows only at `lazy`.
    fn reject(
        &self,
        policy: Policy,
        serial: &[Seen],
        (order, field): (&Order, &str),
        lazy: Option<&str>,
    ) {
        let quiet = (64, usize::MAX, None);
        let unhurried = self.committed(policy, &Order::Lazy, ROOMY, quiet).0;
        let shown = differ(serial, &unhurried);
        assert_eq!(
            shown
                .as_deref()
                .map(|found| &found[..lazy.map_or(0, str::len)]),
            lazy,
            "{policy:?} without speculation: {shown:?}"
        );
        let got = self.committed(policy, order, ROOMY, quiet).0;
        let found = differ(serial, &got).unwrap_or_else(|| panic!("{policy:?} was not caught"));
        assert!(found.starts_with(field), "{policy:?}: {found}");
        let right = self.committed(Policy::Serial, order, ROOMY, quiet).0;
        assert_eq!(differ(serial, &right), None, "{order:?}");
    }

    /// Schedules, then exact and exhausted caps, then every cancellation poll
    /// alone and against each tight cap.
    fn sweep(&self) -> usize {
        let mut ops = Vec::new();
        self.full.explain(|op| ops.push(op));
        let mut logical = Vec::new();
        self.prefix.explain(|op| logical.push(op));
        logical.extend(self.limits.iter().copied().map(Operator::Limit));
        assert_eq!(
            ops, logical,
            "{}: the schedule is not part of the logical plan",
            self.name
        );

        let mut compared = self.agree(ROOMY, None, Breadth::Every);
        let (whole, polls) = self.serial(ROOMY, 64, usize::MAX, None);
        let left = whole.last().map_or(ROOMY, |seen| seen.remaining);
        let (work, outputs) = (ROOMY.work - left.work, ROOMY.outputs - left.outputs);
        for work in [work, work.saturating_sub(1), work / 2, 0] {
            for outputs in [outputs, outputs.saturating_sub(1), 0] {
                compared += self.agree(Limits { work, outputs }, None, Breadth::Some);
            }
        }
        // A cap and a cancellation can fall due at the same unit or the same
        // publication. The serial precedence must survive every schedule.
        let tight = [
            (work / 2, ROOMY.outputs),
            (work.saturating_sub(1), ROOMY.outputs),
            (0, ROOMY.outputs),
            (ROOMY.work, outputs.saturating_sub(1)),
            (ROOMY.work, 0),
        ];
        for cancel in 0..polls {
            compared += self.agree(ROOMY, Some(cancel), Breadth::Some);
            for (work, outputs) in tight {
                compared += self.agree(Limits { work, outputs }, Some(cancel), Breadth::Few);
            }
        }
        compared
    }
}

fn one() -> Plan<impl Chain<Input = Record, Error = Fault, Output = Hit>> {
    source::<Record, Fault>().then(Generate).expect("bind")
}

fn two() -> Plan<impl Chain<Input = Record, Error = Fault, Output = Hit>> {
    one().then(Repeat).expect("bind")
}

/// Every plan shape over one input. Returns the number of traces compared.
fn every_order(name: &str, data: &[Result<Record, Fault>]) -> usize {
    let mut compared = 0;
    macro_rules! run {
        ($prefix:expr, $full:expr, $limits:expr) => {{
            let limits: &[usize] = $limits;
            let (prefix, full) = ($prefix, $full);
            compared += Case {
                prefix: &prefix,
                full: &full,
                limits,
                data,
                name,
            }
            .sweep();
        }};
    }
    run!(one(), one(), &[]);
    for bound in [0, 1, 3, 5] {
        run!(one(), one().limit(bound).expect("bind"), &[bound]);
    }
    for (a, b) in [(3, 4), (4, 3), (3, 3), (0, 2)] {
        run!(
            one(),
            one().limit(a).expect("bind").limit(b).expect("bind"),
            &[a, b]
        );
    }
    run!(two(), two(), &[]);
    run!(two(), two().limit(2).expect("bind"), &[2]);
    run!(
        two(),
        two().limit(2).expect("bind").limit(2).expect("bind"),
        &[2, 2]
    );
    println!("{name}: {compared} committed traces equal the serial trace");
    compared
}

// One test per input, so the harness can run them side by side.
#[test]
fn every_worker_order_commits_the_serial_trace_on_mixed_records() {
    assert!(every_order("mixed", &mixed()) > 0);
}

#[test]
fn every_worker_order_commits_the_serial_trace_past_a_slow_record() {
    assert!(every_order("slow then fail", &slow_then_fail()) > 0);
}

#[test]
fn every_worker_order_commits_the_serial_trace_at_a_source_error() {
    assert!(every_order("broken", &broken()) > 0);
}

#[test]
fn every_worker_order_commits_the_serial_trace_on_clean_records() {
    assert!(every_order("clean", &clean()) > 0);
}

#[test]
fn every_worker_order_commits_the_serial_trace_with_no_records() {
    assert!(every_order("empty", &[]) > 0);
}

/// Three wrong policies agree under the schedule that never speculates. Each
/// is caught by name once another worker gets ahead.
#[test]
fn wrong_policies_are_rejected_on_named_schedules() {
    let late_first = Order::Ranked {
        rank: vec![3, 2, 1, 0],
        window: 4,
    };
    let slow = slow_then_fail();
    let mixed = mixed();
    let (prefix, limited) = (one(), one().limit(3).expect("bind"));
    let free = Case {
        prefix: &prefix,
        full: &prefix,
        limits: &[],
        data: &slow,
        name: "slow then fail",
    };
    let bound = Case {
        prefix: &prefix,
        full: &limited,
        limits: &[3],
        data: &mixed,
        name: "mixed",
    };
    let want = free.serial(ROOMY, 64, usize::MAX, None).0;
    let limit = bound.serial(ROOMY, 64, usize::MAX, None).0;
    // The serial answer: the slow record's row, two more, then the failure.
    assert!(matches!(want[0].event, Ok(Step::Output { record: 0, .. })));
    assert!(matches!(
        want[3].event,
        Err(Error {
            stage: 1,
            record: 2,
            ordinal: 0,
            failure: Failure::Host(Fault::Fail)
        })
    ));
    assert_eq!(
        (limit.len(), limit[3].event, limit[3].reads),
        (4, Ok(Step::Limit(2)), 3)
    );

    let early = (&late_first, "pull 0 event");
    free.reject(Policy::Arrival, &want, early, None);
    free.reject(Policy::FirstFault, &want, early, None);
    bound.reject(
        Policy::Physical,
        &limit,
        (&Order::Ready, "pull 0 reads"),
        None,
    );
    // One unit of lookahead is already an arrival: the third value closes
    // the limit before it is committed, even with no other worker running.
    let ready = (&Order::Ready, "pull 0 event");
    bound.reject(Policy::EagerLimit, &limit, ready, Some("pull 2 event"));
}

/// Speculation is real work. It is bounded by the window and never charged.
#[test]
fn speculative_work_is_counted_apart_from_the_answer() {
    let mixed = mixed();
    let (prefix, limited) = (one(), one().limit(1).expect("bind"));
    let case = Case {
        prefix: &prefix,
        full: &limited,
        limits: &[1],
        data: &mixed,
        name: "mixed",
    };
    let quiet = (64, usize::MAX, None);
    let serial = case.serial(ROOMY, 64, usize::MAX, None).0;
    let spent = ROOMY.work - serial.last().expect("terminal").remaining.work;
    // Two reads, an empty record's completion and the first value.
    assert_eq!((spent, serial.last().expect("terminal").reads), (4, 2));
    let (ready, all, _) = case.committed(Policy::Serial, &Order::Ready, ROOMY, quiet);
    assert_eq!(differ(&serial, &ready), None);
    // Every record was read and evaluated to its end or its failure.
    assert_eq!((all.started, all.ticks, all.ahead), (5, 17, 4));
    let (lazy, least, _) = case.committed(Policy::Serial, &Order::Lazy, ROOMY, quiet);
    assert_eq!(differ(&serial, &lazy), None);
    assert_eq!((least.started, least.ticks, least.ahead), (2, 4, 0));
    let narrow = Order::Ranked {
        rank: vec![4, 3, 2, 1, 0],
        window: 2,
    };
    let (two, some, _) = case.committed(Policy::Serial, &narrow, ROOMY, quiet);
    assert_eq!(differ(&serial, &two), None);
    assert!(some.started <= 3 && some.ahead == 1, "{some:?}");
    // The shipped merge reports the same exposure in its own account.
    let (trace, eager, paid, _) = case.shipped(&Order::Ready, 6, ROOMY, quiet);
    assert_eq!((differ(&serial, &trace), paid), (None, 2));
    let everything = Exposure {
        units: 17,
        opened: 5,
        waiting: 17,
        unused: 13,
    };
    assert_eq!(eager, everything);
    let (trace, frugal, paid, _) = case.shipped(&Order::Lazy, 1, ROOMY, quiet);
    assert_eq!((differ(&serial, &trace), paid), (None, 2));
    let nothing_spare = Exposure {
        units: 4,
        opened: 2,
        waiting: 1,
        unused: 0,
    };
    assert_eq!(frugal, nothing_spare);
}
