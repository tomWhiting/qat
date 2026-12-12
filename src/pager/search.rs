//! Search source bytes independently of rendering and line rank. A job owns
//! one cursor at a time. A live producer can resume the same partial match.

use std::io::{self, Write};

use qat_search::{Direction, Pattern, Scan};
use qat_session::Bindings;
use qat_source::pages::LIMIT;
use qat_view::rows::suffix;

use super::document::Document;

#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub file: usize,
    pub start: u64,
    pub end: u64,
}

struct Job {
    direction: Direction,
    file: usize,
    cursor: Scan,
    waiting: bool,
    wrapped: bool,
    partial: bool,
}

impl Job {
    fn cursor(doc: &Document, direction: Direction, origin: Option<u64>, len: usize) -> Scan {
        let first = doc.pages.start();
        let end = doc.pages.end().saturating_sub((len - 1) as u64);
        let starts = match direction {
            // Allow a partial match to continue over future reads, including
            // when a producer supplies only a single byte at a time.
            Direction::Forward => origin.unwrap_or(first).max(first)..u64::MAX,
            Direction::Backward => first..origin.map_or(end, |at| end.min(at.saturating_add(1))),
        };
        Scan::new(direction, starts, len)
    }

    fn step(&mut self, docs: &mut [Document], pattern: &Pattern) -> io::Result<Progress> {
        let len = pattern.bytes().len();
        for _ in 0..4 {
            let pages = &mut docs[self.file].pages;
            pages.verify()?;
            if let Some(window) = self.cursor.next_window(LIMIT) {
                if window.start < pages.start() {
                    return Ok(Progress::Stop("history expired"));
                }
                if window.start < pages.end() {
                    let count = usize::try_from(window.end.min(pages.end()) - window.start)
                        .expect("bounded source window");
                    let bytes = pages.window(window.start)?;
                    if let Some(start) = self.cursor.feed(pattern, &bytes[..count]) {
                        if start < pages.start() {
                            return Ok(Progress::Stop("history expired"));
                        }
                        return Ok(Progress::Found(Hit {
                            file: self.file,
                            start,
                            end: start + len as u64,
                        }));
                    }
                    continue;
                }
                if pages.is_live() && self.direction == Direction::Forward {
                    self.waiting = true;
                    return Ok(Progress::Pending);
                }
            }
            let next = match self.direction {
                Direction::Forward => self.file + 1,
                Direction::Backward => self.file.wrapping_sub(1),
            };
            let Some(doc) = docs.get(next) else {
                return Ok(Progress::Exhausted);
            };
            self.file = next;
            self.cursor = Self::cursor(doc, self.direction, None, len);
        }
        Ok(Progress::Pending)
    }
}

enum Progress {
    Pending,
    Found(Hit),
    Exhausted,
    Stop(&'static str),
}

#[expect(
    clippy::disallowed_types,
    reason = "one reusable query limited by max_query_bytes"
)]
pub(super) struct Search {
    pub keys: Bindings,
    pub editing: Option<Direction>,
    query: Vec<u8>,
    limit: usize,
    rejected: bool,
    pattern: Option<Pattern>,
    job: Option<Job>,
    boundary: Option<Direction>,
    pub message: &'static str,
}

impl Search {
    #[expect(
        clippy::disallowed_types,
        reason = "empty prompt allocates only on first input"
    )]
    pub const fn new(keys: Bindings, limit: usize) -> Self {
        Self {
            keys,
            limit,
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
        let overlap = self.pattern.as_ref()?.bytes().len() as u64 - 1;
        pages.paused(protect).then(|| {
            (
                job.file,
                pages.end().saturating_sub(overlap).max(pages.start()),
            )
        })
    }

    pub const fn wake(&mut self) {
        if let Some(job) = &mut self.job {
            job.waiting = false;
        }
    }

    pub const fn cancel(&mut self) {
        self.job = None;
        self.editing = None;
        self.boundary = None;
        self.message = "";
    }

    pub fn prompt(&mut self, direction: Direction) {
        self.cancel();
        self.query.clear();
        self.rejected = false;
        self.editing = Some(direction);
    }

    /// Return true on submission. Invalid or overflowing input stays in
    /// the editor so a prefix can never be mistaken for a complete query.
    pub fn edit(&mut self, key: u8) -> io::Result<bool> {
        match key {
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
            b'\r' | b'\n' => {
                if self.rejected || str::from_utf8(&self.query).is_err() {
                    self.rejected = true;
                    return Ok(false);
                }
                if !self.query.is_empty() {
                    self.pattern = Some(Pattern::new(&self.query)?);
                }
                self.editing = None;
                return Ok(true);
            }
            0..=31 => {}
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
            _ => {}
        }
        Ok(false)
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
        let text = if self.rejected {
            "query too long or invalid UTF-8 (Ctrl-U clears)"
        } else {
            str::from_utf8(&self.query).unwrap_or_else(|error| {
                str::from_utf8(&self.query[..error.valid_up_to()]).expect("valid prefix")
            })
        };
        out.write_all(suffix(text, cols.saturating_sub(2)).as_bytes())
    }

    pub fn start(
        &mut self,
        docs: &[Document],
        direction: Direction,
        file: usize,
        origin: u64,
        repeat: Option<Hit>,
    ) {
        let Some(pattern) = &self.pattern else {
            self.message = "no previous query";
            return;
        };
        let wrapped = self.boundary.take() == Some(direction);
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
                    file + 1 != docs.len() || origin < pages.end().saturating_sub(1)
                });
        let cursor = if !wrapped
            && !forward
            && let Some(hit) = repeat
        {
            Scan::new(direction, pages.start()..hit.start, pattern.bytes().len())
        } else {
            Job::cursor(&docs[file], direction, from, pattern.bytes().len())
        };
        self.job = Some(Job {
            direction,
            file,
            cursor,
            waiting: false,
            wrapped,
            partial,
        });
        self.message = "searching source";
    }

    pub fn tick(&mut self, docs: &mut [Document]) -> io::Result<Option<Hit>> {
        let (Some(job), Some(pattern)) = (&mut self.job, &self.pattern) else {
            return Ok(None);
        };
        let mut result = None;
        self.message = match job.step(docs, pattern)? {
            Progress::Pending => {
                self.message = if job.waiting {
                    "waiting for input"
                } else {
                    "searching source"
                };
                return Ok(None);
            }
            Progress::Found(hit) => {
                result = Some(hit);
                if job.wrapped {
                    "wrapped match"
                } else {
                    "match"
                }
            }
            Progress::Stop(reason) => reason,
            Progress::Exhausted if job.partial => {
                self.boundary = Some(job.direction);
                if job.direction == Direction::Forward {
                    "end"
                } else {
                    "start"
                }
            }
            Progress::Exhausted
                if docs
                    .iter()
                    .any(|d| d.pages.start() != 0 || d.pages.is_live()) =>
            {
                "no match in retained bytes"
            }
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
