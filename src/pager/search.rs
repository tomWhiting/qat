//! Search source bytes independently of rendering and line rank. A job owns
//! one cursor at a time. A live producer can resume the same partial match.

use std::io::{self, Write};

mod column;
mod comment_match;
mod fields;
mod job;
mod keys;
mod scoped;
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
pub(super) struct Column {
    pub file: usize,
    pub dialect: qat_table::Dialect,
    pub index: u64,
    pub row: u64,
    /// An earlier logical row from this table's history. Zero means replay from the start.
    pub restart: u64,
    pub end: u64,
}

#[derive(Clone, Copy)]
pub(super) struct Bookmark {
    pub generation: u64,
    pub field: Option<Column>,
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
    field_row: Option<u64>,
    table_error: Option<u64>,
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
    CommentRegex,
    Comments,
    Key,
    Column,
}

impl Mode {
    fn toggle(self, mode: Self) -> Self {
        match (self, mode) {
            (Self::Regex, Self::Comments) | (Self::Comments, Self::Regex) => Self::CommentRegex,
            (Self::CommentRegex, Self::Regex) => Self::Comments,
            (Self::CommentRegex, Self::Comments) => Self::Regex,
            _ if self == mode => Self::Source,
            _ => mode,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Scope {
    Source,
    Comments,
    Column(Column, usize),
}

pub(super) enum Query {
    Literal(Pattern, Scope),
    Regex(Regex, Scope),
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
    repeats: fields::Repeats,
    boundary: Option<Direction>,
    pub table_error: Option<u64>,
    pub field_row: Option<u64>,
    pub message: &'static str,
}

impl Search {
    #[expect(
        clippy::disallowed_types,
        reason = "empty prompt allocates only on first input"
    )]
    pub fn new(keys: Bindings, limit: usize, default_regex: bool) -> Self {
        Self {
            keys,
            limit,
            default_regex,
            editing: None,
            query: Vec::new(),
            rejected: false,
            pattern: None,
            job: None,
            repeats: fields::Repeats::default(),
            boundary: None,
            table_error: None,
            field_row: None,
            message: "",
        }
    }

    pub const fn active(&self) -> bool {
        matches!(&self.job, Some(job) if !job.waiting)
    }

    /// Space releases a source selection. Until then, keep the full
    /// logical row available to reopen a multiline hit as a table.
    pub fn protect(&self, top: u64) -> u64 {
        self.field_row.map_or(top, |row| top.min(row))
    }

    pub fn paused(&self, docs: &[Document], top: super::Place) -> Option<(usize, u64)> {
        let job = self.job.as_ref().filter(|job| job.waiting)?;
        let pages = &docs[job.file].pages;
        let protect = if job.file == top.file {
            self.protect(top.byte)
        } else {
            pages.start()
        };
        let pattern = self.pattern.as_ref()?;
        pages
            .paused(protect)
            .then(|| (job.file, job.keep(pattern, pages.end()).max(pages.start())))
    }

    // Structural search can need bytes before the viewport for validation or
    // reverse replay. While scanning hold the floor, while waiting retain
    // the unfinished record, pending match or required assertion context.
    pub fn structural_floor(&self, file: usize, docs: &[Document]) -> Option<u64> {
        let job = self.job.as_ref().filter(|j| j.file == file)?;
        let query = self.pattern.as_ref().filter(|q| {
            matches!(
                q,
                Query::Key(_)
                    | Query::Literal(_, Scope::Column(..) | Scope::Comments)
                    | Query::Regex(_, Scope::Comments)
            )
        })?;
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

    pub fn defer_repeat(&mut self, direction: Direction) -> bool {
        if !self.active()
            || !matches!(
                self.pattern,
                Some(Query::Literal(_, Scope::Column(..)) | Query::Regex(_, Scope::Comments))
            )
        {
            return false;
        }
        if !self.repeats.push(direction) {
            self.repeats = fields::Repeats::default();
            self.job = None;
            self.message = if matches!(self.pattern, Some(Query::Literal(_, Scope::Column(..)))) {
                "column repeats cancelled: queue full"
            } else {
                "comment repeats cancelled: queue full"
            };
        }
        true
    }

    pub const fn next_repeat(&mut self) -> Option<Direction> {
        if self.active() {
            None
        } else {
            self.repeats.pop()
        }
    }

    pub fn cancel(&mut self) {
        self.field_row = None;
        self.repeats = fields::Repeats::default();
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

    pub fn saved_top(&self) -> Option<Place> {
        self.editing.as_ref().map(|prompt| {
            let mut top = prompt.saved.top;
            if let Some(row) = prompt.saved.field.map(|f| f.row).or(prompt.field_row) {
                top.byte = top.byte.min(row);
            }
            top
        })
    }

    pub fn prompt(&mut self, direction: Direction, saved: Bookmark) {
        self.repeats = fields::Repeats::default();
        self.editing = Some(Prompt {
            evidence: Evidence::new(),
            saved,
            direction,
            previous: self.pattern.take(),
            table_error: self.table_error.take(),
            field_row: self.field_row.take(),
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
                self.repeats = fields::Repeats::default();
                self.pattern = old.previous;
                self.table_error = old.table_error;
                self.field_row = old.field_row;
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
            14 | 16
                if self.pattern.is_some()
                    && (self.job.is_none()
                        || matches!(prompt.mode, Mode::Column | Mode::CommentRegex))
                    && !self.rejected =>
            {
                return Ok(Edit::Jump(if key == 14 {
                    Direction::Forward
                } else {
                    Direction::Backward
                }));
            }
            6 => prompt.mode = prompt.mode.toggle(Mode::Column),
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
        self.repeats = fields::Repeats::default();
        self.boundary = None;
        self.message = "";
        prompt.error = None;
        self.field_row = None;
        if prompt.mode == Mode::Column && saved.field.is_none() {
            self.pattern = None;
            self.message = "column unavailable";
            return Ok(Edit::Restore(saved));
        }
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
        } else if matches!(mode, Mode::Regex | Mode::CommentRegex) {
            let scope = if mode == Mode::CommentRegex {
                Scope::Comments
            } else {
                Scope::Source
            };
            match Regex::new(&self.query) {
                Ok(re) => self.pattern = Some(Query::Regex(re, scope)),
                Err(error) => {
                    self.pattern = None;
                    return Ok(Some(error));
                }
            }
        } else {
            let scope = if mode == Mode::Column {
                let column = self
                    .editing
                    .as_ref()
                    .and_then(|p| p.saved.field)
                    .expect("selected column");
                Scope::Column(column, column::quotes(&self.query))
            } else if mode == Mode::Comments {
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
        if prompt.mode == Mode::Column
            && let Some(column) = prompt.saved.field
        {
            let mut buffer = [0; 32];
            let mut label = &mut buffer[..];
            write!(label, "column {} ", column.index + 1)?;
            let n = room.min(32 - label.len());
            out.write_all(&buffer[..n])?;
            room -= n;
        }
        if matches!(prompt.mode, Mode::Regex | Mode::CommentRegex) {
            let mut buffer = [0; 96];
            let mut label = &mut buffer[..];
            if prompt.mode == Mode::CommentRegex {
                label.write_all(b"comments ")?;
            }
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
        let hint = self.hint(prompt);
        let hint = if room >= hint.len() + 8 { hint } else { "" };
        out.write_all(suffix(text, room - hint.len()).as_bytes())?;
        out.write_all(hint.as_bytes())
    }

    fn hint(&self, prompt: &Prompt) -> &'static str {
        match self.message {
            "column match"
            | "wrapped column match"
            | "key match"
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
            "column repeats cancelled: queue full" | "comment repeats cancelled: queue full" => {
                "  repeat queue full"
            }
            "column unavailable" => "  column unavailable",
            "malformed row" => "  malformed row",
            "query exceeds live history" => "  query exceeds live history",
            "comments unavailable" => "  comments unavailable",
            _ if prompt.mode == Mode::Column && self.query.is_empty() => "  ^F source",
            _ if prompt.mode == Mode::Source
                && self.query.is_empty()
                && prompt.saved.field.is_some() =>
            {
                "  ^F column  ^R regex"
            }
            _ if prompt.mode == Mode::Source && self.query.is_empty() => {
                "  ^R regex  ^T comments  ^K JSON key"
            }
            _ if prompt.mode == Mode::Key && self.query.is_empty() => "  ^K source",
            _ if prompt.mode == Mode::Comments && self.query.is_empty() => "  ^T source  ^R regex",
            _ if prompt.mode == Mode::CommentRegex && self.query.is_empty() => {
                "  ^T source  ^R literal"
            }
            _ => "",
        }
    }

    pub fn field_origin(&self, direction: Direction, field: Option<Column>, origin: u64) -> u64 {
        if let (Some(Query::Literal(_, Scope::Column(..))), Some(field)) = (&self.pattern, field) {
            return if direction == Direction::Forward {
                field.row
            } else {
                field.end
            };
        }
        origin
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
        if let Query::Literal(_, Scope::Column(column, _)) = pattern {
            if file != column.file || filtered {
                self.job = None;
                self.message = "column unavailable";
                return;
            }
            let mut column = *column;
            if let Some(row) = self.field_row {
                column.row = row;
            }
            self.job = Some(Job::column(
                &docs[file],
                column,
                direction,
                (!wrapped).then_some(origin),
                repeat.filter(|_| !wrapped),
            ));
            self.message = "searching source";
            return;
        }
        if filtered
            && matches!(
                pattern,
                Query::Literal(_, Scope::Comments) | Query::Regex(_, Scope::Comments)
            )
        {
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
            let advance = forward && !matches!(pattern, Query::Regex(_, Scope::Comments));
            (hit.file, Some(hit.start + u64::from(advance)))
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
            repeat.filter(|_| !wrapped),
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
        let comments = matches!(
            pattern,
            Query::Literal(_, Scope::Comments) | Query::Regex(_, Scope::Comments)
        );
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
                self.field_row = job.field_row();
                if matches!(pattern, Query::Literal(_, Scope::Column(..))) {
                    if job.extent == Extent::Wrapped {
                        "wrapped column match"
                    } else {
                        "column match"
                    }
                } else if matches!(pattern, Query::Key(_)) {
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
                        (true, false, true) => "wrapped comment match",
                        (false, false, true) => "comment match",
                        (true, true, _) => "wrapped empty match",
                        (false, true, _) => "empty match",
                        (true, false, false) => "wrapped match",
                        (false, false, false) => "match",
                    }
                }
            }
            Progress::TableError(offset) => {
                self.table_error = Some(offset);
                "malformed row"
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
                    (i == job.file
                        || job.row().is_none()
                            && !matches!(pattern, Query::Literal(_, Scope::Column(..))))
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
