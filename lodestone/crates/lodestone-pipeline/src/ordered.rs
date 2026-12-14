//! Ordered commit of records evaluated out of order. Opt-in.
//!
//! A host may evaluate the records of a limit-free plan in any order with
//! [`Worker`]s it schedules itself. This module starts no thread. A
//! [`Merge`] replays the workers' units in record order and charges exactly
//! what [`Run::pull`] would have charged, so results, origins, logical
//! counts, remaining caps and the first error match the serial run for the
//! same pull sequence. Work a worker did that the serial run would never
//! reach is physical: it is bounded by the caller's storage and reported by
//! [`Merge::physical`], never charged to the answer and never free.
//!
//! Limits count at commit, so they follow every host stage. A stage must
//! treat each input independently for its records to be evaluated apart.
//!
//! A merge borrows its plan and input and issues every worker itself, one
//! per record. Units carry the merge's run number, so a unit made for
//! another plan, input or run is refused. A worker that is lost cannot be
//! replaced: [`Merge::cancel`] the run and start another.
//!
//! A worker asked to stop hands over one last unit that says where. The
//! merge reports it in record order as the serial run would: at that
//! stage, record and ordinal, charged if the step had begun. The
//! consumer's own stop request still comes first at every commit.
use super::{Chain, Error, Failure, Limits, MAX_STAGES, Operator, Plan, Run, Step};
use std::num::NonZeroUsize;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Run numbers issued so far in this process.
static RUNS: AtomicUsize = AtomicUsize::new(0);

/// The next unused number. None once every number is spent. Never wraps.
fn allocate(counter: &AtomicUsize) -> Option<usize> {
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
            next.checked_add(1)
        })
        .ok()
}

/// What one unit did.
#[derive(Debug)]
enum Effect<T, E> {
    /// Charged progress with nothing published.
    Progress,
    Emit(T),
    Fail(Failure<E>),
    /// The worker was asked to stop at this stage. `charged` when the
    /// request arrived inside a step, which the serial run pays for.
    /// Otherwise a marker, never charged.
    Stopped {
        charged: bool,
    },
    /// The record is exhausted. A marker, never charged.
    End,
}

/// One charged unit of one record's evaluation, or its end marker. Only a
/// [`Worker`] makes one, and it cannot be copied. Offer each to the merge
/// that issued the worker, in the order made.
#[derive(Debug)]
pub struct Unit<T, E> {
    /// The merge this unit was made for.
    run: usize,
    record: usize,
    sequence: usize,
    stage: usize,
    /// The stage's logical count rose.
    passed: bool,
    effect: Effect<T, E>,
}

impl<T, E> Unit<T, E> {
    /// Source position this unit belongs to.
    #[must_use]
    pub const fn record(&self) -> usize {
        self.record
    }
}

/// The units of one plan.
type Piece<C> = Unit<<C as Chain>::Output, <C as Chain>::Error>;

#[derive(Debug)]
pub enum Tick<T, E> {
    Unit(Unit<T, E>),
    /// Every unit and the last marker have been handed over.
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The plan contains a limit. Workers evaluate a limit-free plan.
    Limit,
    /// The plan and its sink limits exceed [`MAX_STAGES`].
    Stages,
    /// The storage cannot hold one unit for each record of the window.
    Storage,
    /// This process has no run number left to tell merges apart.
    Runs,
    /// The merge has ended. Stop the workers.
    Closed,
    /// The record is behind the commit point or beyond the window.
    Outside,
    /// The record's one worker has already been issued.
    Issued,
    /// The unit was made for another merge.
    Foreign,
    /// Not the next unit of its record, or its record already ended.
    Order,
    /// No evaluation of this plan produces such a unit.
    Shape,
    /// The record's share of the storage is full. Wait for a commit.
    Full,
}

enum Phase {
    Live,
    /// The last unit also reached the end. The marker is owed.
    Ending,
    Over,
}

/// Evaluates one record of a limit-free plan, one charged unit per tick.
/// Issued by [`Merge::worker`]. It cannot be copied or reissued.
pub struct Worker<'a, C: Chain> {
    run: Run<'a, C>,
    merge: usize,
    record: usize,
    sequence: usize,
    phase: Phase,
}

