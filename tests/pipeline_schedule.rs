//! The example's jq and regex stages through the ordered merge. Every
//! schedule commits the serial trace of the example plan. Work the answer
//! never needed is counted apart, with the offers a full store paused and
//! the offers an ended run returned.
#[path = "../examples/pipeline/binding.rs"]
mod binding;
#[path = "../examples/pipeline/host.rs"]
mod host;

use binding::Expression;
use host::{Fault, Hit};
use lodestone_jq::Query;
use lodestone_json::{Error as Json, ParseError};
use lodestone_pipeline::ordered::{Merge, Physical, Pulled, Refused, Tick, Unit, Worker};
use lodestone_pipeline::{Chain, Error, Failure, Limits, Operator, Plan, Run, Step, source};
use lodestone_regex::Regex;
use std::num::NonZeroUsize;

const FILTER: &str = ".content";
const PATTERN: &str = "(?<=id=)[0-9]{4}(?=;)";

/// A hit, a record without the field, two hits with one escaped, a complete
/// value followed by a stray byte, and a hit no serial run reaches.
const RECORDS: [&[u8]; 5] = [
    br#"{"content":"id=1111;"}"#,
    br#"{"other":"id=2222;"}"#,
    br#"{"content":"id=3333;id=\u0034444;"}"#,
    br#"{"content":"id=5555;"}!"#,
    br#"{"content":"id=6666;"}"#,
];

const CAPS: Limits = Limits {
    work: 1024,
    outputs: 8,
};
const UNIT: NonZeroUsize = NonZeroUsize::MIN;
const LARGE: NonZeroUsize = NonZeroUsize::MAX;
const ALL: usize = usize::MAX;

type Piece = Unit<Hit, Fault>;
type Event = Result<Step<Hit>, Error<Fault>>;

/// The example plan without its limit. The merge applies the limit at commit.
fn prefix<'a>(
    query: &Query<'_>,
    regex: &Regex,
) -> Plan<impl Chain<Input = &'a [u8], Output = Hit, Error = Fault>> {
    source()
        .then(host::Select(query))
        .expect("jq binds")
        .then(host::Matches(regex))
        .expect("matches binds")
}

/// Everything a caller can observe at one pull.
#[derive(Debug, PartialEq, Eq)]
struct Seen {
    event: Event,
    reads: usize,
    passed: Vec<usize>,
    remaining: Limits,
}

/// When the caller's stop request turns true. It stays true.
#[derive(Clone, Copy, Debug)]
enum Stop {
    Never,
    /// Raised between pulls, before this pull.
    Before(usize),
    /// Raised at this poll of this pull.
    At {
        pull: usize,
        poll: usize,
    },
    /// Raised at this poll of the whole run, counted from one.
    Poll(usize),
}

trait Pulls {
    fn pull(&mut self, grant: NonZeroUsize, stop: &mut dyn FnMut() -> bool) -> Event;
    fn account(&self) -> (usize, Vec<usize>, Limits);
}

impl<C: Chain<Output = Hit, Error = Fault>> Pulls for Run<'_, C> {
    fn pull(&mut self, grant: NonZeroUsize, stop: &mut dyn FnMut() -> bool) -> Event {
        Run::pull(self, grant, stop)
    }
    fn account(&self) -> (usize, Vec<usize>, Limits) {
        (self.reads(), self.passed().to_vec(), self.remaining())
    }
}

/// Pull until `demand` outputs or a terminal result. Returns the trace and
/// the number of stop polls in each pull.
fn observe(
    run: &mut dyn Pulls,
    grant: NonZeroUsize,
    demand: usize,
    stop: Stop,
) -> (Vec<Seen>, Vec<usize>) {
    let (mut trace, mut polls) = (Vec::new(), Vec::new());
    let (mut outputs, mut total) = (0, 0);
    while outputs < demand {
        let index = trace.len();
        assert!(index < 4096, "no terminal result");
        let mut asked = 0;
        let event = run.pull(grant, &mut || {
            asked += 1;
            total += 1;
            match stop {
                Stop::Never => false,
                Stop::Poll(raised) => total >= raised,
                Stop::Before(pull) => index >= pull,
                Stop::At { pull, poll } => index > pull || (index == pull && asked >= poll),
            }
        });
        polls.push(asked);
        let terminal = !matches!(event, Ok(Step::Output { .. } | Step::Yield));
        outputs += usize::from(matches!(event, Ok(Step::Output { .. })));
        let (reads, passed, remaining) = run.account();
        trace.push(Seen {
            event,
            reads,
            passed,
            remaining,
        });
        if terminal {
            break;
        }
    }
    (trace, polls)
}

