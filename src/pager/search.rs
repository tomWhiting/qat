//! Search source bytes independently of rendering and line rank. A job owns
//! one cursor at a time. A live producer can resume the same partial match.

use std::io::{self, Write};

mod job;
mod keys;
pub(super) use job::Progress;
use job::{Extent, Job};
pub(super) use keys::Keys as KeyDomain;
use lodestone_json::Key;
use lodestone_regex::{Error, ErrorKind, Regex};
use lodestone_search::{Direction, Evidence, Pattern};
use qat_session::Bindings;
use qat_view::rows::suffix;

use super::Place;
use super::document::Document;

#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub file: usize,
    pub start: u64,
    pub end: u64,
}

#[derive(Clone, Copy)]
pub(super) struct Bookmark {
    pub top: Place,
    pub end: Option<Place>,
    pub hit: Option<Hit>,
    pub cell: Option<Hit>,
    pub origin: (usize, u64),
    pub column: Option<usize>,
}

struct Prompt {
    // Scoped to this fixed origin and its one open regular file. Dropping
    // the prompt discards all observations, even on cancellation.
    evidence: Evidence,
    direction: Direction,
    saved: Bookmark,
    previous: Option<Query>,
    mode: Mode,
    error: Option<Error>,
    boundary: Option<Direction>,
    message: &'static str,
}

pub(super) enum Edit {
    Restore(Bookmark),
    Preview(Bookmark, Direction),
    Jump(Direction),
    Stay,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Source,
    Regex,
    Comments,
    Key,
}

impl Mode {
    fn toggle(self, mode: Self) -> Self {
        if self == mode { Self::Source } else { mode }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Scope {
    Source,
    Comments,
}

pub(super) enum Query {
    Literal(Pattern, Scope),
    Regex(Regex),
    Key(Key),
}

#[expect(
    clippy::disallowed_types,
    reason = "one reusable query limited by max_query_bytes"
)]
pub(super) struct Search {
    pub keys: Bindings,
    editing: Option<Prompt>,
    query: Vec<u8>,
    pub limit: usize,
    default_regex: bool,
    rejected: bool,
    pattern: Option<Query>,
    job: Option<Job>,
    boundary: Option<Direction>,
    pub message: &'static str,
}

