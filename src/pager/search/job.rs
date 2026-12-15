//! Schedule one source at a time. A cursor can finish its eligible starts
//! before the source ends, or need context beyond the last eligible start.
use super::scoped::Scoped;
use super::{Column, Document, Hit, KeyDomain, Member, Query, Scope, fields::Fields};
use crate::pager::records::{Find, View};
use crate::pager::syntax::Comments;
use lodestone_regex::{Order, Progress as Status, Regex, Stream};
use lodestone_search::{Direction, Evidence, Pattern, Scan};
use qat_source::pages::{LIMIT, Pages};
use std::io;
use std::ops::Range;

pub enum Progress {
    Pending,
    Found(Hit),
    Member { key: Hit, value: Hit },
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
    /// The current and the saved pair, each checked by the key scan of
    /// its own regular document, and whether a completed scan refuted it.
    held: [Option<Member>; 2],
    refuted: [bool; 2],
}

#[expect(
    clippy::disallowed_types,
    reason = "one boxed cursor for structural, regex and filtered searches, leaving plain literals inline"
)]
enum Cursor {
    Literal(Scan),
    Comments(Box<Comments>),
    Scoped(Box<Scoped>),
    Records(Box<Replay<Find, RecordOrigin>>),
    Lines(Box<Replay<Find, Option<u64>>>),
    Fields(Box<Replay<Fields>>),
    Document(Box<Replay<KeyDomain>>),
    Regex(Box<Window>),
    Empty,
}

/// Keep the original bounds even if a scan has already narrowed its
/// remaining work. Table history can predate any search, so each new
/// cursor starts with the generation of the open handle.
struct Replay<T, Origin = Range<u64>> {
    scan: T,
    origin: Origin,
    generation: u64,
}

#[derive(Clone, Copy)]
struct RecordOrigin {
    head: Option<u64>,
    repeat: Option<u64>,
}

impl RecordOrigin {
    fn restart(self, pages: &Pages, direction: Direction) -> Find {
        let mut scan = Find::new(pages, direction, self.head, self.repeat);
        // An empty regex hit at EOF still belongs to the final record.
        // Use its saved row when no byte follows it.
        let hit = self.repeat.filter(|&at| at < pages.end());
        scan.realign(pages, hit.or(self.head));
        scan
    }
}

impl<T, Origin: Clone> Replay<T, Origin> {
    const fn new(scan: T, origin: Origin) -> Self {
        Self {
            scan,
            origin,
            generation: 0,
        }
    }

    fn verify(
        &mut self,
        doc: &mut Document,
        restart: impl FnOnce(&T, &Document, Origin) -> T,
    ) -> io::Result<()> {
        let generation = doc.pages.verify_replay()?;
        if generation != self.generation {
            self.scan = restart(&self.scan, doc, self.origin.clone());
            self.generation = generation;
        }
        Ok(())
    }

