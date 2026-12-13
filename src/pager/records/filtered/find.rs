//! A search walks physical rows independently of viewport projection.
//! Admission reuses the filter and its buffer. Only an admitted row gets
//! a matcher, with its own anchors, assertion history and end of input.
use super::{Batch, Decision, Query, Reverse, Step, View, forward};
use crate::pager::search::{Hit, Progress, Query as Pattern};
use lodestone_regex::{Order, Progress as Status, Stream};
use lodestone_search::{Direction, Scan};
use qat_source::pages::{LIMIT, Pages};
use std::io;
use std::ops::Range;

pub(in crate::pager) struct Find {
    pub head: u64,
    cursor: u64,
    first: bool,
    reverse: Option<Reverse>,
    direction: Direction,
    repeat: Option<u64>,
    candidate: Option<Range<u64>>,
    // Exclusive source end, excluding the LF or CRLF separator.
    active: Option<u64>,
    literal: Option<Scan>,
    regex: Option<Stream>,
}

impl Find {
    pub fn new(
        pages: &Pages,
        direction: Direction,
        head: Option<u64>,
        repeat: Option<u64>,
    ) -> Self {
        // Begin with the current record in either direction. A reverse
        // wrap starts immediately before EOF instead.
        let reverse =
            (head.is_none() && direction == Direction::Backward).then(|| Reverse::new(pages.end()));
        let head = head.unwrap_or_else(|| pages.start());
        Self {
            head,
            cursor: head,
            first: true,
            reverse,
            direction,
            repeat,
            candidate: None,
            active: None,
            literal: None,
            regex: None,
        }
    }

    fn row(&mut self, pages: &mut Pages, budget: &mut usize) -> io::Result<Step> {
        if let Some(row) = self.candidate.take() {
            return Ok(Step::Row(row));
        }
        if let Some(reverse) = &mut self.reverse {
            return reverse.next(pages, budget);
        }
        if self.head < pages.start() {
            return Ok(Step::Expired);
        }
        if let Some(end) = forward(self.head, &mut self.cursor, pages, budget)? {
            return Ok(Step::Row(self.head..end));
        }
        if self.cursor < pages.end() {
            return Ok(Step::Yield);
        }
        if self.direction == Direction::Backward {
            let reverse = self.reverse.insert(Reverse::new(self.head));
            return reverse.next(pages, budget);
        }
        Ok(Step::End)
    }

    fn advance(&mut self, end: u64) {
        self.active = None;
        self.repeat = None;
        if self.direction == Direction::Forward {
            self.head = end;
            self.cursor = end;
        } else if self.reverse.is_none() {
            self.reverse = Some(Reverse::new(self.head));
        }
    }

    fn begin(&mut self, pattern: &Pattern, end: u64) -> bool {
        // A repeat excludes only the previous start. Overlap and zero
        // width matches at a record boundary are both meaningful.
        let mut starts = self.head..end.saturating_add(1);
        if let Some(previous) = self.repeat {
            match self.direction {
                Direction::Backward => starts.end = previous.min(starts.end),
                Direction::Forward => starts.start = previous.saturating_add(1).max(self.head),
            }
        }
        if starts.is_empty() {
            return false;
        }
        match pattern {
            Pattern::Literal(p) => {
                let n = p.bytes().len();
                starts.end = starts.end.min(end.saturating_sub((n - 1) as u64));
                if starts.is_empty() {
                    return false;
                }
                self.literal = Some(Scan::new(self.direction, starts, n));
            }
            Pattern::Regex(re) => {
                let order = match self.direction {
                    Direction::Forward => Order::Forward,
                    Direction::Backward => Order::Backward,
                };
                let relative = |at: u64| usize::try_from(at - self.head).expect("source position");
                let range = relative(starts.start)..=relative(starts.end - 1);
                if let Some(stream) = &mut self.regex {
                    stream.restart(order, range, usize::MAX);
                } else {
                    self.regex = Some(re.stream(order, range));
                }
            }
        }
        self.active = Some(end);
        true
    }