fn serial<C: Chain<Output = Hit, Error = Fault>>(
    plan: &Plan<C>,
    input: &[Result<C::Input, Fault>],
    caps: Limits,
    (grant, demand, stop): (NonZeroUsize, usize, Stop),
) -> (Vec<Seen>, Vec<usize>) {
    observe(&mut plan.run(input, caps), grant, demand, stop)
}

/// Charged units of evaluating one record alone, to its end or its failure.
fn cost<C: Chain<Output = Hit, Error = Fault>>(
    prefix: &Plan<C>,
    record: &Result<C::Input, Fault>,
) -> usize {
    let free = Limits {
        work: usize::MAX,
        outputs: usize::MAX,
    };
    let mut run = prefix.run(std::slice::from_ref(record), free);
    while matches!(
        run.pull(LARGE, || false),
        Ok(Step::Output { .. } | Step::Yield)
    ) {}
    usize::MAX - run.remaining().work
}

/// Which worker moves when the merge waits.
#[derive(Clone, Debug)]
enum Order {
    /// Only the awaited record, one unit.
    Lazy,
    /// Every wanted record as far as it can go, before every pull.
    Eager,
    /// The movable record of best rank, as far as it can go.
    Ranked(Vec<usize>),
    /// A movable record chosen by a seeded sequence, one unit.
    Mixed(u64),
}

struct Hand<'a, C: Chain> {
    worker: Worker<'a, C>,
    /// A unit the merge had no room for. Offered again before new work.
    parked: Option<Piece>,
    over: bool,
    ticks: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Offers {
    /// Charged units the workers made.
    made: usize,
    /// Units refused for lack of room and offered again later.
    paused: usize,
    /// Units handed back because the run had ended.
    rejected: usize,
}

/// A host that owns the workers and feeds the merge under one order.
struct Host<'a, 's, C: Chain<Output = Hit, Error = Fault>, const W: usize> {
    merge: Merge<'a, 's, C, W>,
    hands: Vec<Option<Hand<'a, C>>>,
    order: Order,
    offers: Offers,
    block: Option<usize>,
    pulled: usize,
    halt: Option<(usize, usize, usize)>,
}

impl<C: Chain<Output = Hit, Error = Fault>, const W: usize> Host<'_, '_, C, W> {
    /// Whether `record` can make or hand over a unit now.
    fn movable(&self, record: usize) -> bool {
        self.hands[record]
            .as_ref()
            .is_none_or(|hand| !hand.over && (hand.parked.is_none() || self.merge.room(record) > 0))
    }

    /// One step of one worker. True when the merge accepted something.
    fn push(&mut self, record: usize) -> bool {
        if !self.merge.wanted().contains(&record) {
            return false;
        }
        let hand = self.hands[record].get_or_insert_with(|| Hand {
            worker: self.merge.worker(record).expect("one worker a record"),
            parked: None,
            over: false,
            ticks: 0,
        });
        if hand.over || (hand.parked.is_some() && self.merge.room(record) == 0) {
            return false;
        }
        let (piece, fresh) = if let Some(piece) = hand.parked.take() {
            (piece, false)
        } else {
            let halt = self
                .halt
                .filter(|&(halted, tick, _)| (halted, tick) == (record, hand.ticks));
            let mut asked = 0;
            let ticked = hand.worker.tick(|| {
                asked += 1;
                halt.is_some_and(|(_, _, poll)| asked >= poll)
            });
            hand.ticks += 1;
            match ticked {
                Tick::Unit(piece) => (piece, true),
                Tick::Over => {
                    hand.over = true;
                    return false;
                }
            }
        };
        let before = self.merge.physical().units;
        match self.merge.offer(piece) {
            Ok(()) => {
                // The end marker is accepted and is not a unit.
                self.offers.made += usize::from(fresh) * (self.merge.physical().units - before);
                true
            }
            Err((Refused::Full, piece)) => {
                assert!(fresh, "room was checked before the second offer");
                self.offers.made += 1;
                self.offers.paused += 1;
                hand.parked = Some(piece);
                false
            }
            Err((why, _)) => panic!("record {record} refused: {why:?}"),
        }
    }

    fn fill(&mut self) {
        for record in self.merge.wanted() {
            while self.push(record) {}
        }
    }

