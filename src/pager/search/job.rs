//! Schedule one source at a time. A cursor can finish its eligible starts
//! before the source ends, or need context beyond the last eligible start.
use super::scoped::Scoped;
use super::{Column, Document, Hit, KeyDomain, Query, Scope, fields::Fields};
use crate::pager::records::{Find, View};
use crate::pager::syntax::Comments;
use lodestone_regex::{Order, Progress as Status, Regex, Stream};
use lodestone_search::{Direction, Evidence, Pattern, Scan};
use qat_source::pages::{LIMIT, Pages};
use std::io;

pub enum Progress {
    Pending,
    Found(Hit),
    Exhausted,
    Malformed,
    TableError(u64),
    Stop(&'static str),
}

#[derive(PartialEq, Eq)]
pub enum Extent {
    Full,
    Partial,
    Wrapped,
}

pub struct Job {
    pub direction: Direction,
    pub file: usize,
    pub waiting: bool,
    pub extent: Extent,
    pub skipped: bool,
    cursor: Cursor,
}

#[expect(
    clippy::disallowed_types,
    reason = "one boxed cursor for structural, regex and filtered searches, leaving plain literals inline"
)]
enum Cursor {
    Literal(Scan),
    Comments(Box<Comments>),
    Scoped(Box<Scoped>),
    Records(Box<Find>),
    Lines(Box<Find>),
    Fields(Box<Fields>),
    Document(Box<KeyDomain>),
    Regex(Box<Window>),
    Empty,
}

struct Window {
    stream: Stream,
    low: usize,
    width: usize,
}

impl Window {
    fn new(re: &Regex, direction: Direction, floor: usize, origin: Option<usize>) -> Self {
        let width = LIMIT;
        let (low, high, order) = match direction {
            Direction::Forward => (
                origin.unwrap_or(floor).max(floor),
                usize::MAX,
                Order::Forward,
            ),
            Direction::Backward => {
                let high = origin.expect("reverse upper bound");
                (
                    floor.max(high.saturating_sub(width - 1)),
                    high,
                    Order::Backward,
                )
            }
        };
        Self {
            stream: re.stream(order, low..=high),
            low,
            width,
        }
    }

    fn step(
        &mut self,
        re: &Regex,
        pages: &mut Pages,
        file: usize,
        backwards: bool,
        waiting: &mut bool,
    ) -> io::Result<Progress> {
        let offset = self.stream.next_offset();
        let start = pages.start();
        let end = pages.end();
        let live = pages.is_live();
        if (offset as u64) < start {
            return Ok(Progress::Stop("history expired"));
        }
        if offset as u64 > end {
            *waiting = live;
            return Ok(if live {
                Progress::Pending
            } else {
                Progress::Exhausted
            });
        }
        let bytes = pages.window(offset as u64)?;
        let at_end = offset as u64 + bytes.len() as u64 == end;
        let status = self
            .stream
            .feed(offset, bytes, at_end && !live, 65536)
            .map_err(|_| io::Error::other("inconsistent regex input"))?;
        Ok(match status {
            Status::Yield => Progress::Pending,
            Status::NeedInput => {
                *waiting = at_end;
                Progress::Pending
            }
            Status::Hit(span) if (span.start as u64) < start => Progress::Stop("history expired"),
            Status::Hit(span) => Progress::Found(Hit {
                file,
                start: span.start as u64,
                end: span.end as u64,
            }),
            Status::Exhausted => Progress::Stop("regex budget exhausted"),
            Status::Miss if backwards && self.low as u64 > start => {
                // Charge a long failing suffix to the next interval of
                // fresh starts. A search beginning in the middle should
                // not replay that same suffix for each small block.
                let high = self.low - 1;
                let scanned = self.stream.next_offset().saturating_sub(self.low);
                self.width = self.width.saturating_mul(2).max(scanned);
                self.low = usize::try_from(start)
                    .expect("source offset")
                    .max(self.low.saturating_sub(self.width));
                self.stream = re.stream(Order::Backward, self.low..=high);
                Progress::Pending
            }
            Status::Miss => Progress::Exhausted,
        })
    }
}

