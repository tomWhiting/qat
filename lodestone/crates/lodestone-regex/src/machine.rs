//! Ordered Thompson execution. First visit wins for each instruction,
//! boundary and empty-loop depth. A provisional accept discards only lower-priority paths.
use super::{GROUP_LIMIT, Op, Regex, stream::Input};
use std::ops::Range;

pub mod matches;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Order {
    Forward,
    /// Evaluate forward, preferring later starts. Preserves greediness.
    Backward,
    At(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// Only an open stream can require a further read.
    NeedInput,
    Yield,
    Exhausted,
    Hit(Range<usize>),
    Miss,
}

// A reversed pair alone means unmatched. No integer sentinel would be
// safe because an empty stream match can be at usize::MAX.
#[derive(Clone, Copy)]
struct Registers<const N: usize>([(usize, usize); N]);

impl<const N: usize> Default for Registers<N> {
    fn default() -> Self {
        Self([(1, 0); N])
    }
}

impl<const N: usize> Registers<N> {
    const fn mark(&mut self, slot: usize, close: bool, pos: usize) {
        if close {
            self.0[slot].1 = pos;
        } else {
            self.0[slot] = (pos, pos);
        }
    }

    fn span(&self, slot: usize) -> Option<Range<usize>> {
        let &(start, end) = self.0.get(slot)?;
        (start <= end).then_some(start..end)
    }
}

#[derive(Clone, Copy)]
struct Thread<const N: usize> {
    groups: Registers<N>,
    pc: usize,
    start: usize,
    // Active unbounded iterations entered since the last consume form
    // a suffix of the enclosing loops. Only those must exit on return.
    fresh: u8,
}

const _: () = assert!(super::parse::DEPTH + 1 < u64::BITS as usize);

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one tag and byte thread per PC, pending edges bounded by program size times nesting depth"
)]
struct Machine<const N: usize> {
    current: Vec<Thread<N>>,
    next: Vec<Thread<N>>,
    stack: Vec<Thread<N>>,
    seen: Vec<(usize, u64)>,
    epoch: usize,
    head: usize,
    pos: usize,
    inject: Option<Thread<N>>,
    hit: Option<Range<usize>>,
    winner: Registers<N>,
}

struct Assertion<const N: usize> {
    entry: usize,
    start: usize,
    negative: bool,
    then: Thread<N>,
}

enum Step<const N: usize> {
    Need,
    Continue,
    Check(Assertion<N>),
    Done,
}

impl<const N: usize> Machine<N> {
    fn reset(&mut self, size: usize, entry: usize, start: usize) {
        self.current.clear();
        self.next.clear();
        self.stack.clear();
        self.seen.resize(size, (0, 0));
        self.advance_epoch();
        self.head = 0;
        self.pos = start;
        self.inject = Some(Thread {
            groups: Registers::default(),
            pc: entry,
            start,
            fresh: 0,
        });
        self.hit = None;
        self.winner = Registers::default();
    }

