//! Feed a literal matcher only settled bytes from one comment at a time.
//! Reverse search replays a forward lexer from a predecessor and keeps
//! the last eligible start, then moves to the preceding interval on miss.
use super::{
    Budget, LIMIT, Restart,
    scope::{Gate, Step},
};
use crate::highlight::Tokens;
use crate::pager::document::Document;
use crate::pager::search::{Hit, Progress};
use crate::style::Style;
use lodestone_search::{Direction, Pattern, Scan};
use std::io;
use std::ops::Range;

pub(in crate::pager) struct Comments {
    direction: Direction,
    starts: Range<u64>,
    cursor: Option<Restart>,
    gate: Gate,
    scan: Option<Scan>,
    found: Option<u64>,
}

impl Comments {
    pub const fn new(direction: Direction, starts: Range<u64>) -> Self {
        Self {
            direction,
            starts,
            cursor: None,
            gate: Gate::New,
            scan: None,
            found: None,
        }
    }

    pub fn keep(&self, end: u64, length: usize) -> u64 {
        self.cursor
            .as_ref()
            .map_or(end, |c| c.at)
            .saturating_sub((length - 1) as u64)
    }

    pub fn step(
        &mut self,
        doc: &mut Document,
        pattern: &Pattern,
        file: usize,
        waiting: &mut bool,
    ) -> io::Result<Progress> {
        let forward = self.direction == Direction::Forward;
        let Some(lang) = doc.language()? else {
            *waiting = doc.pages.is_live() && (forward || !self.starts.is_empty());
            return Ok(if *waiting {
                Progress::Pending
            } else {
                Progress::Exhausted
            });
        };
        if !doc.has_comments() {
            return Ok(Progress::Exhausted);
        }
        let pages = &mut doc.pages;
        let first = pages.start();
        if self.starts.is_empty() {
            return Ok(Progress::Exhausted);
        }
        if first > self.starts.start {
            return Ok(Progress::Stop("history expired"));
        }
        if self.cursor.is_none() {
            let target = if forward {
                self.starts.start
            } else {
                self.starts.end.saturating_sub(LIMIT as u64).max(first)
            };
            let Some(cursor) = doc.history.predecessor(lang, first, target) else {
                return Ok(Progress::Stop("history expired"));
            };
            if !forward {
                self.starts.start = first.max(cursor.at);
            }
            self.cursor = Some(cursor);
        }
        let cursor = self.cursor.as_mut().expect("started above");
        let length = pattern.bytes().len() as u64;
        let end = self.starts.end.saturating_add(length - 1);
        let mut budget = Budget::new();
        while cursor.at < end && (cursor.at < pages.end() || pages.is_live()) {
            let at = cursor.at;
            let mut sink = Match {
                at,
                pattern,
                forward,
                starts: &self.starts,
                scan: &mut self.scan,
                found: &mut self.found,
            };
            match self.gate.walk(cursor, pages, &mut budget, &mut sink)? {
                Step::Advanced => {}
                Step::Yield => return Ok(Progress::Pending),
                Step::Wait => {
                    let keep = at.saturating_sub(length - 1).max(first);
                    let anchor = pages.containing(keep)?;
                    if pages.paused(anchor) {
                        return Ok(Progress::Stop("query exceeds live history"));
                    }
                    *waiting = true;
                    return Ok(Progress::Pending);
                }
            }
            if forward {
                // Space can release the already searched prefix of a live
                // pipe. Only an unfinished match and deferred input remain.
                self.starts.start = self.starts.start.max(cursor.at.saturating_sub(length - 1));
            }
            if cursor.at >= first && (cursor.at < pages.end() || cursor.starts_line) {
                doc.history.remember(at, cursor.clone());
            }
            if forward && self.found.is_some() {
                break;
            }
        }
        if let Some(start) = self.found {
            return Ok(Progress::Found(Hit {
                file,
                start,
                end: start + length,
            }));
        }
        if !forward && self.starts.start > first {
            self.starts = first..self.starts.start;
            self.cursor = None;
            self.gate = Gate::New;
            self.scan = None;
            return Ok(Progress::Pending);
        }
        Ok(Progress::Exhausted)
    }
}

struct Match<'a> {
    at: u64,
    pattern: &'a Pattern,
    forward: bool,
    starts: &'a Range<u64>,
    scan: &'a mut Option<Scan>,
    found: &'a mut Option<u64>,
}

impl Tokens for Match<'_> {
    fn paint(&mut self, _: Style, bytes: &[u8]) -> io::Result<()> {
        self.at += bytes.len() as u64;
        Ok(())
    }

    fn comment(&mut self, bytes: &[u8], begins: bool) -> io::Result<()> {
        let base = self.at;
        self.at += bytes.len() as u64;
        if self.at <= self.starts.start || self.forward && self.found.is_some() {
            return Ok(());
        }
        let from = base.max(self.starts.start);
        // Never join adjacent comments. A continuation across a line
        // ending also has a gap because the lexer strips CR/LF.
        if begins
            || self
                .scan
                .as_ref()
                .and_then(|s| s.next_window(1))
                .is_none_or(|w| w.start != from)
        {
            *self.scan = Some(Scan::new(
                Direction::Forward,
                from..self.starts.end,
                self.pattern.bytes().len(),
            ));
        }
        let scan = self.scan.as_mut().expect("prepared comment");
        while let Some(window) = scan.next_window(bytes.len()) {
            if window.start >= self.at {
                break;
            }
            let start = usize::try_from(window.start - base).expect("within fragment");
            let end = usize::try_from(window.end.min(self.at) - base).expect("within fragment");
            let Some(hit) = scan.feed(self.pattern, &bytes[start..end]) else {
                break;
            };
            *self.found = Some(hit);
            if self.forward {
                break;
            }
        }
        Ok(())
    }
}