    /// A write during the last grant can invalidate a miss or a diagnostic
    /// just as easily as a hit. Check before publishing any terminal answer.
    /// Yield on change. The next grant rebuilds from the original bounds.
    fn advance(
        &mut self,
        pages: &mut Pages,
        step: impl FnOnce(&mut T, &mut Pages) -> io::Result<Progress>,
    ) -> io::Result<Progress> {
        let result = step(&mut self.scan, pages)?;
        if !matches!(result, Progress::Pending) && pages.verify_replay()? != self.generation {
            return Ok(Progress::Pending);
        }
        Ok(result)
    }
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
    fn verify(&mut self, doc: &mut Document, direction: Direction) -> io::Result<()> {
        match self {
            Self::Fields(fields) => fields.verify(doc, Fields::restart_file),
            Self::Document(keys) => {
                keys.verify(doc, |old, _, starts| old.restart(starts, direction))
            }
            Self::Lines(lines) => lines.verify(doc, |_, doc, origin| {
                Find::source(&doc.pages, direction, origin)
            }),
            _ => doc.pages.verify(),
        }
    }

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
                let scan = Find::source(pages, direction, origin);
                Self::Lines(Box::new(Replay::new(scan, origin)))
            }
            Query::Key(_) if doc.json() => {
                let starts = match direction {
                    Direction::Forward => origin.unwrap_or(0)..u64::MAX,
                    Direction::Backward => {
                        0..origin.unwrap_or_else(|| pages.end()).saturating_add(1)
                    }
                };
                let scan = KeyDomain::document_scan(starts.clone(), direction);
                Self::Document(Box::new(Replay::new(scan, starts)))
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
            held: [None; 2],
            refuted: [false; 2],
        }
    }

    /// Check these pairs wherever this job validates their regular JSON
    /// document. Only a complete scan without a syntax error can refute
    /// one. Cancellation, a depth limit or a detected change publishes
    /// nothing.
    pub fn hold(&mut self, docs: &[Document], held: [Option<Member>; 2]) {
        self.held = held;
        self.attach(&docs[self.file]);
    }

    fn attach(&mut self, doc: &Document) {
        let Cursor::Document(keys) = &mut self.cursor else {
            return;
        };
        if doc.pipe.is_some() {
            return;
        }
        for (slot, member) in self.held.iter().enumerate() {
            if let Some(m) = member.filter(|m| m.key.file == self.file) {
                keys.scan
                    .hold(slot, m.key.start..m.key.end, m.value.start..m.value.end);
            }
        }
    }

    /// Key spans of the held pairs that a completed scan refuted.
    pub fn refuted(&self) -> [Option<Hit>; 2] {
        let mut refuted = [None; 2];
        for (out, (member, yes)) in refuted.iter_mut().zip(self.held.iter().zip(self.refuted)) {
            *out = member.filter(|_| yes).map(|m| m.key);
        }
        refuted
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
            held: [None; 2],
            refuted: [false; 2],
            cursor: Cursor::Records(Box::new(Replay::new(
                Find::new(pages, direction, head, repeat),
                RecordOrigin { head, repeat },
            ))),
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
        let scan = Fields::new(doc, column, direction, starts.clone());
        Self {
            direction,
            file: column.file,
            waiting: false,
            extent,
            skipped: false,
            held: [None; 2],
            refuted: [false; 2],
            cursor: Cursor::Fields(Box::new(Replay::new(scan, starts))),
        }
    }

    pub const fn field_row(&self) -> Option<u64> {
        if let Cursor::Fields(fields) = &self.cursor {
            fields.scan.hit_row
        } else {
            None
        }
    }

    pub fn row(&self) -> Option<u64> {
        if let Cursor::Records(find) = &self.cursor {
            Some(find.scan.head)
        } else {
            None
        }
    }

    pub fn keep(&self, query: &Query, end: u64) -> u64 {
        match (&self.cursor, query) {
            (Cursor::Records(find), _) => find.scan.head,
            (Cursor::Lines(find), _) => find.scan.keep(),
            (Cursor::Fields(find), _) => find.scan.keep(),
            (Cursor::Document(keys), _) => keys.scan.keep(),
            (Cursor::Regex(window), _) => (window.stream.earliest_start() as u64).min(end),
            (Cursor::Scoped(scan), _) => scan.keep(end),
            (Cursor::Comments(scan), Query::Literal(pattern, _)) => {
                scan.keep(end, pattern.bytes().len())
            }
            (_, Query::Literal(pattern, _)) => end.saturating_sub(pattern.bytes().len() as u64 - 1),
            _ => end,
        }
    }

    /// `names` decodes the held pairs, as in [`KeyDomain::document`].
    pub fn step(
        &mut self,
        docs: &mut [Document],
        query: &Query,
        names: [Option<&lodestone_json::Key>; 2],
        mut evidence: Option<&mut Evidence>,
        view: Option<&mut View>,
        stop: &mut impl FnMut() -> bool,
    ) -> io::Result<Progress> {
        if let Cursor::Records(find) = &mut self.cursor {
            let Some(view) = view.filter(|v| v.active && v.filtered()) else {
                return Ok(Progress::Stop("filter changed"));
            };
            let doc = &mut docs[self.file];
            find.verify(doc, |_, doc, origin| {
                origin.restart(&doc.pages, self.direction)
            })?;
            let progress = find.advance(&mut doc.pages, |scan, pages| {
                scan.step(self.file, Some(view), pages, query, &mut self.waiting, stop)
            })?;
            if !matches!(progress, Progress::Pending) {
                self.skipped = find.scan.skipped;
            }
            return Ok(progress);
        }
        for _ in 0..4 {
            let doc = &mut docs[self.file];
            self.cursor.verify(doc, self.direction)?;
            let result = match (&mut self.cursor, query) {
                (Cursor::Fields(fields), Query::Literal(pattern, Scope::Column(_, quotes))) => {
                    return fields.advance(&mut doc.pages, |scan, pages| {
                        scan.step(pages, pattern, *quotes, &mut self.waiting)
                    });
                }
                (Cursor::Document(keys), Query::Key(key)) => {
                    let result = keys.advance(&mut doc.pages, |scan, pages| {
                        scan.document(pages, key, names, self.file, &mut self.waiting)
                    })?;
                    // Settled by the grant that published it. Keep it
                    // while the job continues into another file.
                    if !matches!(result, Progress::Pending) {
                        for (old, new) in self.refuted.iter_mut().zip(keys.scan.refuted) {
                            *old |= new;
                        }
                    }
                    result
                }
                (Cursor::Lines(find), Query::Key(_)) => {
                    let result = find.advance(&mut doc.pages, |scan, pages| {
                        scan.step(self.file, None, pages, query, &mut self.waiting, stop)
                    })?;
                    // A pending operand can still restart. Only carry
                    // settled diagnostics across operand boundaries.
                    if !matches!(result, Progress::Pending) {
                        self.skipped |= find.scan.skipped;
                    }
                    result
                }
                (Cursor::Scoped(scan), Query::Regex(_, Scope::Comments)) => {
                    scan.step(doc, self.file, &mut self.waiting)?
                }
                (Cursor::Comments(scan), Query::Literal(pattern, Scope::Comments)) => {
                    scan.step(doc, pattern, self.file, &mut self.waiting)?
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
                        other => other,
                    }
                }
                (Cursor::Regex(window), Query::Regex(re, _)) => window.step(
                    re,
                    &mut doc.pages,
                    self.file,
                    self.direction == Direction::Backward,
                    &mut self.waiting,
                )?,
                (Cursor::Empty, _) => Progress::Exhausted,
                _ => unreachable!("edits discard the previous cursor"),
            };
            if !matches!(result, Progress::Exhausted) {
                return Ok(result);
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
            self.attach(doc);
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

#[test]
fn a_new_document_scan_rereads_a_cached_head() -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::FileExt;

    let path = std::env::temp_dir().join(format!("qat-resident-{}", std::process::id()));
    let mut file = std::fs::File::create_new(&path)?;
    std::fs::remove_file(path)?;
    file.write_all(br#"{"id":0,"id":1,"id":2} "#)?;
    // Past one grant, so the second page is never the cached head.
    file.write_all(&vec![b' '; 4 * LIMIT])?;
    let modified = file.metadata()?.modified()?;
    let mut key = lodestone_json::Key::default();
    key.replace("id").expect("short key");
    let mut pages = Pages::file(file.try_clone()?)?;
    // Ctrl-P from the key at 16. Run grants until the scan settles.
    let previous = |pages: &mut Pages, document: bool| -> io::Result<(Option<u64>, usize)> {
        let mut scan = if document {
            KeyDomain::document_scan(0..16, Direction::Backward)
        } else {
            KeyDomain::new(0, 0..16, Direction::Backward)
        };
        for grants in 1.. {
            match scan.document(pages, &key, [None; 2], 0, &mut false)? {
                Progress::Pending => (),
                Progress::Member { key, .. } => return Ok((Some(key.start), grants)),
                Progress::Malformed => return Ok((None, grants)),
                _ => panic!("unexpected search result"),
            }
        }
        unreachable!()
    };
    // Unchanged: the same answer, two grants and no new generation.
    assert_eq!(previous(&mut pages, true)?, (Some(9), 2));
    pages.window(0)?;
    assert_eq!(
        (pages.resident_head(), pages.replay_generation()),
        (4 * LIMIT as u64, 0)
    );
    let rewrite = |at: u64, byte: &[u8]| -> io::Result<()> {
        file.write_all_at(byte, at)?;
        file.set_modified(modified)
    };

    // The key at 9 becomes another name. Length and mtime stay.
    rewrite(10, b"x")?;
    // A scan that trusts the cached page still answers from it.
    assert_eq!(previous(&mut pages, false)?, (Some(9), 2));
    assert_eq!(pages.replay_generation(), 0);

    // Cache the revised head, then put the key back. A new document scan
    // compares as it validates, within the same grants.
    assert_eq!(pages.window(0)?[10], b'x');
    rewrite(10, b"d")?;
    assert_eq!(pages.window(0)?[10], b'x', "the page survives");
    assert_eq!(previous(&mut pages, true)?, (Some(9), 2));
    assert_eq!(pages.replay_generation(), 1);
    pages.window(0)?;
    assert_eq!(previous(&mut pages, true)?, (Some(9), 2));
    assert_eq!(pages.replay_generation(), 1, "equal bytes are no change");

    // Invalid JSON in the head is a diagnostic with a new generation.
    pages.window(0)?;
    rewrite(22, b"!")?;
    assert_eq!(previous(&mut pages, true)?.0, None);
    assert_eq!(pages.replay_generation(), 2);

    // Beyond the cached head the scan reads the file as before. The fresh
    // bytes are validated. No generation is claimed for them.
    pages.window(0)?;
    rewrite(22, b" ")?;
    assert_eq!(previous(&mut pages, true)?, (Some(9), 2));
    assert_eq!(pages.replay_generation(), 3);
    pages.window(0)?;
    rewrite(4 * LIMIT as u64 + 5, b"!")?;
    assert_eq!(previous(&mut pages, true)?.0, None);
    assert_eq!(pages.replay_generation(), 3);
    Ok(())
}

#[test]
fn only_a_settling_grant_rechecks_the_file() -> io::Result<()> {
    use std::io::Write;

    let path = std::env::temp_dir().join(format!("qat-publication-{}", std::process::id()));
    let mut file = std::fs::File::create_new(&path)?;
    std::fs::remove_file(path)?;
    let input = br#"{"id":1}"#;
    file.write_all(input)?;
    file.write_all(&vec![b' '; 4 * LIMIT + 1 - input.len()])?;
    let mut key = lodestone_json::Key::default();
    key.replace("id").expect("short key");
    for pending in [true, false] {
        // Pad past a grant, then reuse the same document without padding.
        if !pending {
            file.set_len(input.len() as u64)?;
        }
        let mut pages = Pages::file(file.try_clone()?)?;
        let mut replay = Replay::new(KeyDomain::new(0, 0..u64::MAX, Direction::Forward), ());
        let result = replay.advance(&mut pages, |scan, pages| {
            let outcome = scan.document(pages, &key, [None; 2], 0, &mut false)?;
            if pending {
                assert!(matches!(outcome, Progress::Pending));
            } else {
                assert!(matches!(
                    outcome,
                    Progress::Member {
                        key: Hit {
                            start: 2,
                            end: 4,
                            ..
                        },
                        value: Hit {
                            start: 6,
                            end: 7,
                            ..
                        },
                    }
                ));
            }
            // Force a visible change even on coarse filesystem clocks.
            file.set_len(pages.end() + 1)?;
            Ok(outcome)
        });
        if pending {
            assert!(matches!(result?, Progress::Pending));
        } else {
            assert_eq!(
                result.err().expect("file grew").to_string(),
                "file changed while reading"
            );
        }
    }
    Ok(())
}