    fn feed(&mut self, awaited: usize) {
        let movable = self
            .merge
            .wanted()
            .filter(|&record| self.movable(record))
            .collect::<Vec<_>>();
        assert!(
            movable.contains(&awaited),
            "the merge waits on a record that cannot move"
        );
        let (record, far) = match &mut self.order {
            Order::Lazy => (awaited, false),
            Order::Eager => return self.fill(),
            Order::Ranked(rank) => {
                let best = movable.iter().copied().min_by_key(|&record| rank[record]);
                (best.expect("the awaited record"), true)
            }
            Order::Mixed(seed) => {
                *seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let pick = usize::try_from(*seed >> 33).expect("fits") % movable.len();
                (movable[pick], false)
            }
        };
        while self.push(record) && far {}
    }

    /// The consumer has stopped asking. Workers run until the store pushes
    /// every one of them back. Nothing of it is charged and nothing more
    /// is made while the host stays idle.
    fn stall(&mut self) {
        let before = self.account();
        self.fill();
        let settled = (self.offers, self.merge.physical());
        self.fill();
        assert_eq!(
            settled,
            (self.offers, self.merge.physical()),
            "an idle host kept working"
        );
        assert_eq!(before, self.account(), "work ahead of demand was charged");
        for record in self.merge.wanted() {
            assert!(!self.movable(record), "record {record} can still move");
        }
    }

    /// End the run and hand back what the workers still hold.
    fn finish(mut self) -> (Physical, Offers) {
        self.merge.cancel();
        for hand in self.hands.iter_mut().flatten() {
            if let Some(piece) = hand.parked.take() {
                let refused = self.merge.offer(piece).map_err(|(why, _)| why);
                assert_eq!(refused, Err(Refused::Closed));
                self.offers.rejected += 1;
            }
        }
        assert!(self.merge.wanted().is_empty(), "demand after the end");
        (self.merge.physical(), self.offers)
    }
}

impl<C: Chain<Output = Hit, Error = Fault>, const W: usize> Pulls for Host<'_, '_, C, W> {
    fn pull(&mut self, grant: NonZeroUsize, stop: &mut dyn FnMut() -> bool) -> Event {
        if self.block == Some(self.pulled) {
            self.stall();
        }
        self.pulled += 1;
        if matches!(self.order, Order::Eager) {
            self.fill();
        }
        for _ in 0..4096 {
            match self.merge.pull(grant, &mut *stop)? {
                Pulled::Step(answer) => return Ok(answer),
                Pulled::Wait { record } => self.feed(record),
            }
        }
        panic!("the merge never stopped waiting")
    }
    fn account(&self) -> (usize, Vec<usize>, Limits) {
        (
            self.merge.reads(),
            self.merge.passed().to_vec(),
            self.merge.remaining(),
        )
    }
}

struct Outcome {
    trace: Vec<Seen>,
    polls: Vec<usize>,
    physical: Physical,
    offers: Offers,
}

/// How the host is set up: the order, the window and each record's share.
#[derive(Clone, Copy, Debug)]
struct Setup<'o> {
    order: &'o Order,
    window: usize,
    depth: usize,
    /// The consumer stops before this pull while the host keeps working.
    block: Option<usize>,
    /// One worker is asked to stop: the record, its tick and the poll.
    halt: Option<(usize, usize, usize)>,
}

fn merged<C: Chain<Output = Hit, Error = Fault>, const W: usize>(
    prefix: &Plan<C>,
    input: &[Result<C::Input, Fault>],
    (limit, caps): (usize, Limits),
    setup: Setup<'_>,
    (grant, demand, stop): (NonZeroUsize, usize, Stop),
) -> Outcome {
    let mut storage: Vec<Option<Piece>> = (0..W * setup.depth).map(|_| None).collect();
    let merge = prefix
        .merge::<W>(input, &[limit], &mut storage, caps)
        .expect("merge");
    let mut host = Host {
        merge,
        hands: input.iter().map(|_| None).collect(),
        order: setup.order.clone(),
        offers: Offers::default(),
        block: setup.block,
        pulled: 0,
        halt: setup.halt,
    };
    let (trace, polls) = observe(&mut host, grant, demand, stop);
    let (physical, offers) = host.finish();
    Outcome {
        trace,
        polls,
        physical,
        offers,
    }
}

fn windowed<C: Chain<Output = Hit, Error = Fault>>(
    prefix: &Plan<C>,
    input: &[Result<C::Input, Fault>],
    answer: (usize, Limits),
    setup: Setup<'_>,
    pulls: (NonZeroUsize, usize, Stop),
) -> Outcome {
    match setup.window {
        1 => merged::<C, 1>(prefix, input, answer, setup, pulls),
        2 => merged::<C, 2>(prefix, input, answer, setup, pulls),
        5 => merged::<C, 5>(prefix, input, answer, setup, pulls),
        other => panic!("no window of {other}"),
    }
}

