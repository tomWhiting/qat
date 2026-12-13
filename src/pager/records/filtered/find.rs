//! A search walks physical rows independently of viewport projection.
//! Admission reuses the filter and its buffer. Only an admitted row gets
//! a matcher, with its own anchors, assertion history and end of input.
use super::{Batch, Decision, Query, Reverse, Step, View, forward};
use crate::pager::search::{Hit, KeyDomain, Progress, Query as Pattern};
use lodestone_regex::{Order, Progress as Status, Stream};
use lodestone_search::{Direction, Scan};
use qat_source::pages::{LIMIT, Pages};
use std::io;
use std::ops::Range;

pub(in crate::pager) struct Find {
    pub head: u64,
    pub skipped: bool,
    // Source search may start in the middle of a record. Filtered
    // search already has the exact physical row selected by the view.
    align: Option<Reverse>,
    #[expect(
        clippy::disallowed_types,
        reason = "allocate one grammar only in JSON key mode, reused across records"
    )]
    keys: Option<Box<KeyDomain>>,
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
            skipped: false,
            align: None,
            keys: None,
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

    pub fn source(pages: &Pages, direction: Direction, origin: Option<u64>) -> Self {
        let at = origin.map(|pos| pos.clamp(pages.start(), pages.end()));
        let at = at.filter(|&pos| direction == Direction::Forward || pos < pages.end());
        let excluded = at.and_then(|pos| match direction {
            Direction::Forward => pos.checked_sub(1),
            Direction::Backward => pos.checked_add(1),
        });
        let mut find = Self::new(pages, direction, at, excluded);
        find.realign(pages, at);
        find
    }

    /// A filtered selection normally names a known row. After an inode
    /// change even the LF before it may have moved. Recover the physical
    /// row under the usual grant before testing membership again.
    pub const fn realign(&mut self, pages: &Pages, at: Option<u64>) {
        if let Some(pos) = at
            && pos > pages.start()
            && pos < pages.end()
        {
            self.align = Some(Reverse::new(pos + 1));
        }
    }

    pub fn keep(&self) -> u64 {
        self.keys.as_ref().map_or(self.head, |state| state.keep())
    }

    fn align(&mut self, pages: &mut Pages, budget: &mut usize) -> io::Result<Option<Progress>> {
        if let Some(seek) = &mut self.align {
            self.head = match seek.next(pages, budget)? {
                Step::Row(row) => row.start,
                Step::Expired if self.direction == Direction::Forward => pages.start(),
                Step::Yield => return Ok(Some(Progress::Pending)),
                Step::Expired => return Ok(Some(Progress::Stop("history expired"))),
                Step::End => return Ok(Some(Progress::Exhausted)),
            };
            self.cursor = self.head;
            self.align = None;
        }
        Ok(None)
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

    #[expect(
        clippy::disallowed_types,
        reason = "one reusable grammar for key searches"
    )]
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
            Pattern::Literal(p, _) => {
                let n = p.bytes().len();
                starts.end = starts.end.min(end.saturating_sub((n - 1) as u64));
                if starts.is_empty() {
                    return false;
                }
                self.literal = Some(Scan::new(self.direction, starts, n));
            }
            Pattern::Key(_) => {
                let state = KeyDomain::new(self.head, starts, self.direction);
                if let Some(keys) = &mut self.keys {
                    **keys = state;
                } else {
                    self.keys = Some(Box::new(state));
                }
            }
            Pattern::Regex(re, _) => {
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
        grant: &mut usize,
    ) -> io::Result<Progress> {
        if self.head < pages.start() {
            return Ok(Progress::Stop("history expired"));
        }
        let hit = |start, end| Progress::Found(Hit { file, start, end });
        match pattern {
            Pattern::Literal(p, _) => {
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
            Pattern::Key(key) => self.keys.as_mut().expect("active key scan").step(
                pages,
                key,
                file,
                Some(end),
                grant,
            ),
            Pattern::Regex(..) => {
                let stream = self.regex.as_mut().expect("active regex");
                let at = stream.next_offset();
                let from = self.head + at as u64;
                let bytes = pages.window(from)?;
                let n = bytes
                    .len()
                    .min(usize::try_from(end - from).expect("source position"));
                let status = stream
                    .feed_with_grant(at, &bytes[..n], from + n as u64 == end, grant)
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

    #[expect(
        clippy::disallowed_types,
        reason = "allocate a single reusable grammar for the incoming record stream"
    )]
    fn stream(
        &mut self,
        pages: &mut Pages,
        key: &lodestone_json::Key,
        file: usize,
        waiting: &mut bool,
        budget: usize,
    ) -> io::Result<Progress> {
        if self.keys.is_none() {
            let origin = self.repeat.map_or(self.head, |n| n + 1);
            let mut state = KeyDomain::new(self.head, origin..u64::MAX, self.direction);
            if pages.at(self.head)?.is_some_and(|s| s.continued) {
                state.skip_partial();
            }
            self.keys = Some(Box::new(state));
        }
        self.keys.as_mut().expect("streaming keys").lines(
            pages,
            key,
            file,
            waiting,
            &mut self.skipped,
            budget,
        )
    }

    pub fn step(
        &mut self,
        file: usize,
        view: Option<&mut View>,
        pages: &mut Pages,
        pattern: &Pattern,
        waiting: &mut bool,
        stop: &mut impl FnMut() -> bool,
    ) -> io::Result<Progress> {
        let mut budget = 4 * LIMIT;
        if let Some(progress) = self.align(pages, &mut budget)? {
            return Ok(progress);
        }
        if view.is_none()
            && self.direction == Direction::Forward
            && let Pattern::Key(key) = pattern
        {
            return self.stream(pages, key, file, waiting, budget);
        }
        let mut batch = if let Some(view) = view {
            let Some(filter) = view.filter.as_mut() else {
                return Ok(Progress::Stop("filter changed"));
            };
            let query = Query::compile(str::from_utf8(&filter.text).expect("validated UTF-8"))
                .expect("validated filter");
            Some(Batch {
                query,
                buffer: &mut filter.buffer,
                stop,
            })
        } else {
            None
        };
        let mut grant = 65_536;
        for _ in 0..256 {
            if let Some(end) = self.active {
                match self.scan(pages, pattern, file, end, &mut grant)? {
                    Progress::Exhausted => self.advance(self.cursor),
                    Progress::Malformed => {
                        self.skipped = true;
                        self.advance(self.cursor);
                    }
                    other => return Ok(other),
                }
            }
            if budget == 0 || grant == 0 {
                break;
            }
            let row = match self.row(pages, &mut budget)? {
                Step::Row(row) => row,
                Step::End if pages.is_live() && self.direction == Direction::Forward => {
                    if matches!(pattern, Pattern::Key(_)) && pages.paused(self.head) {
                        return Ok(Progress::Stop("record exceeds live history"));
                    }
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
            let decision = if let Some(active) = &mut batch {
                active.evaluate(pages, row.clone(), None)?
            } else if (pages.is_live() || row.end < pages.end())
                && pages.window(row.end - 1)?[0] != b'\n'
            {
                // A reverse walk can return the unfinished live suffix.
                Decision::Omit
            } else {
                Decision::Keep
            };
            match decision {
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
