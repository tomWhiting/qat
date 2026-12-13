//! A record is a transaction. Syntax errors discard provisional fields.
//! Name identity includes occurrence, even across different escape spellings.
use lodestone_json::{Error, Event, Scanner};
use qat_source::pages::{LIMIT, Pages};
use std::io;
use std::ops::Range;

const COLUMNS: usize = 128;
pub(super) const REBASE: &str = "new columns";
pub(super) const ROWS: usize = 128;

#[derive(Clone, Copy, Default)]
pub(super) struct Span {
    pub start: u64,
    pub end: u64,
}

pub(super) struct Row {
    pub at: u64,
    pub rank: u64,
    pub next: u64,
    pub cells: [Span; COLUMNS],
    pub notice: Option<&'static str>,
}

impl Row {
    pub fn selected(&self, col: usize) -> Option<Span> {
        let span = self.cells[col];
        (span.end > span.start).then_some(span)
    }
}

#[derive(Clone)]
struct Name {
    key: Option<Range<usize>>,
    occurrence: usize,
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "128 column descriptors and one window of encoded names, reserved on entry"
)]
pub(super) struct Schema {
    names: Vec<Name>,
    data: Vec<u8>,
}

impl Schema {
    pub fn reserve(&mut self) -> io::Result<()> {
        self.names
            .try_reserve_exact(COLUMNS)
            .map_err(io::Error::other)?;
        self.data.try_reserve_exact(LIMIT).map_err(io::Error::other)
    }

    // Both buffers have a full reservation. A preview may append columns
    // or rebase the whole schema, so lengths alone cannot undo it.
    pub fn restore(&mut self, original: &Self) {
        self.names.clone_from(&original.names);
        self.data.clone_from(&original.data);
    }

    pub fn clear(&mut self) {
        self.names.clear();
        self.data.clear();
    }

    pub const fn len(&self) -> usize {
        self.names.len()
    }

    pub fn label(&self, i: usize) -> (&[u8], usize) {
        self.names.get(i).map_or((b"record", 1), |name| {
            let text = match &name.key {
                Some(range) if &self.data[range.clone()] == b"$" => &b"\"$\""[..],
                Some(range) => &self.data[range.clone()],
                None => b"$",
            };
            (text, name.occurrence)
        })
    }

    fn intern(&mut self, key: Option<&[u8]>, row: &Row) -> Option<usize> {
        let mut occurrence = 1;
        for (i, name) in self.names.iter().enumerate() {
            let equal = match (&name.key, key) {
                (None, None) => true,
                (Some(range), Some(input)) => {
                    let old = &self.data[range.clone()];
                    old == input
                        || lodestone_json::same_name(
                            str::from_utf8(old).ok()?,
                            str::from_utf8(input).ok()?,
                        )
                }
                _ => false,
            };
            if equal {
                if row.selected(i).is_none() {
                    return Some(i);
                }
                occurrence += 1;
            }
        }
        if self.len() == COLUMNS {
            return None;
        }
        let key = if let Some(bytes) = key {
            let start = self.data.len();
            if start + bytes.len() > LIMIT {
                return None;
            }
            self.data.extend_from_slice(bytes);
            Some(start..self.data.len())
        } else {
            None
        };
        self.names.push(Name { key, occurrence });
        Some(self.len() - 1)
    }
}

#[derive(Default)]
pub(super) struct Pending {
    scanner: Scanner,
    #[expect(
        clippy::disallowed_types,
        reason = "at most 128 provisional member spans per record"
    )]
    events: Vec<Event>,
    pub notice: Option<&'static str>,
}

impl Pending {
    pub fn reserve(&mut self) -> io::Result<()> {
        self.events
            .try_reserve_exact(COLUMNS)
            .map_err(io::Error::other)
    }

    pub fn reset(&mut self, expired: bool) {
        self.events.clear();
        self.scanner = Scanner::new();
        self.notice = expired.then_some("expired prefix");
    }

    pub fn feed(&mut self, bytes: Option<&[u8]>) {
        if self.notice.is_some() {
            return;
        }
        let mut emit = |e| {
            if self.events.len() < COLUMNS {
                self.events.push(e);
            } else {
                self.notice = Some("wide → source");
            }
        };
        let result = match bytes {
            Some(input) => self.scanner.feed(input, &mut emit),
            None => std::mem::take(&mut self.scanner).finish(&mut emit),
        };
        if let Err(err) = result {
            self.notice = Some(match err {
                Error::Syntax(_) => "malformed",
                Error::Depth(_) => "depth → source",
            });
        }
    }

    pub fn commit(
        &self,
        at: u64,
        next: u64,
        schema: &mut Schema,
        pages: &mut Pages,
    ) -> io::Result<Row> {
        let mut row = Row {
            at,
            rank: 0,
            next,
            cells: [Span::default(); COLUMNS],
            notice: self.notice,
        };
        if row.notice.is_some() {
            return Ok(row);
        }
        let saved = (schema.len(), schema.data.len());
        for event in &self.events {
            let (key, value) = match event {
                Event::Other(v) => (None, v),
                Event::Member { key, value } => {
                    let Ok(n) = usize::try_from(key.end - key.start - 2) else {
                        row.notice = Some("wide → source");
                        break;
                    };
                    let Some(bytes) = pages.window(at + key.start + 1)?.get(..n) else {
                        row.notice = Some("wide → source");
                        break;
                    };
                    (Some(bytes), value)
                }
            };
            let Some(column) = schema.intern(key, &row) else {
                let name_bytes: u64 = self
                    .events
                    .iter()
                    .map(|e| match e {
                        Event::Other(_) => 0,
                        Event::Member { key, .. } => key.end - key.start - 2,
                    })
                    .sum();
                row.notice = Some(if name_bytes <= LIMIT as u64 {
                    REBASE
                } else {
                    "wide → source"
                });
                break;
            };
            row.cells[column] = Span {
                start: at + value.start,
                end: at + value.end,
            };
        }
        if row.notice.is_some() {
            schema.names.truncate(saved.0);
            schema.data.truncate(saved.1);
            row.cells.fill(Span::default());
        }
        Ok(row)
    }
}