/// The accounts every run must keep, whatever the order.
fn bounded(setup: Setup<'_>, caps: Limits, records: usize, outcome: &Outcome, context: &str) {
    let Outcome {
        trace,
        physical,
        offers,
        ..
    } = outcome;
    let last = trace.last().expect("one pull");
    let spent = caps.work - last.remaining.work;
    let store = setup.window * setup.depth;
    let context = format!("{context}: spent {spent} {physical:?} {offers:?}");
    // Every unit made was accepted or handed back. Every unit accepted was
    // charged to the answer or discarded and counted.
    assert_eq!(offers.made, physical.units + offers.rejected, "{context}");
    assert_eq!(physical.units, spent + physical.unused, "{context}");
    assert!(physical.waiting <= store, "{context}");
    assert!(offers.rejected <= setup.window, "{context}");
    assert!(offers.made - spent <= store + setup.window, "{context}");
    assert!(
        physical.opened <= records.min(last.reads + setup.window),
        "{context}"
    );
    // A host that works only on demand and is never left idle.
    if matches!(setup.order, Order::Lazy) && setup.block.is_none() {
        assert!(offers.made <= spent + 1, "{context}");
        assert!(physical.opened <= last.reads + 1, "{context}");
        assert_eq!((offers.paused, offers.rejected), (0, 0), "{context}");
    }
}

fn permutations(n: usize) -> Vec<Vec<usize>> {
    let mut all = vec![Vec::new()];
    for _ in 0..n {
        let mut longer = Vec::new();
        for head in &all {
            for next in (0..n).filter(|next| !head.contains(next)) {
                let mut rank = head.clone();
                rank.push(next);
                longer.push(rank);
            }
        }
        all = longer;
    }
    all
}

fn few(n: usize) -> Vec<Order> {
    vec![
        Order::Lazy,
        Order::Eager,
        Order::Ranked((0..n).collect()),
        Order::Ranked((0..n).rev().collect()),
        Order::Mixed(1),
        Order::Mixed(0x9e37_79b9_7f4a_7c15),
    ]
}

fn hit(record: usize, ordinal: usize, decoded: (usize, usize), source: (u64, u64)) -> Step<Hit> {
    Step::Output {
        record,
        ordinal,
        value: Hit {
            decoded: decoded.0..decoded.1,
            source: source.0..source.1,
        },
    }
}

/// The serial answer at each limit, written out by hand.
fn expected(limit: usize) -> (Vec<Event>, usize) {
    let outputs = [
        hit(0, 0, (3, 7), (15, 19)),
        hit(2, 0, (3, 7), (15, 19)),
        hit(2, 1, (11, 15), (23, 32)),
    ];
    let reads = [0, 1, 3, 3, 4, 4][limit];
    let mut events = outputs.into_iter().take(limit).map(Ok).collect::<Vec<_>>();
    events.push(if limit <= 3 {
        Ok(Step::Limit(3))
    } else {
        // Strict: the stray byte refuses the record after its value parsed.
        Err(Error {
            stage: 1,
            record: 3,
            ordinal: 0,
            failure: Failure::Host(Fault::Json(ParseError::Invalid(Json::Syntax(22)))),
        })
    });
    (events, reads)
}

fn events(trace: Vec<Seen>) -> Vec<Event> {
    trace
        .into_iter()
        .map(|seen| seen.event)
        .filter(|event| !matches!(event, Ok(Step::Yield)))
        .collect()
}

type Pulling = (NonZeroUsize, usize, Stop);

/// One limit of the example: the typed serial plan and the merged prefix.
struct Case<'c, R: Chain, P: Chain> {
    reference: &'c Plan<R>,
    prefix: &'c Plan<P>,
    input: &'c [Result<P::Input, Fault>],
    limit: usize,
    /// The dearest record's units: a share no record can fill.
    deep: usize,
}