    fn advance_epoch(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.seen.fill((0, 0));
            self.epoch = 1;
        }
    }

    fn pop(&mut self, order: Order) -> Option<Thread<N>> {
        if let Some(t) = self.stack.pop() {
            return Some(t);
        }
        if order == Order::Backward && self.inject.is_some() {
            return self.inject.take();
        }
        if let Some(&t) = self.current.get(self.head) {
            self.head += 1;
            return Some(t);
        }
        self.inject.take()
    }

    fn push(&mut self, thread: Thread<N>) {
        self.stack.push(thread);
    }

    fn first_visit(&mut self, t: &Thread<N>, op: &Op) -> bool {
        // A consuming edge resets every active iteration. An accept
        // cannot distinguish incoming depths either.
        let bit = match op {
            Op::Byte(..) | Op::Accept => 1,
            _ => 1u64 << t.fresh,
        };
        let (epoch, depths) = &mut self.seen[t.pc];
        if *epoch != self.epoch {
            *epoch = self.epoch;
            *depths = 0;
        }
        if *depths & bit != 0 {
            return false;
        }
        *depths |= bit;
        true
    }

    fn advance(&mut self, re: &Regex, data: &Input, order: Order, last: usize) -> Step<N> {
        // A later start cannot beat a provisional forward match.
        let inject = self.pos < last
            && match order {
                Order::At(_) => false,
                Order::Forward => self.hit.is_none(),
                Order::Backward => true,
            };
        if !inject && self.next.is_empty() {
            return Step::Done;
        }
        if self.pos == data.end() {
            return if data.eof { Step::Done } else { Step::Need };
        }
        self.pos += 1;
        self.advance_epoch();
        std::mem::swap(&mut self.current, &mut self.next);
        self.next.clear();
        self.head = 0;
        self.inject = inject.then_some(Thread {
            groups: Registers::default(),
            pc: re.entry,
            start: self.pos,
            fresh: 0,
        });
        Step::Continue
    }

    fn step(&mut self, re: &Regex, data: &mut Input, order: Order, last: usize) -> Step<N> {
        if self.pos > data.end() {
            return if data.eof { Step::Done } else { Step::Need };
        }
        let Some(t) = self.pop(order) else {
            return self.advance(re, data, order, last);
        };
        // Suspend before marking the instruction visited. It must run once
        // at this same priority when the byte or the end signal arrives.
        if self.pos == data.end()
            && !data.eof
            && matches!(re.code[t.pc], Op::Byte(..) | Op::Boundary { end: true, .. })
        {
            self.push(t);
            return Step::Need;
        }
        if !self.first_visit(&t, &re.code[t.pc]) {
            return Step::Continue;
        }
        let goto = |pc| Thread { pc, ..t };
        match re.code[t.pc] {
            Op::Accept => {
                self.hit = Some(t.start..self.pos);
                self.winner = t.groups;
                self.stack.clear();
                self.head = self.current.len();
                self.inject = None;
            }
            Op::Tag { slot, close, next } => {
                let mut tagged = goto(next);
                tagged.groups.mark(slot, close, self.pos);
                self.push(tagged);
            }
            Op::Enter(pc) => self.push(Thread {
                pc,
                fresh: t.fresh + 1,
                ..t
            }),
            Op::Loop { exit, .. } if t.fresh > 0 => {
                self.push(Thread {
                    pc: exit,
                    fresh: t.fresh - 1,
                    ..t
                });
            }
            Op::Loop { body, exit, lazy } => {
                let (first, second) = if lazy { (exit, body) } else { (body, exit) };
                self.push(goto(second));
                self.push(goto(first));
            }
            Op::Split(first, second) => {
                self.push(goto(second));
                self.push(goto(first));
            }
            Op::Byte(ref set, next) => {
                if let Some(b) = data.byte(self.pos)
                    && set[usize::from(b >> 6)] & (1u64 << (b & 63)) != 0
                {
                    self.next.push(Thread {
                        pc: next,
                        fresh: 0,
                        ..t
                    });
                }
            }
            Op::Boundary { end, next } => {
                if (end && data.byte(self.pos).is_none()) || (!end && self.pos == 0) {
                    self.push(goto(next));
                }
            }
            Op::Assert {
                entry,
                width,
                behind,
                negative,
                next,
            } => {
                let start = if behind {
                    self.pos.checked_sub(width)
                } else {
                    Some(self.pos)
                };
                if let Some(start) = start {
                    return Step::Check(Assertion {
                        entry,
                        start,
                        negative,
                        then: goto(next),
                    });
                }
                if negative {
                    self.push(goto(next));
                }
            }
        }
        Step::Continue
    }
}

/// Private scratch for a single search. Drop it to cancel without
/// executing another instruction. No input bytes are copied.
///
/// The compiler selects the register count `N`, zero for [`Regex`] or
/// [`GROUP_LIMIT`] for [`crate::CaptureRegex`].
pub struct Cursor<'a, const N: usize = 0> {
    re: &'a Regex,
    input: &'a [u8],
    state: State<N>,
}

impl<'a, const N: usize> Cursor<'a, N> {
    pub(super) fn new(re: &'a Regex, input: &'a [u8], order: Order) -> Self {
        Self {
            re,
            input,
            state: State::new(re, order, &(0..=usize::MAX)),
        }
    }

    /// Cap total remaining steps. Reapplying the cap can only lower it.
    #[must_use]
    pub fn with_budget(mut self, limit: usize) -> Self {
        self.state.cap(limit);
        self
    }

    /// Run at most this many machine steps, including assertion steps,
    /// duplicate-state checks and transitions to the next byte boundary.
    /// Terminal answers are sticky. Only a yield can be resumed.
    pub fn resume(&mut self, mut grant: usize) -> Progress {
        self.state
            .run(self.re, &mut Input::closed(self.input), &mut grant)
    }

