//! Stream lexical comment boundaries independently of regex execution.
//! One settled window of boundary flags lets the matcher yield anywhere
//! without replaying a dense line or retaining the comment text.
use super::{Budget, LIMIT, Restart, Syntax};
use crate::highlight::Tokens;
use crate::pager::document::Document;
use crate::style::Style;
use std::{io, ops::Range};

const BEGIN: u8 = 1;
const END: u8 = 2;

pub(in crate::pager) enum Part {
    Comment { span: Range<u64>, closed: bool },
    Yield,
    Wait,
    Done,
    Expired,
}

// Two flags per boundary, including the position after the final byte.
struct Flags([u8; LIMIT / 4 + 1]);

impl Flags {
    const fn mark(&mut self, at: usize, flag: u8) {
        self.0[at / 4] |= flag << (2 * (at % 4));
    }

    const fn take(&mut self, at: usize, flag: u8) -> bool {
        let mask = flag << (2 * (at % 4));
        let byte = &mut self.0[at / 4];
        let set = *byte & mask != 0;
        *byte &= !mask;
        set
    }
}

struct Marks<'a> {
    flags: &'a mut Flags,
    pos: usize,
    comment: bool,
}

impl Marks<'_> {
    const fn close(&mut self) {
        if self.comment {
            self.flags.mark(self.pos, END);
            self.comment = false;
        }
    }
}

impl Tokens for Marks<'_> {
    fn paint(&mut self, _: Style, bytes: &[u8]) -> io::Result<()> {
        self.close();
        self.pos += bytes.len();
        Ok(())
    }

    fn comment(&mut self, bytes: &[u8], begins: bool) -> io::Result<()> {
        if begins {
            self.close();
            self.flags.mark(self.pos, BEGIN);
        }
        self.comment = true;
        self.pos += bytes.len();
        Ok(())
    }
}

pub(in crate::pager) struct Domains {
    cursor: Option<Restart>,
    open: Option<u64>,
    base: u64,
    next: usize,
    flags: Flags,
}

impl Domains {
    pub const fn new() -> Self {
        Self {
            cursor: None,
            open: None,
            base: 0,
            next: 0,
            flags: Flags([0; LIMIT / 4 + 1]),
        }
    }

    pub fn at(&self) -> u64 {
        self.cursor.as_ref().map_or(self.base, |c| c.at)
    }

    fn mark(&mut self, doc: &mut Document, budget: &mut Budget) -> io::Result<bool> {
        let cursor = self.cursor.as_mut().expect("active restart");
        let at = cursor.at;
        let mut out = Marks {
            flags: &mut self.flags,
            pos: 0,
            comment: self.open.is_some(),
        };
        if !cursor.walk(&mut doc.pages, |syntax, part| {
            let Syntax::Code(code) = syntax else {
                unreachable!("comment language")
            };
            let n = code.fragment(part, &mut out)?;
            // A block continuation includes the raw line separator.
            // A line comment closes before it, even for CRLF.
            if !code.continues_comment() {
                out.close();
            }
            Ok(n)
        })? {
            return Ok(false);
        }
        budget.lines -= 1;
        budget.bytes -= cursor.at - at;
        self.base = at;
        self.next = 0;
        if cursor.at >= doc.pages.start() && (cursor.at < doc.pages.end() || cursor.starts_line) {
            doc.history.remember(at, cursor.clone());
        }
        Ok(true)
    }

    fn piece(&mut self, through: u64) -> Option<Part> {
        let len = usize::try_from(through - self.base).expect("one lexer window");
        if self.next > len {
            return None;
        }
        while self.next <= len {
            let at = self.base + self.next as u64;
            // A shared boundary closes the left owner before opening the right.
            if self.flags.take(self.next, END) {
                let start = self.open.take().expect("comment opener");
                return Some(Part::Comment {
                    span: start..at,
                    closed: true,
                });
            }
            if self.flags.take(self.next, BEGIN) {
                self.open = Some(at);
            }
            self.next += 1;
        }
        self.open.map(|start| Part::Comment {
            span: start..through,
            closed: false,
        })
    }

    pub fn next(
        &mut self,
        doc: &mut Document,
        starts: &Range<u64>,
        budget: &mut Budget,
    ) -> io::Result<Part> {
        if self.cursor.is_none() {
            let Some(lang) = doc.language()? else {
                return Ok(if doc.pages.is_live() {
                    Part::Wait
                } else {
                    Part::Done
                });
            };
            if !doc.has_comments() {
                return Ok(Part::Done);
            }
            let floor = doc.pages.start();
            // Include the byte before a possible shared end and all
            // lookbehind. A restart inside a comment must not create ^.
            let target = starts
                .start
                .saturating_sub(lodestone_regex::LIMIT as u64 + 1)
                .max(floor.saturating_sub(1));
            let Some(cursor) = doc.history.predecessor(lang, floor, target) else {
                return Ok(Part::Expired);
            };
            if matches!(&cursor.syntax, Syntax::Code(code) if code.continues_comment()) {
                // The opener predates every accessible assertion. Absolute
                // coordinates keep zero outside the restarted suffix.
                self.open = Some(0);
            }
            self.base = cursor.at;
            self.next = 1;
            self.cursor = Some(cursor);
        }
        loop {
            let at = self.at();
            if let Some(piece) = self.piece(at) {
                return Ok(piece);
            }
            if self.open.is_none() && at >= starts.end {
                return Ok(Part::Done);
            }
            if at == doc.pages.end() && !doc.pages.is_live() {
                return Ok(self.open.take().map_or(Part::Done, |start| Part::Comment {
                    span: start..at,
                    closed: true,
                }));
            }
            if budget.bytes < LIMIT as u64 || budget.lines == 0 {
                return Ok(Part::Yield);
            }
            if !self.mark(doc, budget)? {
                return Ok(Part::Wait);
            }
        }
    }
}