impl<R, P> Case<'_, R, P>
where
    R: Chain<Input = P::Input, Output = Hit, Error = Fault>,
    P: Chain<Output = Hit, Error = Fault>,
{
    fn serial(&self, caps: Limits, pulls: Pulling) -> (Vec<Seen>, Vec<usize>) {
        serial(self.reference, self.input, caps, pulls)
    }

    /// Run the merge and require the serial trace and the accounts.
    fn check(&self, setup: Setup<'_>, caps: Limits, pulls: Pulling, want: &[Seen]) -> Outcome {
        let limit = self.limit;
        let got = windowed(self.prefix, self.input, (limit, caps), setup, pulls);
        let context = format!("limit {limit} {setup:?} {caps:?} {pulls:?}");
        assert_eq!(got.trace, want, "{context}");
        bounded(setup, caps, self.input.len(), &got, &context);
        got
    }

    /// Stop requests at every place the caller can raise one between
    /// pulls, and as each value is published. Returns the runs compared.
    fn stops(&self, setup: Setup<'_>, (grant, demand): (NonZeroUsize, usize)) -> usize {
        let (calm, serial_polls) = self.serial(CAPS, (grant, demand, Stop::Never));
        let merged_polls = self
            .check(setup, CAPS, (grant, demand, Stop::Never), &calm)
            .polls;
        for pull in 0..calm.len() {
            let pulls = (grant, demand, Stop::Before(pull));
            self.check(setup, CAPS, pulls, &self.serial(CAPS, pulls).0);
        }
        let mut compared = calm.len();
        for (pull, seen) in calm.iter().enumerate() {
            if !matches!(seen.event, Ok(Step::Output { .. })) {
                continue;
            }
            // The publication poll is the last of its pull on both sides.
            let at = |polls: &[usize]| Stop::At {
                pull,
                poll: polls[pull],
            };
            let (stopped, _) = self.serial(CAPS, (grant, demand, at(&serial_polls)));
            let end = stopped.last().expect("stopped");
            let refused = end.event.as_ref().expect_err("withheld");
            assert_eq!((refused.stage, refused.failure), (3, Failure::Cancelled));
            self.check(setup, CAPS, (grant, demand, at(&merged_polls)), &stopped);
            compared += 1;
        }
        compared
    }

    /// Every work cap up to one past the serial spend and every output cap.
    fn caps(&self) -> usize {
        let (whole, _) = self.serial(CAPS, (LARGE, ALL, Stop::Never));
        let spent = CAPS.work - whole.last().expect("one pull").remaining.work;
        let tight = (0..=spent + 1)
            .map(|work| Limits { work, ..CAPS })
            .chain((0..=3).map(|outputs| Limits { outputs, ..CAPS }));
        let mut compared = 0;
        for caps in tight {
            for grant in [UNIT, LARGE] {
                let pulls = (grant, ALL, Stop::Never);
                let (capped, _) = self.serial(caps, pulls);
                for order in &few(self.input.len()) {
                    for (window, depth) in [(1, 1), (2, 2), (5, 1), (5, self.deep)] {
                        let setup = Setup {
                            order,
                            window,
                            depth,
                            block: None,
                            halt: None,
                        };
                        self.check(setup, caps, pulls, &capped);
                        compared += 1;
                    }
                }
            }
        }
        compared
    }

    /// The consumer stops before each pull in turn while the host keeps
    /// working. The window fills and no further. Then the consumer resumes,
    /// or asks to stop with the window full. Returns the runs compared.
    fn blocked(&self, grant: NonZeroUsize) -> usize {
        let (calm, _) = self.serial(CAPS, (grant, ALL, Stop::Never));
        let latest_first = Order::Ranked((0..self.input.len()).rev().collect());
        let mut compared = 0;
        for order in [&Order::Lazy, &latest_first] {
            for (window, depth) in [(1, 1), (2, 1), (2, self.deep), (5, 1), (5, self.deep)] {
                for pull in 0..calm.len() {
                    let setup = Setup {
                        order,
                        window,
                        depth,
                        block: Some(pull),
                        halt: None,
                    };
                    self.check(setup, CAPS, (grant, ALL, Stop::Never), &calm);
                    let pulls = (grant, ALL, Stop::Before(pull));
                    self.check(setup, CAPS, pulls, &self.serial(CAPS, pulls).0);
                    compared += 2;
                }
            }
        }
        compared
    }

    /// Stop polls of every tick of every record's worker, measured on a
    /// run nobody stops.
    fn worker_polls(&self) -> Vec<Vec<usize>> {
        let mut storage: Vec<Option<Piece>> = (0..5 * self.deep).map(|_| None).collect();
        let mut merge = self
            .prefix
            .merge::<5>(self.input, &[], &mut storage, CAPS)
            .expect("merge");
        (0..self.input.len())
            .map(|record| {
                let mut worker = merge.worker(record).expect("worker");
                let mut polls = Vec::new();
                loop {
                    let mut asked = 0;
                    let Tick::Unit(piece) = worker.tick(|| {
                        asked += 1;
                        false
                    }) else {
                        break polls;
                    };
                    polls.push(asked);
                    assert!(merge.offer(piece).is_ok());
                }
            })
            .collect()
    }

    /// One worker is asked to stop at each of its polls in turn: before a
    /// unit or inside a jq or regex step. Nobody stops the consumer. The
    /// merged trace is the serial trace with the stop raised at the same
    /// poll, or the undisturbed trace when the serial run never gets that
    /// far. Returns the runs compared.
    fn worker_stops(&self) -> usize {
        let asked = self.worker_polls();
        // The serial run at one unit a pull names the unit of every poll.
        let (calm, polls) = self.serial(CAPS, (UNIT, ALL, Stop::Never));
        let mut raised = vec![Vec::new(); self.input.len()];
        let (mut before, mut left) = (0, CAPS.work);
        for (seen, polls) in calm.iter().zip(&polls) {
            if seen.remaining.work < left {
                let record = seen.reads - 1;
                let tick = raised[record].len();
                // The worker is asked as often, less the publication poll.
                let published = usize::from(matches!(seen.event, Ok(Step::Output { .. })));
                assert_eq!(asked[record][tick], polls - published, "{record}.{tick}");
                raised[record].push(before);
            }
            left = seen.remaining.work;
            before += polls;
        }
        let latest_first = Order::Ranked((0..self.input.len()).rev().collect());
        let mut compared = 0;
        for grant in [UNIT, LARGE] {
            let (undisturbed, _) = self.serial(CAPS, (grant, ALL, Stop::Never));
            for (record, ticks) in asked.iter().enumerate() {
                for (tick, &polls) in ticks.iter().enumerate() {
                    for poll in 1..=polls {
                        let reached = raised[record].get(tick);
                        let calm = || self.serial(CAPS, (grant, ALL, Stop::Never)).0;
                        let want = reached.map_or_else(calm, |before| {
                            let stop = Stop::Poll(before + poll);
                            let (stopped, _) = self.serial(CAPS, (grant, ALL, stop));
                            let end = stopped.last().expect("stopped");
                            let refused = end.event.as_ref().expect_err("a stop");
                            assert_eq!(
                                (refused.record, refused.failure),
                                (record, Failure::Cancelled)
                            );
                            stopped
                        });
                        assert_eq!(reached.is_none(), want == undisturbed);
                        for order in [&Order::Lazy, &Order::Eager, &latest_first] {
                            for (window, depth) in [(1, 1), (2, 1), (5, 1), (5, self.deep)] {
                                let setup = Setup {
                                    order,
                                    window,
                                    depth,
                                    block: None,
                                    halt: Some((record, tick, poll)),
                                };
                                self.check(setup, CAPS, (grant, ALL, Stop::Never), &want);
                                compared += 1;
                            }
                        }
                    }
                }
            }
        }
        compared
    }

    /// Orders, windows and shares at each grant and demand.
    fn schedules(&self, ranked: &[Order]) -> usize {
        let (want, reads) = expected(self.limit);
        let mut compared = 0;
        for grant in [UNIT, NonZeroUsize::new(3).expect("positive"), LARGE] {
            for demand in [1, ALL] {
                let pulls = (grant, demand, Stop::Never);
                let (calm, _) = self.serial(CAPS, pulls);
                if demand == ALL {
                    assert_eq!(calm.last().expect("one pull").reads, reads);
                    let again = self.serial(CAPS, pulls).0;
                    assert_eq!(events(again), want, "the serial run itself");
                }
                // Every completion order where it can change who waits.
                // A few orders elsewhere.
                let every = grant == UNIT && demand == ALL;
                let named = few(self.input.len());
                let orders = named.iter().chain(if every { ranked } else { &[] });
                for order in orders {
                    for window in [1, 2, 5] {
                        for depth in [1, 2, self.deep] {
                            let setup = Setup {
                                order,
                                window,
                                depth,
                                block: None,
                                halt: None,
                            };
                            self.check(setup, CAPS, pulls, &calm);
                            compared += 1;
                            if matches!(order, Order::Lazy | Order::Eager) && depth != 2 {
                                compared += self.stops(setup, (grant, demand));
                            }
                        }
                    }
                }
            }
        }
        compared
    }
}