fn limits<C: Chain>(plan: &Plan<C>) -> usize {
    let mut limits = 0;
    plan.explain(|op| limits += usize::from(matches!(op, Operator::Limit(_))));
    limits
}

impl<C: Chain> Plan<C> {
    /// Commit the records of `input` in order, however their workers are
    /// scheduled, applying `limits` after the last host stage and `caps`
    /// to the whole answer.
    ///
    /// `W` records may be evaluated ahead of the commit point. Each keeps
    /// at most `storage.len() / W` units waiting.
    ///
    /// # Errors
    /// Refuse a plan with a limit, more than [`MAX_STAGES`] operators,
    /// storage smaller than one unit for each record of the window, or a
    /// process that has spent every run number.
    pub fn merge<'a, 's, const W: usize>(
        &'a self,
        input: &'a [Result<C::Input, C::Error>],
        limits: &[usize],
        storage: &'s mut [Option<Piece<C>>],
        caps: Limits,
    ) -> Result<Merge<'a, 's, C, W>, Refused> {
        self.merge_as(&RUNS, input, limits, storage, caps)
    }

    fn merge_as<'a, 's, const W: usize>(
        &'a self,
        runs: &AtomicUsize,
        input: &'a [Result<C::Input, C::Error>],
        limits: &[usize],
        storage: &'s mut [Option<Piece<C>>],
        caps: Limits,
    ) -> Result<Merge<'a, 's, C, W>, Refused> {
        if self::limits(self) != 0 {
            return Err(Refused::Limit);
        }
        let len = self.len + limits.len();
        if len > MAX_STAGES {
            return Err(Refused::Stages);
        }
        if W == 0 || storage.len() < W {
            return Err(Refused::Storage);
        }
        let run = allocate(runs).ok_or(Refused::Runs)?;
        let mut bounds = [0; MAX_STAGES];
        bounds[..limits.len()].copy_from_slice(limits);
        Ok(Merge {
            plan: self,
            input,
            run,
            depth: storage.len() / W,
            store: storage,
            lanes: [Lane::EMPTY; W],
            frontier: 0,
            fresh: true,
            hosts: self.len - 1,
            bounds,
            len,
            reads: 0,
            ordinal: 0,
            passed: [0; MAX_STAGES],
            remaining: caps,
            closed: false,
            physical: Physical::default(),
            held: 0,
            quantum: None,
        })
    }
}

impl<C: Chain> Worker<'_, C> {
    /// Evaluate at most one unit. `cancelled` is asked before the unit is
    /// charged and reaches the stage inside its step. It is not asked
    /// about publication: only the merge publishes. A stop request ends
    /// the worker with one last unit that carries the place.
    pub fn tick(&mut self, cancelled: impl FnMut() -> bool) -> Tick<C::Output, C::Error> {
        match self.phase {
            Phase::Live => (),
            Phase::Ending => {
                self.phase = Phase::Over;
                return Tick::Unit(self.unit(0, false, Effect::End));
            }
            Phase::Over => return Tick::Over,
        }
        let before = self.run.account.passed;
        let (step, charged) = self.run.turn(NonZeroUsize::MIN, cancelled, false);
        let effect = match step {
            Ok(Step::Yield) => Effect::Progress,
            Ok(Step::Output { value, .. }) => Effect::Emit(value),
            Ok(Step::End) => {
                self.phase = if charged.is_some() {
                    Phase::Ending
                } else {
                    Phase::Over
                };
                Effect::Progress
            }
            Err(Error {
                failure: failure @ (Failure::Source(_) | Failure::Host(_)),
                ..
            }) => {
                self.phase = Phase::Over;
                Effect::Fail(failure)
            }
            Err(Error {
                failure: Failure::Cancelled,
                stage,
                ..
            }) => {
                self.phase = Phase::Over;
                let charged = charged.is_some();
                return Tick::Unit(self.unit(stage, false, Effect::Stopped { charged }));
            }
            // A worker has no limit and no cap of its own to reach.
            Ok(Step::Limit(_) | Step::Closed) | Err(_) => {
                self.phase = Phase::Over;
                return Tick::Over;
            }
        };
        let Some(stage) = charged else {
            return Tick::Unit(self.unit(0, false, Effect::End));
        };
        let passed = self.run.account.passed[stage] > before[stage];
        Tick::Unit(self.unit(stage, passed, effect))
    }

    const fn unit(
        &mut self,
        stage: usize,
        passed: bool,
        effect: Effect<C::Output, C::Error>,
    ) -> Unit<C::Output, C::Error> {
        self.sequence += 1;
        Unit {
            run: self.merge,
            record: self.record,
            sequence: self.sequence - 1,
            stage,
            passed,
            effect,
        }
    }
}