impl Cursor {
    #[expect(
        clippy::disallowed_types,
        reason = "allocate a single bounded cursor for structural or regex search"
    )]
    fn new(
        doc: &Document,
        query: &Query,
        direction: Direction,
        origin: Option<u64>,
        repeat: Option<Hit>,
    ) -> Self {
        let pages = &doc.pages;
        let first = pages.start();
        if let Query::Regex(re, Scope::Comments) = query {
            return Self::Scoped(Box::new(Scoped::new(
                re,
                direction,
                first,
                pages.end(),
                origin,
                repeat,
            )));
        }
        let origin = if repeat.is_some() && direction == Direction::Backward {
            let Some(at) = origin.and_then(|n| n.checked_sub(1)) else {
                return Self::Empty;
            };
            Some(at)
        } else {
            origin
        };
        match query {
            Query::Literal(pattern, scope) => {
                let len = pattern.bytes().len();
                let end = pages.end().saturating_sub((len - 1) as u64);
                let starts = match direction {
                    Direction::Forward => origin.unwrap_or(first).max(first)..u64::MAX,
                    Direction::Backward => {
                        first..origin.map_or(end, |at| end.min(at.saturating_add(1)))
                    }
                };
                match scope {
                    Scope::Column(..) => unreachable!("column queries use a single table"),
                    Scope::Source => Self::Literal(Scan::new(direction, starts, len)),
                    Scope::Comments => Self::Comments(Box::new(Comments::new(direction, starts))),
                }
            }
            Query::Key(_) if doc.records() => {
                Self::Lines(Box::new(Find::source(pages, direction, origin)))
            }
            Query::Key(_) if doc.json() => {
                let starts = match direction {
                    Direction::Forward => origin.unwrap_or(0)..u64::MAX,
                    Direction::Backward => {
                        0..origin.unwrap_or_else(|| pages.end()).saturating_add(1)
                    }
                };
                Self::Document(Box::new(KeyDomain::new(0, starts, direction)))
            }
            Query::Key(_) => Self::Empty,
            Query::Regex(re, _) => {
                let at = match direction {
                    Direction::Forward => origin,
                    Direction::Backward => {
                        Some(origin.unwrap_or_else(|| pages.end()).min(pages.end()))
                    }
                };
                if direction == Direction::Backward && at.is_some_and(|high| high < first) {
                    return Self::Empty;
                }
                let index = |n| usize::try_from(n).expect("64-bit source offset");
                Self::Regex(Box::new(Window::new(
                    re,
                    direction,
                    index(first),
                    at.map(index),
                )))
            }
        }
    }
}

impl Job {
    pub fn new(
        doc: &Document,
        query: &Query,
        direction: Direction,
        file: usize,
        origin: Option<u64>,
        repeat: Option<Hit>,
        preview: Option<&mut Evidence>,
    ) -> Self {
        let pages = &doc.pages;
        let cursor = if let (Some(memory), Query::Literal(pattern, Scope::Source), Some(at)) =
            (preview, query, origin)
        {
            Cursor::Literal(memory.scan(0, direction, at, pages.end(), pattern))
        } else {
            Cursor::new(doc, query, direction, origin, repeat)
        };
        Self {
            direction,
            file,
            cursor,
            waiting: false,
            extent: Extent::Full,
            skipped: false,
        }
    }