#[test]
fn every_schedule_commits_the_serial_trace_of_the_example() {
    let typed = (
        Query::compile(FILTER).expect("filter"),
        Regex::new(PATTERN.as_bytes()).expect("pattern"),
    );
    let input = RECORDS.iter().copied().map(Ok).collect::<Vec<_>>();
    let ranked = permutations(input.len())
        .into_iter()
        .map(Order::Ranked)
        .collect::<Vec<_>>();
    let mut compared = 0;
    for limit in [0, 1, 3, 5] {
        // The merged plan binds from the expression. The reference is typed.
        let text = format!("events | jq('{FILTER}') | matches('{PATTERN}') | limit({limit})");
        let parsed = Expression::parse(&text).expect("syntax");
        let (query, regex, bound) = parsed.compile().expect("operands");
        assert_eq!(bound, limit);
        let reference = host::plan(&typed.0, &typed.1, limit).expect("typed plan");
        let prefix = prefix(&query, &regex);
        let case = Case {
            reference: &reference,
            prefix: &prefix,
            input: &input,
            limit,
            deep: input
                .iter()
                .map(|r| cost(&prefix, r))
                .max()
                .expect("records"),
        };
        compared += case.schedules(&ranked) + case.caps();
        for grant in [UNIT, NonZeroUsize::new(3).expect("positive"), LARGE] {
            compared += case.blocked(grant);
        }
        let stops = case.worker_stops();
        println!("limit {limit}: {stops} runs with one worker stopped");
        compared += stops;
    }
    println!("{compared} merged traces of the example equal the serial trace");
}