/// One record's share of the storage, used as a ring.
#[derive(Clone, Copy)]
struct Lane {
    head: usize,
    held: usize,
    /// Sequence number of the next unit to accept.
    next: usize,
    ended: bool,
    /// The record's one worker has been handed out.
    issued: bool,
    /// The worker was asked to stop before charging a unit of this stage.
    stopped: Option<usize>,
}

impl Lane {
    const EMPTY: Self = Self {
        head: 0,
        held: 0,
        next: 0,
        ended: false,
        issued: false,
        stopped: None,
    };
}

/// Work the workers did, whether or not the answer needed it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Physical {
    /// Charged units accepted from workers.
    pub units: usize,
    /// Records whose first unit was accepted.
    pub opened: usize,
    /// Most units waiting at once.
    pub waiting: usize,
    /// Accepted units discarded at the end without being charged.
    pub unused: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Pulled<T> {
    Step(Step<T>),
    /// The next unit of `record` has not been offered. Offer it, then pull
    /// again. That pull resumes this one with its unspent grant, so a wait
    /// never moves a yield.
    Wait {
        record: usize,
    },
}

/// The ordered, charged view of the workers' units. See the module notes.
pub struct Merge<'a, 's, C: Chain, const W: usize> {
    plan: &'a Plan<C>,
    input: &'a [Result<C::Input, C::Error>],
    /// Stamped on every worker and unit this merge issues.
    run: usize,
    store: &'s mut [Option<Piece<C>>],
    depth: usize,
    lanes: [Lane; W],
    /// The record being committed.
    frontier: usize,
    /// No unit of the frontier record has been charged yet.
    fresh: bool,
    hosts: usize,
    bounds: [usize; MAX_STAGES],
    len: usize,
    reads: usize,
    ordinal: usize,
    passed: [usize; MAX_STAGES],
    remaining: Limits,
    closed: bool,
    physical: Physical,
    held: usize,
    /// Unspent grant of a pull that is waiting for a unit.
    quantum: Option<usize>,
}

