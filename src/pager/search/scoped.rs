//! Regex over comment domains in source order. Narrow the eligible
//! starts, never the assertion context. Reverse visits the nearest
//! interval first and chooses the last result within it.
use super::{
    Document, Hit, Progress,
    comment_match::{Matcher, Step},
};
use crate::pager::syntax::{Budget, Domains, Part};
use lodestone_regex::Regex;
use lodestone_search::Direction;
use qat_source::pages::{LIMIT, Pages};
use std::{io, ops::Range};

pub(super) struct Scoped {
    direction: Direction,
    starts: Range<u64>,
    lexer: Domains,
    matcher: Matcher,
    active: bool,
    offer: Option<(u64, bool)>,
    last: Option<Hit>,
}

impl Scoped {
    pub fn new(
        re: &Regex,
        direction: Direction,
        floor: u64,
        end: u64,
        origin: Option<u64>,
        previous: Option<Hit>,
    ) -> Self {
        let starts = match direction {
            Direction::Forward => origin.unwrap_or(floor).max(floor)..u64::MAX,
            Direction::Backward => {
                let high = origin.unwrap_or(end).min(end).saturating_add(1);
                high.saturating_sub(LIMIT as u64).max(floor)..high
            }
        };
        let matcher = Matcher::new(
            re,
            direction,
            starts.start..=starts.end.saturating_sub(1),
            previous.map(|h| h.start..h.end),
        );
        Self {
            direction,
            starts,
            lexer: Domains::new(),
            matcher,
            active: false,
            offer: None,
            last: None,
        }
    }

    pub fn keep(&self, end: u64) -> u64 {
        let mut at = self.lexer.at().min(end);
        if self.active {
            at = at.min(self.matcher.keep());
        }
        self.last.map_or(at, |hit| at.min(hit.start))
    }

    fn finish(&mut self, floor: u64) -> Progress {
        if let Some(hit) = self.last {
            return Progress::Found(hit);
        }
        if self.direction == Direction::Forward || self.starts.start <= floor {
            return Progress::Exhausted;
        }
        let high = self.starts.start;
        let width = self.starts.end.max(self.lexer.at()) - high;
        self.starts = high.saturating_sub(width.saturating_mul(2)).max(floor)..high;
        self.lexer = Domains::new();
        self.active = false;
        self.offer = None;
        self.matcher.preceding(self.starts.start..=high - 1);
        Progress::Pending
    }

    fn feed(
        &mut self,
        pages: &mut Pages,
        file: usize,
        bytes: &mut usize,
        steps: &mut usize,
    ) -> io::Result<Option<Progress>> {
        let (through, closed) = self.offer.expect("active offer");
        let at = self.matcher.offset();
        if at < pages.start() {
            return Ok(Some(Progress::Stop("history expired")));
        }
        if at > through {
            self.offer = None;
            if closed {
                self.active = false;
            }
            return Ok(None);
        }
        let part = pages.window(at)?;
        let n = part
            .len()
            .min(*bytes)
            .min(usize::try_from(through - at).expect("64-bit source"));
        let final_part = at + n as u64 == through;
        *bytes -= n;
        let step = self
            .matcher
            .feed(&part[..n], closed && final_part, steps)
            .map_err(|_| io::Error::other("inconsistent comment input"))?;
        match step {
            Step::Yield => return Ok(None),
            Step::Exhausted => return Ok(Some(Progress::Stop("regex budget exhausted"))),
            Step::NeedInput => {
                if final_part {
                    self.offer = None;
                }
                return Ok(None);
            }
            Step::Miss => {}
            Step::Hit(span) => {
                let hit = Hit {
                    file,
                    start: span.start,
                    end: span.end,
                };
                if hit.start < pages.start() {
                    return Ok(Some(Progress::Stop("history expired")));
                }
                if self.direction == Direction::Forward {
                    return Ok(Some(Progress::Found(hit)));
                }
                self.last = Some(hit);
            }
        }
        self.offer = None;
        self.active = false;
        // A settled result in an open domain consumed all eligible
        // starts. No later opener can belong to this interval.
        if !closed {
            return Ok(Some(self.finish(pages.start())));
        }
        Ok(None)
    }

    pub fn step(
        &mut self,
        doc: &mut Document,
        file: usize,
        waiting: &mut bool,
    ) -> io::Result<Progress> {
        let mut lex = Budget::new();
        let mut steps = 65536;
        let mut bytes = 4 * LIMIT;
        while steps != 0 && bytes != 0 {
            if self.offer.is_some() {
                if let Some(progress) = self.feed(&mut doc.pages, file, &mut bytes, &mut steps)? {
                    return Ok(progress);
                }
                continue;
            }
            match self.lexer.next(doc, &self.starts, &mut lex)? {
                Part::Comment { span, closed } => {
                    if span.start >= self.starts.end {
                        return Ok(self.finish(doc.pages.start()));
                    }
                    if closed && span.end < self.starts.start {
                        self.active = false;
                        continue;
                    }
                    if !self.active {
                        self.matcher.begin(span.start);
                        self.active = true;
                    }
                    if span.end >= self.starts.start {
                        self.offer = Some((span.end, closed));
                    }
                }
                Part::Done => return Ok(self.finish(doc.pages.start())),
                Part::Expired => return Ok(Progress::Stop("history expired")),
                Part::Yield => return Ok(Progress::Pending),
                Part::Wait => {
                    let pages = &mut doc.pages;
                    let keep = self.keep(pages.end()).max(pages.start());
                    let anchor = pages.containing(keep)?;
                    if pages.paused(anchor) {
                        return Ok(Progress::Stop("query exceeds live history"));
                    }
                    *waiting = true;
                    return Ok(Progress::Pending);
                }
            }
        }
        Ok(Progress::Pending)
    }
}