/// Evaluating everything first is the costly extreme. The answer and its
/// charges do not move. The exposure is reported and bounded by the store.
#[test]
fn an_early_limit_leaves_the_late_malformed_record_unconsumed() {
    let parsed = Expression::parse(format!(
        "events | jq('{FILTER}') | matches('{PATTERN}') | limit(1)"
    ))
    .expect("syntax");
    let (query, regex, limit) = parsed.compile().expect("operands");
    let reference = host::plan(&query, &regex, limit).expect("plan");
    let prefix = prefix(&query, &regex);
    let input = RECORDS.iter().copied().map(Ok).collect::<Vec<_>>();
    let costs = input.iter().map(|r| cost(&prefix, r)).collect::<Vec<_>>();
    let total = costs.iter().sum::<usize>();
    let deep = costs.iter().copied().max().expect("records");
    let pulls = (LARGE, ALL, Stop::Never);
    let (want, _) = serial(&reference, &input, CAPS, pulls);
    let spent = CAPS.work - want.last().expect("one pull").remaining.work;
    // Each record alone, then the serial answer: the read, the parse, the
    // field, the decode and the hit of the first record.
    assert_eq!((&costs[..], total, spent), (&[7, 5, 8, 2, 7][..], 29, 5));
    let (answer, reads) = expected(1);
    assert_eq!(want.last().expect("one pull").reads, reads);
    let (again, _) = serial(&reference, &input, CAPS, pulls);
    assert_eq!(events(again), answer, "the serial run itself");

    let run = |order: &Order, window, depth| {
        let setup = Setup {
            order,
            window,
            depth,
            block: None,
            halt: None,
        };
        let got = windowed(&prefix, &input, (limit, CAPS), setup, pulls);
        assert_eq!(got.trace, want, "{setup:?}");
        bounded(setup, CAPS, input.len(), &got, "limit 1");
        (got.physical, got.offers)
    };

    // Room for everything: all five records are evaluated, the malformed
    // one included, and four of them are discarded.
    let (physical, offers) = run(&Order::Eager, 5, deep);
    let everything = Physical {
        units: total,
        opened: 5,
        waiting: total,
        unused: total - spent,
    };
    assert_eq!(physical, everything);
    let none_refused = Offers {
        made: total,
        paused: 0,
        rejected: 0,
    };
    assert_eq!(offers, none_refused);

    // One unit of room each. Every worker is paused holding its next unit,
    // so the failure of the malformed record never enters the merge. Five
    // accepted units were charged and five discarded. Five were handed back.
    let (physical, offers) = run(&Order::Eager, 5, 1);
    let narrow = Physical {
        units: 10,
        opened: 5,
        waiting: 5,
        unused: 5,
    };
    assert_eq!(physical, narrow);
    let pushed_back = Offers {
        made: 15,
        paused: 10,
        rejected: 5,
    };
    assert_eq!(offers, pushed_back);

    // Nothing ahead of demand.
    let (physical, offers) = run(&Order::Lazy, 1, 1);
    let nothing_spare = Physical {
        units: spent,
        opened: 1,
        waiting: 1,
        unused: 0,
    };
    assert_eq!(physical, nothing_spare);
    let demanded = Offers {
        made: spent,
        paused: 0,
        rejected: 0,
    };
    assert_eq!(offers, demanded);
}

