//! Incremental JSON grammar for a single value. The caller owns framing.
//! Spans are relative to the first byte fed. Discard provisional members
//! if the record fails validation, including at end of input.
#![forbid(unsafe_code)]

mod token;
use std::ops::Range;
use token::{Lex, Progress};

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// A complete top-level member, including the quotes around its name.
    Member { key: Range<u64>, value: Range<u64> },
    /// A scalar or array at the root.
    Other(Range<u64>),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Error {
    Syntax(u64),
    Depth(u64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Want {
    Value,
    Done,
    FirstKey,
    Key,
    Colon,
    Member,
    MoreKeys,
    FirstItem,
    Item,
    MoreItems,
}

/// One byte per container. No recursion or input-sized allocation.
pub const DEPTH: usize = 1024;

pub struct Scanner {
    stack: [Want; DEPTH + 1],
    level: usize,
    lex: Lex,
    pos: u64,
    key: Range<u64>,
    start: u64,
    object: bool,
}

impl Default for Scanner {
    fn default() -> Self {
        Self::new()
    }
}

impl Scanner {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            stack: [Want::Value; DEPTH + 1],
            level: 0,
            lex: Lex::Idle,
            pos: 0,
            key: 0..0,
            start: 0,
            object: false,
        }
    }

    /// # Errors
    /// On failure discard this scanner and all events for the record.
    pub fn feed(&mut self, bytes: &[u8], mut emit: impl FnMut(Event)) -> Result<(), Error> {
        for &b in bytes {
            match self.lex.step(b).ok_or(Error::Syntax(self.pos))? {
                Progress::Inside => (),
                Progress::End => {
                    self.pos += 1;
                    self.complete(self.pos, &mut emit);
                    continue;
                }
                Progress::Delimiter => {
                    self.complete(self.pos, &mut emit);
                    self.structural(b, &mut emit)?;
                }
                Progress::Start => self.structural(b, &mut emit)?,
            }
            self.pos += 1;
        }
        Ok(())
    }

    /// # Errors
    /// Reject empty, truncated or incomplete input at its exclusive end.
    pub fn finish(mut self, mut emit: impl FnMut(Event)) -> Result<(), Error> {
        if self.lex.number_complete() {
            self.complete(self.pos, &mut emit);
        }
        if self.level == 0 && self.stack[0] == Want::Done && matches!(self.lex, Lex::Idle) {
            Ok(())
        } else {
            Err(Error::Syntax(self.pos))
        }
    }

    fn complete(&mut self, end: u64, emit: &mut impl FnMut(Event)) {
        self.lex = Lex::Idle;
        let want = &mut self.stack[self.level];
        match *want {
            Want::FirstKey | Want::Key => {
                if self.level == 1 {
                    self.key.end = end;
                }
                *want = Want::Colon;
            }
            Want::Member => {
                if self.level == 1 {
                    emit(Event::Member {
                        key: self.key.clone(),
                        value: self.start..end,
                    });
                }
                *want = Want::MoreKeys;
            }
            Want::FirstItem | Want::Item => *want = Want::MoreItems,
            Want::Value => {
                if !self.object {
                    emit(Event::Other(self.start..end));
                }
                *want = Want::Done;
            }
            _ => unreachable!(),
        }
    }

    fn structural(&mut self, b: u8, emit: &mut impl FnMut(Event)) -> Result<(), Error> {
        let want = &mut self.stack[self.level];
        match (*want, b) {
            (_, b' ' | b'\t' | b'\r' | b'\n') => (),
            (Want::FirstKey | Want::MoreKeys, b'}') | (Want::FirstItem | Want::MoreItems, b']') => {
                self.level -= 1;
                self.complete(self.pos + 1, emit);
            }
            (Want::FirstKey | Want::Key, b'"') => {
                if self.level == 1 {
                    self.key.start = self.pos;
                }
                self.lex = Lex::Text;
            }
            (Want::Colon, b':') => *want = Want::Member,
            (Want::MoreKeys, b',') => *want = Want::Key,
            (Want::MoreItems, b',') => *want = Want::Item,
            (Want::Value | Want::Member | Want::FirstItem | Want::Item, _) => {
                if self.level == 0 || self.level == 1 && self.object {
                    self.start = self.pos;
                }
                if self.level == 0 {
                    self.object = b == b'{';
                }
                if matches!(b, b'{' | b'[') {
                    if self.level == DEPTH {
                        return Err(Error::Depth(self.pos));
                    }
                    self.level += 1;
                    self.stack[self.level] = if b == b'{' {
                        Want::FirstKey
                    } else {
                        Want::FirstItem
                    };
                } else {
                    self.lex = Lex::start(b).ok_or(Error::Syntax(self.pos))?;
                }
            }
            _ => return Err(Error::Syntax(self.pos)),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

/// Compare the interiors of two validated JSON string tokens. UTF-16 units
/// preserve even isolated surrogate escapes without replacement or folding.
#[must_use]
pub fn same_name(a: &str, b: &str) -> bool {
    fn units(s: &str) -> impl Iterator<Item = u16> + '_ {
        let mut input = s.encode_utf16();
        std::iter::from_fn(move || {
            let x = input.next()?;
            if x != 92 {
                return Some(x);
            }
            Some(match input.next()? {
                117 => {
                    let mut value = 0;
                    for _ in 0..4 {
                        let digit = char::from_u32(input.next()?.into())?.to_digit(16)?;
                        value = (value << 4) | u16::try_from(digit).ok()?;
                    }
                    value
                }
                98 => 8,
                102 => 12,
                110 => 10,
                114 => 13,
                116 => 9,
                other => other,
            })
        })
    }
    a == b || (a.contains('\\') || b.contains('\\')) && units(a).eq(units(b))
}