    #[expect(
        clippy::disallowed_types,
        reason = "one resumable matcher only for active filtered search"
    )]
    pub fn filtered(
        pages: &Pages,
        direction: Direction,
        file: usize,
        head: Option<u64>,
        repeat: Option<u64>,
    ) -> Self {
        Self {
            direction,
            file,
            waiting: false,
            extent: match head {
                None => Extent::Wrapped,
                Some(at)
                    if direction == Direction::Backward
                        || repeat.is_some()
                        || at > pages.start() =>
                {
                    Extent::Partial
                }
                Some(_) => Extent::Full,
            },
            skipped: false,
            cursor: Cursor::Records(Box::new(Find::new(pages, direction, head, repeat))),
        }
    }

    #[expect(
        clippy::disallowed_types,
        reason = "one resumable cursor per column search"
    )]
    pub fn column(
        doc: &Document,
        column: Column,
        direction: Direction,
        origin: Option<u64>,
        repeat: Option<Hit>,
    ) -> Self {
        let pages = &doc.pages;
        let starts = match direction {
            Direction::Forward => {
                repeat.map_or_else(
                    || origin.unwrap_or_else(|| pages.start()),
                    |hit| hit.start + 1,
                )..u64::MAX
            }
            Direction::Backward => {
                0..repeat.map_or_else(
                    || origin.unwrap_or_else(|| pages.end()).saturating_add(1),
                    |hit| hit.start,
                )
            }
        };
        let extent = if origin.is_none() {
            Extent::Wrapped
        } else if repeat.is_some() || starts.start > pages.start() || starts.end < pages.end() {
            Extent::Partial
        } else {
            Extent::Full
        };
        Self {
            direction,
            file: column.file,
            waiting: false,
            extent,
            skipped: false,
            cursor: Cursor::Fields(Box::new(Fields::new(doc, column, direction, starts))),
        }
    }

    pub const fn field_row(&self) -> Option<u64> {
        if let Cursor::Fields(scan) = &self.cursor {
            scan.hit_row
        } else {
            None
        }
    }

    pub fn row(&self) -> Option<u64> {
        if let Cursor::Records(find) = &self.cursor {
            Some(find.head)
        } else {
            None
        }
    }

    pub fn keep(&self, query: &Query, end: u64) -> u64 {
        match (&self.cursor, query) {
            (Cursor::Records(find), _) => find.head,
            (Cursor::Lines(find), _) => find.keep(),
            (Cursor::Fields(find), _) => find.keep(),
            (Cursor::Document(keys), _) => keys.keep(),
            (Cursor::Regex(window), _) => (window.stream.earliest_start() as u64).min(end),
            (Cursor::Scoped(scan), _) => scan.keep(end),
            (Cursor::Comments(scan), Query::Literal(pattern, _)) => {
                scan.keep(end, pattern.bytes().len())
            }
            (_, Query::Literal(pattern, _)) => end.saturating_sub(pattern.bytes().len() as u64 - 1),
            _ => end,
        }
    }

    pub fn step(
        &mut self,
        docs: &mut [Document],
        query: &Query,
        mut evidence: Option<&mut Evidence>,
        view: Option<&mut View>,
        stop: &mut impl FnMut() -> bool,
    ) -> io::Result<Progress> {
        if let Cursor::Records(find) = &mut self.cursor {
            let Some(view) = view.filter(|v| v.active && v.filtered()) else {
                return Ok(Progress::Stop("filter changed"));
            };
            let progress = find.step(
                self.file,
                Some(view),
                &mut docs[self.file].pages,
                query,
                &mut self.waiting,
                stop,
            )?;
            self.skipped |= find.skipped;
            return Ok(progress);
        }
        for _ in 0..4 {
            let doc = &mut docs[self.file];
            doc.pages.verify()?;
            match (&mut self.cursor, query) {
                (Cursor::Fields(scan), Query::Literal(pattern, Scope::Column(_, quotes))) => {
                    return scan.step(&mut doc.pages, pattern, *quotes, &mut self.waiting);
                }
                (Cursor::Document(scan), Query::Key(key)) => {
                    let result =
                        scan.document(&mut doc.pages, key, self.file, &mut self.waiting)?;
                    if !matches!(result, Progress::Exhausted) {
                        return Ok(result);
                    }
                }
                (Cursor::Lines(find), Query::Key(_)) => {
                    let result = find.step(
                        self.file,
                        None,
                        &mut doc.pages,
                        query,
                        &mut self.waiting,
                        stop,
                    )?;
                    self.skipped |= find.skipped;
                    if !matches!(result, Progress::Exhausted) {
                        return Ok(result);
                    }
                }
                (Cursor::Scoped(scan), Query::Regex(_, Scope::Comments)) => {
                    let status = scan.step(doc, self.file, &mut self.waiting)?;
                    if !matches!(status, Progress::Exhausted) {
                        return Ok(status);
                    }
                }
                (Cursor::Comments(scan), Query::Literal(pattern, Scope::Comments)) => {
                    let status = scan.step(doc, pattern, self.file, &mut self.waiting)?;
                    if !matches!(status, Progress::Exhausted) {
                        return Ok(status);
                    }
                }
                (Cursor::Literal(scan), Query::Literal(pattern, Scope::Source)) => {
                    match literal(
                        scan,
                        pattern,
                        &mut doc.pages,
                        self.file,
                        evidence.as_deref_mut(),
                        &mut self.waiting,
                        self.direction,
                    )? {
                        Progress::Pending if !self.waiting => continue,
                        Progress::Exhausted => (),
                        other => return Ok(other),
                    }
                }
                (Cursor::Regex(window), Query::Regex(re, _)) => {
                    let status = window.step(
                        re,
                        &mut doc.pages,
                        self.file,
                        self.direction == Direction::Backward,
                        &mut self.waiting,
                    )?;
                    if !matches!(status, Progress::Exhausted) {
                        return Ok(status);
                    }
                }
                (Cursor::Empty, _) => (),
                _ => unreachable!("edits discard the previous cursor"),
            }
            let next = match self.direction {
                Direction::Forward => self.file + 1,
                Direction::Backward => self.file.wrapping_sub(1),
            };
            let Some(doc) = docs.get(next) else {
                return Ok(Progress::Exhausted);
            };
            self.file = next;
            self.cursor = Cursor::new(doc, query, self.direction, None, None);
            if !matches!(query, Query::Literal(_, Scope::Source)) {
                return Ok(Progress::Pending);
            }
        }
        Ok(Progress::Pending)
    }
}

fn literal(
    scan: &mut Scan,
    pattern: &Pattern,
    pages: &mut Pages,
    file: usize,
    evidence: Option<&mut Evidence>,
    waiting: &mut bool,
    direction: Direction,
) -> io::Result<Progress> {
    if let Some(window) = scan.next_window(LIMIT) {
        if window.start < pages.start() {
            return Ok(Progress::Stop("history expired"));
        }
        if window.start < pages.end() {
            let count = usize::try_from(window.end.min(pages.end()) - window.start)
                .expect("bounded source window");
            let bytes = pages.window(window.start)?;
            let found = scan.feed(pattern, &bytes[..count]);
            if let Some(memory) = evidence {
                memory.record(scan, found);
            }
            if let Some(start) = found {
                if start < pages.start() {
                    return Ok(Progress::Stop("history expired"));
                }
                return Ok(Progress::Found(Hit {
                    file,
                    start,
                    end: start + pattern.bytes().len() as u64,
                }));
            }
            return Ok(Progress::Pending);
        }
        if pages.is_live() && direction == Direction::Forward {
            *waiting = true;
            return Ok(Progress::Pending);
        }
    }
    Ok(Progress::Exhausted)
}
