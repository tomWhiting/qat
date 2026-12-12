//! Ordered Thompson execution. First visit wins for each instruction,
//! boundary and empty-loop depth. A provisional accept discards only lower-priority paths.
use super::{Op, Regex};
use std::ops::Range;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Order {
    Forward,
    /// Evaluate forward, preferring later starts. Preserves greediness.
    Backward,
    At(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Yield,
    Exhausted,
    Hit(Range<usize>),
    Miss,
}

#[derive(Clone, Copy)]
struct Thread {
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
struct Machine {
    current: Vec<Thread>,
    next: Vec<Thread>,
    stack: Vec<Thread>,
    seen: Vec<(usize, u64)>,
    epoch: usize,
    head: usize,
    pos: usize,
    inject: Option<Thread>,
    hit: Option<Range<usize>>,
}

struct Assertion {
    entry: usize,
    start: usize,
    negative: bool,
    then: Thread,
}

enum Step {
    Continue,
    Check(Assertion),
    Done,
}

impl Machine {
    fn reset(&mut self, size: usize, entry: usize, start: usize) {
        self.current.clear();
        self.next.clear();
        self.stack.clear();
        self.seen.resize(size, (0, 0));
        self.advance_epoch();
        self.head = 0;
        self.pos = start;
        self.inject = Some(Thread {
            pc: entry,
            start,
            fresh: 0,
        });
        self.hit = None;
    }

    fn advance_epoch(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.seen.fill((0, 0));
            self.epoch = 1;
        }
    }

    fn pop(&mut self, order: Order) -> Option<Thread> {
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

    fn push(&mut self, thread: Thread) {
        self.stack.push(thread);
    }

    fn first_visit(&mut self, t: Thread, op: &Op) -> bool {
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

    fn step(&mut self, re: &Regex, data: &[u8], order: Order) -> Step {
        if self.pos > data.len() {
            return Step::Done;
        }
        let Some(t) = self.pop(order) else {
            // A later start cannot beat a provisional forward match.
            let inject = match order {
                Order::At(_) => false,
                Order::Forward => self.hit.is_none(),
                Order::Backward => true,
            };
            if self.pos == data.len() || (!inject && self.next.is_empty()) {
                return Step::Done;
            }
            self.pos += 1;
            self.advance_epoch();
            std::mem::swap(&mut self.current, &mut self.next);
            self.next.clear();
            self.head = 0;
            self.inject = inject.then_some(Thread {
                pc: re.entry,
                start: self.pos,
                fresh: 0,
            });
            return Step::Continue;
        };
        if !self.first_visit(t, &re.code[t.pc]) {
            return Step::Continue;
        }
        let goto = |pc| Thread { pc, ..t };
        match re.code[t.pc] {
            Op::Accept => {
                self.hit = Some(t.start..self.pos);
                self.stack.clear();
                self.head = self.current.len();
                self.inject = None;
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
                if let Some(&b) = data.get(self.pos)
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
                if self.pos == if end { data.len() } else { 0 } {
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
                    (width <= data.len() - self.pos).then_some(self.pos)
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
pub struct Cursor<'a> {
    re: &'a Regex,
    input: &'a [u8],
    order: Order,
    main: Machine,
    sub: Machine,
    check: Option<Assertion>,
    remaining: Option<usize>,
    done: Option<Progress>,
}

impl<'a> Cursor<'a> {
    pub(super) fn new(re: &'a Regex, input: &'a [u8], order: Order) -> Self {
        let mut main = Machine::default();
        let start = match order {
            Order::At(i) => i,
            _ => 0,
        };
        main.reset(re.code.len(), re.entry, start);
        Self {
            re,
            input,
            order,
            main,
            sub: Machine::default(),
            check: None,
            remaining: None,
            done: None,
        }
    }

    /// Cap total remaining steps. Reapplying the cap can only lower it.
    #[must_use]
    pub fn with_budget(mut self, limit: usize) -> Self {
        self.remaining = Some(self.remaining.map_or(limit, |n| n.min(limit)));
        self
    }

    /// Run at most this many machine steps, including assertion steps,
    /// duplicate-state checks and transitions to the next byte boundary.
    /// Terminal answers are sticky. Only a yield can be resumed.
    pub fn resume(&mut self, grant: usize) -> Progress {
        if let Some(done) = &self.done {
            return done.clone();
        }
        for _ in 0..grant {
            if let Some(n) = &mut self.remaining {
                if *n == 0 {
                    break;
                }
                *n -= 1;
            }
            if let Some(check) = &self.check {
                if matches!(
                    self.sub.step(self.re, self.input, Order::At(check.start)),
                    Step::Done
                ) {
                    if self.sub.hit.is_some() != check.negative {
                        self.main.push(check.then);
                    }
                    self.check = None;
                }
                continue;
            }
            match self.main.step(self.re, self.input, self.order) {
                Step::Continue => (),
                Step::Done => {
                    let result = self.main.hit.take().map_or(Progress::Miss, Progress::Hit);
                    self.done = Some(result.clone());
                    return result;
                }
                Step::Check(check) => {
                    self.sub.reset(self.re.code.len(), check.entry, check.start);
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

    pub(super) fn finish(mut self) -> Option<Range<usize>> {
        loop {
            match self.resume(65536) {
                Progress::Miss => return None,
                Progress::Hit(span) => return Some(span),
                Progress::Yield => (),
                Progress::Exhausted => unreachable!("unlimited cursor"),
            }
        }
    }
}