impl<'a, C: Chain, const W: usize> Merge<'a, '_, C, W> {
    /// Source requests the answer has paid for, including a failed one.
    #[must_use]
    pub const fn reads(&self) -> usize {
        self.reads
    }

    /// Committed outputs at each logical operator, limits last.
    #[must_use]
    pub fn passed(&self) -> &[usize] {
        &self.passed[..self.len]
    }

    #[must_use]
    pub const fn remaining(&self) -> Limits {
        self.remaining
    }

    #[must_use]
    pub const fn physical(&self) -> Physical {
        self.physical
    }

    /// The logical plan this merge answers for: the plan, then its limits.
    /// The window and the storage are physical and appear nowhere here.
    pub fn explain(&self, mut visit: impl FnMut(Operator)) {
        self.plan.explain(&mut visit);
        for &bound in &self.bounds[..self.len - 1 - self.hosts] {
            visit(Operator::Limit(bound));
        }
    }

    /// Issue the one worker that evaluates `record`. There is no second.
    ///
    /// # Errors
    /// Refuse after the end, outside the window, or when the record's
    /// worker was already issued. Nothing is evaluated on a refusal.
    pub fn worker(&mut self, record: usize) -> Result<Worker<'a, C>, Refused> {
        if self.closed {
            return Err(Refused::Closed);
        }
        if !self.wanted().contains(&record) {
            return Err(Refused::Outside);
        }
        let lane = &mut self.lanes[record % W];
        if lane.issued {
            return Err(Refused::Issued);
        }
        lane.issued = true;
        // The merge applies the caller's caps when it commits.
        let free = Limits {
            work: usize::MAX,
            outputs: usize::MAX,
        };
        Ok(Worker {
            run: self.plan.run(&self.input[record..=record], free),
            merge: self.run,
            record,
            sequence: 0,
            phase: Phase::Live,
        })
    }

    /// End the run without an answer, as a host must when a worker is
    /// lost. Waiting units are discarded and counted. Later pulls report
    /// `Closed`. Nothing more is charged.
    pub fn cancel(&mut self) {
        self.close();
    }

    fn close(&mut self) {
        self.closed = true;
        self.quantum = None;
        for slot in self.store.iter_mut() {
            self.physical.unused += usize::from(slot.take().is_some());
        }
        self.held = 0;
    }

    /// Whether some evaluation of this plan could produce `unit`.
    fn shaped(&self, unit: &Piece<C>) -> bool {
        let first = unit.sequence == 0;
        let read = unit.stage == 0;
        let host = (1..=self.hosts).contains(&unit.stage);
        // Only the final stage publishes. Its count never rises without a value.
        let last = unit.stage == self.hosts;
        match unit.effect {
            Effect::End => !first,
            Effect::Progress if first => read && unit.passed && !last,
            Effect::Progress => host && !(last && unit.passed),
            Effect::Emit(_) => first == read && last && unit.passed,
            Effect::Fail(Failure::Source(_)) => first && read,
            Effect::Fail(Failure::Host(_)) => !first && host,
            Effect::Fail(_) => false,
            // Only a host stage is asked inside a step. Any unit may be
            // refused before it starts: the read first, a host stage after.
            Effect::Stopped { charged: true } => !first && host && !unit.passed,
            Effect::Stopped { charged: false } => first == read && (read || host) && !unit.passed,
        }
    }

    /// Records a worker may evaluate now. Empty once the merge has ended.
    #[must_use]
    pub fn wanted(&self) -> Range<usize> {
        if self.closed {
            return 0..0;
        }
        self.frontier..self.input.len().min(self.frontier.saturating_add(W))
    }

    /// Units of `record` that can be offered before a commit makes room.
    #[must_use]
    pub fn room(&self, record: usize) -> usize {
        let lane = self.lanes[record % W];
        if !self.wanted().contains(&record) || lane.ended {
            return 0;
        }
        self.depth - lane.held
    }

    /// Accept the next unit of its record.
    ///
    /// # Errors
    /// Return the unit with the reason. Only [`Refused::Full`] can succeed
    /// later.
    pub fn offer(&mut self, unit: Piece<C>) -> Result<(), (Refused, Piece<C>)> {
        if unit.run != self.run {
            return Err((Refused::Foreign, unit));
        }
        if self.closed {
            return Err((Refused::Closed, unit));
        }
        if !self.wanted().contains(&unit.record) {
            return Err((Refused::Outside, unit));
        }
        let at = unit.record % W;
        let lane = self.lanes[at];
        if lane.ended || unit.sequence != lane.next {
            return Err((Refused::Order, unit));
        }
        if !self.shaped(&unit) {
            return Err((Refused::Shape, unit));
        }
        let lane = &mut self.lanes[at];
        match unit.effect {
            // Markers end the record and take no room.
            Effect::End => {
                lane.ended = true;
                return Ok(());
            }
            Effect::Stopped { charged: false } => {
                lane.ended = true;
                lane.stopped = Some(unit.stage);
                return Ok(());
            }
            _ => (),
        }
        if lane.held == self.depth {
            return Err((Refused::Full, unit));
        }
        lane.ended = matches!(unit.effect, Effect::Fail(_) | Effect::Stopped { .. });
        self.physical.units += 1;
        self.physical.opened += usize::from(lane.next == 0);
        self.store[at * self.depth + (lane.head + lane.held) % self.depth] = Some(unit);
        lane.held += 1;
        lane.next += 1;
        self.held += 1;
        self.physical.waiting = self.physical.waiting.max(self.held);
        Ok(())
    }

    /// The most downstream limit that has met its bound.
    fn full(&self) -> Option<usize> {
        let first = 1 + self.hosts;
        (first..self.len)
            .rev()
            .find(|&index| self.passed[index] >= self.bounds[index - first])
    }

    /// Request at most one result. Every pull, count, cap and error is the
    /// serial one for the same sequence of grants. A starved pull waits
    /// without a cancellation check and ignores the grant of the pull that
    /// resumes it.
    ///
    /// # Errors
    /// The first error in record order ends the merge and discards every
    /// waiting unit.
    pub fn pull(
        &mut self,
        grant: NonZeroUsize,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Pulled<C::Output>, Error<C::Error>> {
        if self.closed {
            return Ok(Pulled::Step(Step::Closed));
        }
        let mut grant = self.quantum.take().unwrap_or_else(|| grant.get());
        let result = loop {
            if let Some(index) = self.full() {
                break Ok(Step::Limit(index));
            }
            let record = self.frontier;
            if record == self.input.len() {
                break Ok(Step::End);
            }
            let lane = &mut self.lanes[record % W];
            let at = (record % W) * self.depth + lane.head;
            let waiting = self.store[at].as_ref().map(|unit| unit.stage);
            let Some(stage) = waiting.or(lane.stopped) else {
                if !lane.ended {
                    self.quantum = Some(grant);
                    return Ok(Pulled::Wait { record });
                }
                // A finished record costs nothing more.
                *lane = Lane::EMPTY;
                self.frontier += 1;
                self.fresh = true;
                continue;
            };
            if self.fresh {
                self.ordinal = 0;
            }
            let error = |ordinal, failure| Error {
                stage,
                record,
                ordinal,
                failure,
            };
            if grant == 0 {
                return Ok(Pulled::Step(Step::Yield));
            }
            if waiting.is_none() {
                // The worker was refused this unit before it was charged,
                // where the serial run asks. Nothing is paid.
                break Err(error(self.ordinal, Failure::Cancelled));
            }
            if cancelled() {
                break Err(error(self.ordinal, Failure::Cancelled));
            }
            if self.remaining.work == 0 {
                break Err(error(self.ordinal, Failure::Work));
            }
            grant -= 1;
            self.remaining.work -= 1;
            self.fresh = false;
            self.reads += usize::from(stage == 0);
            lane.head = (lane.head + 1) % self.depth;
            lane.held -= 1;
            self.held -= 1;
            let Some(unit) = self.store[at].take() else {
                continue;
            };
            let value = match unit.effect {
                Effect::Fail(failure) => break Err(error(self.ordinal, failure)),
                Effect::Stopped { .. } => break Err(error(self.ordinal, Failure::Cancelled)),
                Effect::Emit(value) => value,
                Effect::Progress | Effect::End => {
                    self.passed[stage] += usize::from(unit.passed);
                    continue;
                }
            };
            self.passed[stage] += 1;
            for limit in &mut self.passed[1 + self.hosts..self.len] {
                *limit += 1;
            }
            let refusal = |ordinal, failure| Error {
                stage: self.len - 1,
                record,
                ordinal,
                failure,
            };
            if cancelled() {
                break Err(refusal(self.ordinal, Failure::Cancelled));
            }
            if self.remaining.outputs == 0 {
                break Err(refusal(self.ordinal, Failure::Outputs));
            }
            self.remaining.outputs -= 1;
            self.ordinal += 1;
            return Ok(Pulled::Step(Step::Output {
                record,
                ordinal: self.ordinal - 1,
                value,
            }));
        };
        self.close();
        result.map(Pulled::Step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, Stage, source};

    const CAPS: Limits = Limits {
        work: 64,
        outputs: 64,
    };

    /// Emits its input once.
    struct Echo;

    impl Stage<u8, ()> for Echo {
        type Output = u8;
        type State = Option<u8>;
        const NAME: &'static str = "echo";
        const VERSION: u32 = 1;

        fn start(&self, input: u8) -> Self::State {
            Some(input)
        }

        fn step(
            &self,
            state: &mut Self::State,
            _: &mut dyn FnMut() -> bool,
        ) -> Result<Action<u8>, ()> {
            Ok(state.take().map_or(Action::Done, Action::Emit))
        }
    }

    #[test]
    fn run_numbers_end_without_wrapping() {
        let runs = AtomicUsize::new(usize::MAX - 1);
        assert_eq!(allocate(&runs), Some(usize::MAX - 1));
        assert_eq!(allocate(&runs), None);
        assert_eq!(allocate(&runs), None);
        assert_eq!(runs.load(Ordering::Relaxed), usize::MAX);
        let plan = source::<u8, ()>();
        let input = [Ok(1)];
        let mut storage = [const { None }; 1];
        let spent = plan.merge_as::<1>(&runs, &input, &[], &mut storage, CAPS);
        assert_eq!(spent.err(), Some(Refused::Runs));
    }

    #[test]
    fn merges_take_distinct_run_numbers_in_order() {
        let runs = AtomicUsize::new(7);
        let plan = source::<u8, ()>();
        let input = [Ok(1)];
        let (mut one, mut two) = ([const { None }; 1], [const { None }; 1]);
        let first = plan.merge_as::<1>(&runs, &input, &[], &mut one, CAPS);
        let second = plan.merge_as::<1>(&runs, &input, &[], &mut two, CAPS);
        let numbers = (first.map(|m| m.run).ok(), second.map(|m| m.run).ok());
        assert_eq!(numbers, (Some(7), Some(8)));
    }

    /// A stop no worker could report is refused like any other forgery. The
    /// one a worker does report costs nothing and ends the run in place.
    #[test]
    fn a_stop_no_worker_reports_is_refused() {
        let runs = AtomicUsize::new(0);
        let plan = source::<u8, ()>().then(Echo).expect("bind");
        let input = [Ok(1)];
        let mut storage = [const { None }; 4];
        let mut merge = plan
            .merge_as::<1>(&runs, &input, &[], &mut storage, CAPS)
            .expect("merge");
        let run = merge.run;
        let stop = |sequence, stage, passed, charged| Unit {
            run,
            record: 0,
            sequence,
            stage,
            passed,
            effect: Effect::<u8, ()>::Stopped { charged },
        };
        let shape = |merge: &mut Merge<'_, '_, _, 1>, unit| {
            let refused = merge.offer(unit).map_err(|(why, _)| why);
            assert_eq!(refused, Err(Refused::Shape));
        };
        // Inside the read, before a stage nothing has fed, or counted.
        shape(&mut merge, stop(0, 0, false, true));
        shape(&mut merge, stop(0, 1, false, false));
        shape(&mut merge, stop(0, 0, true, false));
        let read = Unit {
            passed: true,
            effect: Effect::Progress,
            ..stop(0, 0, false, false)
        };
        assert!(merge.offer(read).is_ok());
        // At a second read, past the plan, or counted.
        shape(&mut merge, stop(1, 0, false, false));
        shape(&mut merge, stop(1, 0, false, true));
        shape(&mut merge, stop(1, 2, false, true));
        shape(&mut merge, stop(1, 2, false, false));
        shape(&mut merge, stop(1, 1, true, true));
        shape(&mut merge, stop(1, 1, true, false));
        assert_eq!((merge.physical().units, merge.room(0)), (1, 3));
        // Before the host stage, as a worker reports it: a marker.
        assert!(merge.offer(stop(1, 1, false, false)).is_ok());
        assert_eq!((merge.physical().units, merge.room(0)), (1, 0));
        let stopped = Error {
            stage: 1,
            record: 0,
            ordinal: 0,
            failure: Failure::Cancelled,
        };
        assert_eq!(merge.pull(NonZeroUsize::MAX, || false), Err(stopped));
        assert_eq!((merge.reads(), merge.remaining().work), (1, 63));
    }

    /// With two host stages the first unit is still the read, whatever it
    /// claims to have counted.
    #[test]
    fn the_first_unit_of_a_longer_plan_is_its_read() {
        let runs = AtomicUsize::new(0);
        let plan = source::<u8, ()>()
            .then(Echo)
            .expect("bind")
            .then(Echo)
            .expect("bind");
        let input = [Ok(1)];
        let mut storage = [const { None }; 4];
        let mut merge = plan
            .merge_as::<1>(&runs, &input, &[], &mut storage, CAPS)
            .expect("merge");
        let middle = Unit {
            run: merge.run,
            record: 0,
            sequence: 0,
            stage: 1,
            passed: true,
            effect: Effect::Progress,
        };
        assert!(matches!(merge.offer(middle), Err((Refused::Shape, _))));
        assert_eq!(merge.physical(), Physical::default());
        // The same unit is what the first stage makes after the read.
        let read = Unit {
            stage: 0,
            ..middle_like(merge.run, 0)
        };
        assert!(merge.offer(read).is_ok());
        assert!(merge.offer(middle_like(merge.run, 1)).is_ok());
        assert_eq!(merge.physical().units, 2);
    }

    fn middle_like(run: usize, sequence: usize) -> Unit<u8, ()> {
        Unit {
            run,
            record: 0,
            sequence,
            stage: 1,
            passed: true,
            effect: Effect::Progress,
        }
    }

    /// No constructor outside this module can make these. The merge still
    /// refuses each one and keeps its accounts.
    #[test]
    fn a_unit_no_evaluation_makes_is_refused_without_effect() {
        let runs = AtomicUsize::new(0);
        let plan = source::<u8, ()>().then(Echo).expect("bind");
        let input = [Ok(1), Ok(2)];
        let mut storage = [const { None }; 8];
        let mut merge = plan
            .merge_as::<1>(&runs, &input, &[], &mut storage, CAPS)
            .expect("merge");
        let run = merge.run;
        let forge = |record, sequence, stage, passed, effect| Unit {
            run,
            record,
            sequence,
            stage,
            passed,
            effect,
        };
        let shape = |merge: &mut Merge<'_, '_, _, 1>, unit| {
            let refused = merge.offer(unit).map_err(|(why, _)| why);
            assert_eq!(refused, Err(Refused::Shape));
        };
        // Only a read comes first.
        shape(&mut merge, forge(0, 0, 1, false, Effect::Progress));
        shape(&mut merge, forge(0, 0, 0, true, Effect::Emit(9)));
        shape(&mut merge, forge(0, 0, 1, true, Effect::Emit(9)));
        shape(
            &mut merge,
            forge(0, 0, 0, false, Effect::Fail(Failure::Host(()))),
        );
        shape(
            &mut merge,
            forge(0, 0, 0, false, Effect::Fail(Failure::Work)),
        );
        shape(&mut merge, forge(0, 0, 0, false, Effect::End));
        // A read that counted nothing.
        shape(&mut merge, forge(0, 0, 0, false, Effect::Progress));
        assert_eq!(merge.physical(), Physical::default());
        assert!(merge.offer(forge(0, 0, 0, true, Effect::Progress)).is_ok());
        // No second read, no stage beyond the plan, no uncounted emission,
        // no source failure after the read and no safety stop as a result.
        shape(&mut merge, forge(0, 1, 0, true, Effect::Progress));
        shape(&mut merge, forge(0, 1, 2, false, Effect::Progress));
        shape(&mut merge, forge(0, 1, 2, true, Effect::Emit(9)));
        shape(&mut merge, forge(0, 1, 1, false, Effect::Emit(9)));
        // The final stage counted a value it did not publish.
        shape(&mut merge, forge(0, 1, 1, true, Effect::Progress));
        shape(
            &mut merge,
            forge(0, 1, 1, false, Effect::Fail(Failure::Source(()))),
        );
        shape(
            &mut merge,
            forge(0, 1, 1, false, Effect::Fail(Failure::Cancelled)),
        );
        shape(
            &mut merge,
            forge(0, 1, 1, false, Effect::Fail(Failure::Outputs)),
        );
        assert_eq!(merge.physical().units, 1);
        let outside = merge.offer(forge(1, 0, 0, true, Effect::Progress));
        assert!(matches!(outside, Err((Refused::Outside, _))));
        let foreign = Unit {
            run: run + 1,
            ..forge(0, 1, 1, true, Effect::Emit(9))
        };
        assert!(matches!(merge.offer(foreign), Err((Refused::Foreign, _))));
        // The shapes an evaluation does make are accepted and committed.
        assert!(merge.offer(forge(0, 1, 1, true, Effect::Emit(9))).is_ok());
        assert!(merge.offer(forge(0, 2, 1, false, Effect::Progress)).is_ok());
        assert!(merge.offer(forge(0, 3, 0, false, Effect::End)).is_ok());
        let output = Step::Output {
            record: 0,
            ordinal: 0,
            value: 9,
        };
        assert_eq!(
            merge.pull(NonZeroUsize::MAX, || false),
            Ok(Pulled::Step(output))
        );
        // The record is committed. Nothing of it is wanted again.
        assert_eq!(
            merge.pull(NonZeroUsize::MAX, || false),
            Ok(Pulled::Wait { record: 1 })
        );
        let behind = merge.offer(forge(0, 4, 1, false, Effect::Progress));
        assert!(matches!(behind, Err((Refused::Outside, _))));
        assert_eq!((merge.reads(), merge.remaining().work), (1, 61));
        assert_eq!((merge.physical().units, merge.physical().unused), (3, 0));
    }
}