/// The consumer never asks. The workers fill the window and wait. A stop
/// then costs the answer nothing and returns everything that was made.
#[test]
fn a_stop_with_a_full_window_charges_nothing_and_empties_it() {
    let query = Query::compile(FILTER).expect("filter");
    let regex = Regex::new(PATTERN.as_bytes()).expect("pattern");
    let reference = host::plan(&query, &regex, 5).expect("plan");
    let prefix = prefix(&query, &regex);
    let input = RECORDS.iter().copied().map(Ok).collect::<Vec<_>>();
    let pulls = (LARGE, ALL, Stop::Before(0));
    let (want, _) = serial(&reference, &input, CAPS, pulls);
    let stopped = Error {
        stage: 0,
        record: 0,
        ordinal: 0,
        failure: Failure::Cancelled,
    };
    assert_eq!(want.len(), 1);
    assert_eq!((&want[0].event, want[0].reads), (&Err(stopped), 0));
    assert_eq!(want[0].remaining, CAPS);
    let run = |depth| {
        let setup = Setup {
            order: &Order::Lazy,
            window: 5,
            depth,
            block: Some(0),
            halt: None,
        };
        let got = windowed(&prefix, &input, (5, CAPS), setup, pulls);
        assert_eq!(got.trace, want, "{setup:?}");
        bounded(setup, CAPS, input.len(), &got, "full window");
        (got.physical, got.offers)
    };
    // Room for every unit of every record: all 29 were made and discarded.
    let roomy = Physical {
        units: 29,
        opened: 5,
        waiting: 29,
        unused: 29,
    };
    let kept = Offers {
        made: 29,
        paused: 0,
        rejected: 0,
    };
    assert_eq!(run(8), (roomy, kept));
    // One unit of room each: five waited, five more were paused in the
    // workers' hands and handed back when the run ended.
    let narrow = Physical {
        units: 5,
        opened: 5,
        waiting: 5,
        unused: 5,
    };
    let pushed_back = Offers {
        made: 10,
        paused: 5,
        rejected: 5,
    };
    assert_eq!(run(1), (narrow, pushed_back));
}

/// The malformed record fails before the first record has offered anything.
/// Its failure is held, costs the answer nothing until its turn and then
/// arrives exactly where the serial run reports it.
#[test]
fn a_late_malformed_record_that_fails_first_waits_its_turn() {
    let query = Query::compile(FILTER).expect("filter");
    let regex = Regex::new(PATTERN.as_bytes()).expect("pattern");
    let prefix = prefix(&query, &regex);
    let input = RECORDS.iter().copied().map(Ok).collect::<Vec<_>>();
    let failing = cost(&prefix, &input[3]);
    let mut storage: Vec<Option<Piece>> = (0..5 * 16).map(|_| None).collect();
    let mut merge = prefix
        .merge::<5>(&input, &[5], &mut storage, CAPS)
        .expect("merge");
    let mut ops = Vec::new();
    merge.explain(|op| ops.push(op));
    let mut logical = Vec::new();
    host::plan(&query, &regex, 5)
        .expect("plan")
        .explain(|op| logical.push(op));
    assert_eq!(ops, logical, "the window is no part of the logical plan");
    assert_eq!(ops.last(), Some(&Operator::Limit(5)));

    let mut broken = merge.worker(3).expect("worker");
    while let Tick::Unit(piece) = broken.tick(|| false) {
        assert!(merge.offer(piece).is_ok());
    }
    assert_eq!((merge.physical().units, merge.room(3)), (failing, 0));
    assert_eq!((merge.reads(), merge.remaining()), (0, CAPS));
    assert!(matches!(
        merge.pull(LARGE, || false),
        Ok(Pulled::Wait { record: 0 })
    ));
    assert_eq!((merge.reads(), merge.remaining()), (0, CAPS));

    // The rest arrive only as the merge asks for them.
    let mut hands = (0..5).map(|_| None).collect::<Vec<Option<Worker<'_, _>>>>();
    let mut seen = Vec::new();
    let failure = loop {
        match merge.pull(LARGE, || false) {
            Ok(Pulled::Wait { record }) => {
                let hand = hands[record]
                    .get_or_insert_with(|| merge.worker(record).expect("one worker a record"));
                let Tick::Unit(piece) = hand.tick(|| false) else {
                    panic!("record {record} ended while awaited");
                };
                assert!(merge.offer(piece).is_ok());
            }
            Ok(Pulled::Step(step)) => seen.push(Ok(step)),
            Err(failure) => break failure,
        }
    };
    seen.push(Err(failure));
    let (events, reads) = expected(5);
    assert_eq!(seen, events);
    assert!(!failure.failure.is_incomplete(Fault::is_incomplete));
    assert_eq!(merge.reads(), reads);
    // Nothing was evaluated that the answer did not pay for.
    let spent = CAPS.work - merge.remaining().work;
    assert_eq!(
        (merge.physical().units, merge.physical().unused),
        (spent, 0)
    );
    assert_eq!(merge.worker(4).err(), Some(Refused::Closed));
}