impl Search {
    #[expect(
        clippy::disallowed_types,
        reason = "empty prompt allocates only on first input"
    )]
    pub const fn new(keys: Bindings, limit: usize, default_regex: bool) -> Self {
        Self {
            keys,
            limit,
            default_regex,
            editing: None,
            query: Vec::new(),
            rejected: false,
            pattern: None,
            job: None,
            boundary: None,
            message: "",
        }
    }

    pub const fn active(&self) -> bool {
        matches!(&self.job, Some(job) if !job.waiting)
    }

    pub fn paused(&self, docs: &[Document], top: super::Place) -> Option<(usize, u64)> {
        let job = self.job.as_ref().filter(|job| job.waiting)?;
        let pages = &docs[job.file].pages;
        let protect = if job.file == top.file {
            top.byte
        } else {
            pages.start()
        };
        let pattern = self.pattern.as_ref()?;
        pages
            .paused(protect)
            .then(|| (job.file, job.keep(pattern, pages.end()).max(pages.start())))
    }

    // Key search can need bytes before the viewport for validation or
    // reverse replay. While scanning hold the floor, while waiting retain
    // the unfinished record or earliest possible JSON key.
    pub fn key_floor(&self, file: usize, docs: &[Document]) -> Option<u64> {
        let job = self.job.as_ref().filter(|j| j.file == file)?;
        let query = self
            .pattern
            .as_ref()
            .filter(|q| matches!(q, Query::Key(_)))?;
        let pages = &docs[file].pages;
        Some(if job.waiting {
            job.keep(query, pages.end()).max(pages.start())
        } else {
            pages.start()
        })
    }

    pub const fn wake(&mut self) {
        if let Some(job) = &mut self.job {
            job.waiting = false;
        }
    }

    pub fn cancel(&mut self) {
        self.job = None;
        self.editing = None;
        self.boundary = None;
        self.message = "";
    }

    pub const fn editing(&self) -> Option<Direction> {
        match &self.editing {
            Some(prompt) => Some(prompt.direction),
            None => None,
        }
    }

    pub const fn saved_top(&self) -> Option<Place> {
        match &self.editing {
            Some(prompt) => Some(prompt.saved.top),
            None => None,
        }
    }

    pub fn prompt(&mut self, direction: Direction, saved: Bookmark) {
        self.editing = Some(Prompt {
            evidence: Evidence::new(),
            saved,
            direction,
            previous: self.pattern.take(),
            mode: if self.default_regex {
                Mode::Regex
            } else {
                Mode::Source
            },
            error: None,
            boundary: self.boundary.take(),
            message: if self.job.is_some() { "" } else { self.message },
        });
        self.job = None;
        self.message = "";
        self.query.clear();
        self.rejected = false;
    }

    /// Preview every complete edit against the same origin. Accepting a
    /// preview keeps its cursor, including a partial live match or cold scan.
    pub fn edit(&mut self, key: u8) -> io::Result<Edit> {
        let prompt = self.editing.as_mut().expect("open prompt");
        let saved = prompt.saved;
        let direction = prompt.direction;
        match key {
            27 => {
                let old = self.editing.take().expect("open prompt");
                self.job = None;
                self.pattern = old.previous;
                self.boundary = old.boundary;
                self.message = old.message;
                return Ok(Edit::Restore(saved));
            }
            b'\r' | b'\n' => {
                if prompt.error.is_some() {
                    return Ok(Edit::Stay);
                }
                if self.rejected || str::from_utf8(&self.query).is_err() {
                    self.rejected = true;
                    return Ok(Edit::Stay);
                }
                let old = self.editing.take().expect("open prompt");
                if self.query.is_empty() {
                    self.pattern = old.previous;
                    return Ok(Edit::Preview(saved, direction));
                }
                return Ok(Edit::Stay);
            }
            14 | 16 if self.pattern.is_some() && self.job.is_none() && !self.rejected => {
                return Ok(Edit::Jump(if key == 14 {
                    Direction::Forward
                } else {
                    Direction::Backward
                }));
            }
            11 => prompt.mode = prompt.mode.toggle(Mode::Key),
            18 => prompt.mode = prompt.mode.toggle(Mode::Regex),
            20 => prompt.mode = prompt.mode.toggle(Mode::Comments),
            21 => {
                self.rejected = false;
                self.query.clear();
            }
            8 | 127 => {
                if !self.rejected {
                    while self.query.pop().is_some_and(|b| b & 0xc0 == 0x80) {}
                }
                self.rejected = false;
            }
            0..=31 => return Ok(Edit::Stay),
            _ if self.query.len() == self.limit => self.rejected = true,
            _ if !self.rejected => {
                if self.query.len() == self.query.capacity() {
                    let grow = self.query.len().max(32).min(self.limit - self.query.len());
                    self.query
                        .try_reserve_exact(grow)
                        .map_err(io::Error::other)?;
                }
                self.query.push(key);
            }
            _ => return Ok(Edit::Stay),
        }
        self.job = None;
        self.boundary = None;
        self.message = "";
        prompt.error = None;
        if self.rejected || self.query.is_empty() || str::from_utf8(&self.query).is_err() {
            self.pattern = None;
            return Ok(Edit::Restore(saved));
        }
        let mode = prompt.mode;
        if let Some(error) = self.compile(mode)? {
            self.editing.as_mut().expect("open prompt").error = Some(error);
            return Ok(Edit::Restore(saved));
        }
        Ok(Edit::Preview(saved, direction))
    }

    fn compile(&mut self, mode: Mode) -> io::Result<Option<Error>> {
        if mode == Mode::Key {
            let mut name = match self.pattern.take() {
                Some(Query::Key(name)) => name,
                _ => Key::default(),
            };
            name.replace(str::from_utf8(&self.query).expect("complete query"))
                .map_err(io::Error::other)?;
            self.pattern = Some(Query::Key(name));
        } else if mode == Mode::Regex {
            match Regex::new(&self.query) {
                Ok(re) => self.pattern = Some(Query::Regex(re)),
                Err(error) => {
                    self.pattern = None;
                    return Ok(Some(error));
                }
            }
        } else {
            let scope = if mode == Mode::Comments {
                Scope::Comments
            } else {
                Scope::Source
            };
            if let Some(Query::Literal(pattern, current)) = &mut self.pattern {
                pattern.replace(&self.query)?;
                *current = scope;
            } else {
                self.pattern = Some(Query::Literal(Pattern::new(&self.query)?, scope));
            }
        }
        Ok(None)
    }

    pub fn draw_prompt(
        &self,
        direction: Direction,
        cols: usize,
        out: &mut impl Write,
    ) -> io::Result<()> {
        let key = if direction == Direction::Forward {
            self.keys.forward
        } else {
            self.keys.backward
        };
        let prefix = [key, b' '];
        out.write_all(&prefix[..cols.min(2)])?;
        let prompt = self.editing.as_ref().expect("open prompt");
        let mut room = cols.saturating_sub(2);
        if prompt.mode == Mode::Regex {
            let mut buffer = [0; 96];
            let mut label = &mut buffer[..];
            label.write_all(b"regex ")?;
            if let Some(error) = &prompt.error {
                let kind = match error.kind {
                    ErrorKind::Syntax => "syntax",
                    ErrorKind::Unsupported => "unsupported",
                    ErrorKind::VariableWidth => "variable width",
                    ErrorKind::Limit => "limit",
                };
                write!(label, "{kind} {}..{}  ", error.span.start, error.span.end)?;
            }
            let n = room.min(96 - label.len());
            out.write_all(&buffer[..n])?;
            room -= n;
        }
        if matches!(prompt.mode, Mode::Comments | Mode::Key) {
            let label: &[u8] = if prompt.mode == Mode::Key {
                b"key "
            } else {
                b"comments "
            };
            let n = room.min(label.len());
            out.write_all(&label[..n])?;
            room -= n;
        }
        let text = if self.rejected {
            "query too long or invalid UTF-8 (Ctrl-U clears)"
        } else {
            str::from_utf8(&self.query).unwrap_or_else(|error| {
                str::from_utf8(&self.query[..error.valid_up_to()]).expect("valid prefix")
            })
        };
        let hint = match self.message {
            "key match"
            | "wrapped key match"
            | "match"
            | "wrapped match"
            | "comment match"
            | "wrapped comment match" => "  ^N next  ^P prev",
            "empty match" | "wrapped empty match" => "  empty  ^N next  ^P prev",
            "history expired" => "  history expired",
            "searching source" => "  scanning",
            "waiting for input" => "  more input",
            "no match" => "  not found",
            "no match in retained bytes" => "  absent in retained bytes",
            "start" => "  ^P wrap",
            "end" => "  ^N wrap",
            "JSON keys unavailable" => "  JSON keys unavailable",
            "invalid JSON" => "  invalid JSON",
            "JSON depth limit" => "  JSON depth limit",
            "JSON exceeds live history" => "  JSON exceeds live history",
            "skipped malformed, key match" | "skipped malformed, wrapped key match" => {
                "  skipped malformed  ^N next"
            }
            "skipped malformed, no match in retained bytes" => {
                "  skipped malformed, absent in retained bytes"
            }
            "record exceeds live history" => "  record exceeds live history",
            "skipped malformed, no match" => "  skipped malformed, not found",
            "skipped malformed, end" => "  skipped malformed  ^N wrap",
            "skipped malformed, start" => "  skipped malformed  ^P wrap",
            "comments unavailable" => "  comments unavailable",
            _ if prompt.mode == Mode::Source && self.query.is_empty() => {
                "  ^R regex  ^T comments  ^K JSON key"
            }
            _ if prompt.mode == Mode::Key && self.query.is_empty() => "  ^K source",
            _ if prompt.mode == Mode::Comments && self.query.is_empty() => "  ^T source",
            _ => "",
        };
        let hint = if room >= hint.len() + 8 { hint } else { "" };
        out.write_all(suffix(text, room - hint.len()).as_bytes())?;
        out.write_all(hint.as_bytes())
    }

    pub fn start(
        &mut self,
        docs: &[Document],
        direction: Direction,
        (file, origin): (usize, u64),
        repeat: Option<Hit>,
        filtered: bool,
    ) {
        let Some(pattern) = &self.pattern else {
            self.message = "no previous query";
            return;
        };
        let wrapped = self.boundary.take() == Some(direction);
        if filtered && matches!(pattern, Query::Literal(_, Scope::Comments)) {
            self.job = None;
            self.message = "comments unavailable";
            return;
        }
        if filtered {
            self.job = Some(Job::filtered(
                &docs[file].pages,
                direction,
                file,
                (!wrapped).then_some(origin),
                repeat.filter(|_| !wrapped).map(|h| h.start),
            ));
            self.message = "searching source";
            return;
        }
        let forward = direction == Direction::Forward;
        let (file, from) = if wrapped {
            (if forward { 0 } else { docs.len() - 1 }, None)
        } else if let Some(hit) = repeat {
            (
                hit.file,
                Some(if forward { hit.start + 1 } else { hit.start }),
            )
        } else {
            (file, Some(origin))
        };
        let pages = &docs[file].pages;
        let partial = !wrapped
            && (repeat.is_some()
                || if forward {
                    file != 0 || origin > pages.start()
                } else {
                    file + 1 != docs.len()
                        || origin
                            < pages
                                .end()
                                .saturating_sub(u64::from(matches!(pattern, Query::Literal(..))))
                });
        let preview = self
            .editing
            .as_mut()
            .filter(|_| {
                docs.len() == 1 && docs[file].pipe.is_none() && !wrapped && repeat.is_none()
            })
            .map(|prompt| &mut prompt.evidence);
        let mut job = Job::new(
            &docs[file],
            pattern,
            direction,
            file,
            from,
            repeat.is_some() && !wrapped,
            preview,
        );
        job.extent = if wrapped {
            Extent::Wrapped
        } else if partial {
            Extent::Partial
        } else {
            Extent::Full
        };
        if (wrapped || repeat.is_some())
            && let Some(prompt) = &mut self.editing
        {
            prompt.evidence.clear();
        }
        self.job = Some(job);
        self.message = "searching source";
    }

    pub fn tick(
        &mut self,
        docs: &mut [Document],
        view: Option<&mut super::records::View>,
        stop: &mut impl FnMut() -> bool,
    ) -> io::Result<Option<(Hit, Option<u64>)>> {
        let (Some(job), Some(pattern)) = (&mut self.job, &self.pattern) else {
            return Ok(None);
        };
        let mut result = None;
        let evidence = self.editing.as_mut().map(|prompt| &mut prompt.evidence);
        let comments = matches!(pattern, Query::Literal(_, Scope::Comments));
        self.message = match job.step(docs, pattern, evidence, view, stop)? {
            Progress::Pending => {
                self.message = if job.waiting {
                    "waiting for input"
                } else {
                    "searching source"
                };
                return Ok(None);
            }
            Progress::Found(hit) => {
                result = Some((hit, job.row()));
                if matches!(pattern, Query::Key(_)) {
                    match (job.skipped, job.extent == Extent::Wrapped) {
                        (true, true) => "skipped malformed, wrapped key match",
                        (true, false) => "skipped malformed, key match",
                        (false, true) => "wrapped key match",
                        (false, false) => "key match",
                    }
                } else {
                    match (
                        job.extent == Extent::Wrapped,
                        hit.start == hit.end,
                        comments,
                    ) {
                        (true, _, true) => "wrapped comment match",
                        (false, _, true) => "comment match",
                        (true, true, _) => "wrapped empty match",
                        (false, true, _) => "empty match",
                        (true, false, _) => "wrapped match",
                        (false, false, _) => "match",
                    }
                }
            }
            Progress::Malformed => "invalid JSON",
            Progress::Exhausted
                if matches!(pattern, Query::Key(_))
                    && !docs.iter().any(|d| d.json() || d.records()) =>
            {
                "JSON keys unavailable"
            }
            Progress::Stop(reason) => reason,
            Progress::Exhausted
                if comments
                    && (job.extent != Extent::Partial || docs.len() == 1)
                    && !docs.iter().any(Document::has_comments) =>
            {
                "comments unavailable"
            }
            Progress::Exhausted if job.extent == Extent::Partial => {
                self.boundary = Some(job.direction);
                match (job.direction, job.skipped) {
                    (Direction::Forward, true) => "skipped malformed, end",
                    (Direction::Backward, true) => "skipped malformed, start",
                    (Direction::Forward, false) => "end",
                    (Direction::Backward, false) => "start",
                }
            }
            Progress::Exhausted
                if docs.iter().enumerate().any(|(i, d)| {
                    (i == job.file || job.row().is_none())
                        && (d.pages.start() != 0 || d.pages.is_live())
                }) =>
            {
                if job.skipped {
                    "skipped malformed, no match in retained bytes"
                } else {
                    "no match in retained bytes"
                }
            }
            Progress::Exhausted if job.skipped => "skipped malformed, no match",
            Progress::Exhausted => "no match",
        };
        self.job = None;
        Ok(result)
    }

    pub const fn wrap_key(&self) -> Option<u8> {
        match self.boundary {
            Some(Direction::Forward) => Some(self.keys.next),
            Some(Direction::Backward) => Some(self.keys.previous),
            None => None,
        }
    }
}