    pub(super) fn finish(mut self) -> Option<Range<usize>> {
        loop {
            match self.resume(65536) {
                Progress::Miss => return None,
                Progress::Hit(span) => return Some(span),
                Progress::Yield => (),
                Progress::NeedInput => unreachable!("closed slice"),
                Progress::Exhausted => unreachable!("unlimited cursor"),
            }
        }
    }
}

impl Cursor<'_, GROUP_LIMIT> {
    /// Read the last participating span of a group after a settled hit.
    /// Zero is the entire match. Unmatched, out-of-range and unsettled
    /// groups return `None`. An empty capture at `i` returns `Some(i..i)`.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<Range<usize>> {
        self.state.get(index)
    }
}

pub struct State<const N: usize> {
    order: Order,
    last: usize,
    main: Machine<N>,
    // Captures and nested assertions are rejected inside lookaround.
    sub: Machine<0>,
    check: Option<Assertion<N>>,
    remaining: Option<usize>,
    done: Option<Progress>,
}

impl<const N: usize> State<N> {
    pub(super) fn get(&self, index: usize) -> Option<Range<usize>> {
        let Progress::Hit(span) = self.done.as_ref()? else {
            return None;
        };
        if index == 0 {
            return Some(span.clone());
        }
        self.main.winner.span(index - 1)
    }

    pub(super) fn new(re: &Regex, order: Order, starts: &std::ops::RangeInclusive<usize>) -> Self {
        let mut state = Self {
            order,
            last: 0,
            main: Machine::default(),
            sub: Machine::default(),
            check: None,
            remaining: None,
            done: None,
        };
        state.reset(re, order, starts);
        state
    }

    pub(super) fn reset(
        &mut self,
        re: &Regex,
        order: Order,
        starts: &std::ops::RangeInclusive<usize>,
    ) {
        let start = if let Order::At(i) = order {
            i
        } else {
            *starts.start()
        };
        self.order = order;
        self.last = *starts.end();
        self.main.reset(re.code.len(), re.entry, start);
        // Assertion scratch is reset on entry to every new check.
        self.check = None;
        self.remaining = None;
        self.done = (!starts.contains(&start)).then_some(Progress::Miss);
    }

    pub(super) fn cap(&mut self, limit: usize) {
        self.remaining = Some(self.remaining.map_or(limit, |n| n.min(limit)));
    }

    pub(super) const fn position(&self) -> usize {
        self.main.pos
    }

    pub(super) fn earliest(&self) -> usize {
        let m = &self.main;
        m.current[m.head..]
            .iter()
            .chain(&m.next)
            .chain(&m.stack)
            .map(|t| t.start)
            .chain(m.hit.as_ref().map(|h| h.start))
            .chain(self.check.as_ref().map(|a| a.then.start))
            .fold(m.pos, usize::min)
    }

    pub(super) fn run(&mut self, re: &Regex, data: &mut Input, grant: &mut usize) -> Progress {
        if let Some(done) = &self.done {
            return done.clone();
        }
        while *grant != 0 {
            if self.remaining == Some(0) {
                break;
            }
            let step = if let Some(check) = &self.check {
                match self.sub.step(re, data, Order::At(check.start), check.start) {
                    Step::Continue => Step::Continue,
                    Step::Need => Step::Need,
                    Step::Done => Step::Done,
                    Step::Check(_) => unreachable!("no nested lookaround"),
                }
            } else {
                self.main.step(re, data, self.order, self.last)
            };
            if matches!(step, Step::Need) {
                return Progress::NeedInput;
            }
            *grant -= 1;
            if let Some(n) = &mut self.remaining {
                *n -= 1;
            }
            match step {
                Step::Continue | Step::Need => (),
                Step::Done if self.check.is_some() => {
                    let check = self.check.take().expect("assertion running");
                    if self.sub.hit.is_some() != check.negative {
                        self.main.push(check.then);
                    }
                }
                Step::Done => {
                    let result = self.main.hit.take().map_or(Progress::Miss, Progress::Hit);
                    self.done = Some(result.clone());
                    return result;
                }
                Step::Check(check) => {
                    self.sub.reset(re.code.len(), check.entry, check.start);
                    self.check = Some(check);
                }
            }
        }
        if self.remaining == Some(0) {
            self.done = Some(Progress::Exhausted);
            return Progress::Exhausted;
        }
        Progress::Yield
    }
}
