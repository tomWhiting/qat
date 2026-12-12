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

fn unit(input: &mut impl Iterator<Item = u16>) -> Option<u16> {
    let x = input.next()?;
    if x != u16::from(b'\\') {
        return Some(x);
    }
    Some(match u8::try_from(input.next()?).ok()? {
        b'u' => {
            let mut value = 0;
            for _ in 0..4 {
                let digit = char::from_u32(input.next()?.into())?.to_digit(16)?;
                value = (value << 4) | u16::try_from(digit).ok()?;
            }
            value
        }
        b'b' => 8,
        b'f' => 12,
        b'n' => 10,
        b'r' => 13,
        b't' => 9,
        byte @ (b'"' | b'\\' | b'/') => u16::from(byte),
        _ => return None,
    })
}

/// Compare the interiors of two validated JSON string tokens. UTF-16 units
/// preserve even isolated surrogate escapes without replacement or folding.
#[must_use]
pub fn same_name(a: &str, b: &str) -> bool {
    fn units(s: &str) -> impl Iterator<Item = u16> + '_ {
        let mut input = s.encode_utf16();
        std::iter::from_fn(move || unit(&mut input))
    }
    a == b || (a.contains('\\') || b.contains('\\')) && units(a).eq(units(b))
}

// Escapes are ASCII. A lone surrogate has no UTF-8 encoding, so retain
// its six source bytes, including the case of the hexadecimal digits.
fn escape<'a>(input: &'a [u8], more: bool, buf: &'a mut [u8; 4]) -> Option<(&'a [u8], usize)> {
    let mut bytes = input.iter().copied().map(u16::from);
    let first = unit(&mut bytes)?;
    let used = input.len() - bytes.len();
    if let Some(c) = char::from_u32(first.into()) {
        return Some((c.encode_utf8(buf).as_bytes(), used));
    }
    if first < 0xdc00 {
        // Withhold a high surrogate only while a low one is possible.
        let tail = &input[used..];
        if more
            && tail.len() < 6
            && matches!(tail,
            [] | [b'\\'] | [b'\\', b'u'] | [b'\\', b'u', b'd' | b'D']
            | [b'\\', b'u', b'd' | b'D', b'c'..=b'f' | b'C'..=b'F', ..])
        {
            return None;
        }
        if let Some(low @ 0xdc00..=0xdfff) = unit(&mut bytes) {
            let c = char::decode_utf16([first, low]).next()?.ok()?;
            return Some((c.encode_utf8(buf).as_bytes(), input.len() - bytes.len()));
        }
    }
    Some((&input[..used], used))
}

/// Decode a prefix of a validated JSON string interior, excluding quotes.
///
/// Set `more` if the slice omits a suffix, even inside an escape or scalar.
/// Returns the written UTF-8 length and whether any input remains, including
/// an omitted suffix, malformed input or an item that did not fit. Isolated
/// surrogate escapes stay intact. Decoded controls need escaping for display.
#[must_use]
pub fn decode_prefix(mut input: &[u8], more: bool, output: &mut [u8]) -> (usize, bool) {
    let mut n = 0;
    while !input.is_empty() && n < output.len() {
        let room = output.len() - n;
        let mut buf = [0; 4];
        let (part, used) = if input[0] == b'\\' {
            let Some(pair) = escape(input, more, &mut buf) else {
                break;
            };
            pair
        } else {
            let head = &input[..input.len().min(room)];
            let end = head
                .iter()
                .position(|&b| matches!(b, 0..=31 | b'"' | b'\\'))
                .unwrap_or(head.len());
            let len = std::str::from_utf8(&head[..end]).map_or_else(|e| e.valid_up_to(), str::len);
            (&head[..len], len)
        };
        if part.is_empty() || part.len() > room {
            break;
        }
        output[n..n + part.len()].copy_from_slice(part);
        n += part.len();
        input = &input[used..];
    }
    (n, more || !input.is_empty())
}