    fn scan(
        &mut self,
        pages: &mut Pages,
        pattern: &Pattern,
        file: usize,
        end: u64,
    ) -> io::Result<Progress> {
        if self.head < pages.start() {
            return Ok(Progress::Stop("history expired"));
        }
        let hit = |start, end| Progress::Found(Hit { file, start, end });
        match pattern {
            Pattern::Literal(p) => {
                let scan = self.literal.as_mut().expect("active literal");
                if let Some(range) = scan.next_window(LIMIT) {
                    let n = usize::try_from(range.end - range.start).expect("one window");
                    if let Some(start) = scan.feed(p, &pages.window(range.start)?[..n]) {
                        return Ok(hit(start, start + p.bytes().len() as u64));
                    }
                    if scan.next_window(LIMIT).is_some() {
                        return Ok(Progress::Pending);
                    }
                }
                Ok(Progress::Exhausted)
            }
            Pattern::Regex(_) => {
                let stream = self.regex.as_mut().expect("active regex");
                let at = stream.next_offset();
                let from = self.head + at as u64;
                let bytes = pages.window(from)?;
                let n = bytes
                    .len()
                    .min(usize::try_from(end - from).expect("source position"));
                let status = stream
                    .feed(at, &bytes[..n], from + n as u64 == end, 65536)
                    .map_err(|_| io::Error::other("inconsistent record input"))?;
                Ok(match status {
                    Status::Hit(span) => {
                        hit(self.head + span.start as u64, self.head + span.end as u64)
                    }
                    Status::Miss => Progress::Exhausted,
                    Status::Yield | Status::NeedInput => Progress::Pending,
                    Status::Exhausted => Progress::Stop("regex budget exhausted"),
                })
            }
        }
    }

    pub fn step(
        &mut self,
        view: &mut View,
        pages: &mut Pages,
        pattern: &Pattern,
        waiting: &mut bool,
        stop: &mut impl FnMut() -> bool,
    ) -> io::Result<Progress> {
        pages.verify()?;
        let Some(filter) = view.filter.as_mut() else {
            return Ok(Progress::Stop("filter changed"));
        };
        let query = Query::compile(str::from_utf8(&filter.text).expect("validated UTF-8"))
            .expect("validated filter");
        let mut batch = Batch {
            query,
            buffer: &mut filter.buffer,
            stop,
        };
        let mut budget = 4 * LIMIT;
        for _ in 0..256 {
            if let Some(end) = self.active {
                match self.scan(pages, pattern, view.file, end)? {
                    Progress::Exhausted => self.advance(self.cursor),
                    other => return Ok(other),
                }
                // A regex call can spend its entire grant even on a short row.
                if matches!(pattern, Pattern::Regex(_)) {
                    return Ok(Progress::Pending);
                }
            }
            if budget == 0 {
                break;
            }
            let row = match self.row(pages, &mut budget)? {
                Step::Row(row) => row,
                Step::End if pages.is_live() && self.direction == Direction::Forward => {
                    *waiting = true;
                    return Ok(Progress::Pending);
                }
                Step::End => return Ok(Progress::Exhausted),
                Step::Expired => return Ok(Progress::Stop("history expired")),
                Step::Yield => break,
            };
            self.head = row.start;
            self.cursor = row.end;
            if self.head < pages.start() {
                return Ok(Progress::Stop("history expired"));
            }
            // Only the initial position can be a retained suffix. Never
            // interpret it as a fresh value, even if it parses on its own.
            if std::mem::take(&mut self.first) && pages.at(self.head)?.is_some_and(|s| s.continued)
            {
                if self.direction == Direction::Backward {
                    return Ok(Progress::Stop("history expired"));
                }
                self.advance(row.end);
                continue;
            }
            match batch.evaluate(pages, row.clone(), None)? {
                Decision::Retry => {
                    self.candidate = Some(row);
                    break;
                }
                Decision::Omit => self.advance(row.end),
                Decision::Keep | Decision::Notice(_) => {
                    let mut end = row.end;
                    if pages.window(end - 1)?[0] == b'\n' {
                        end -= 1;
                        if end > row.start && pages.window(end - 1)?[0] == b'\r' {
                            end -= 1;
                        }
                    }
                    if !self.begin(pattern, end) {
                        self.advance(row.end);
                    }
                }
            }
        }
        Ok(Progress::Pending)
    }
}
