//! Every atom consumes one byte regardless of class size. Keep literal
//! endpoints distinct from shorthand sets while reading a range.

use super::{Error, ErrorKind, Expr, Parser};

type Set = [u64; 4];

const fn insert(set: &mut Set, byte: u8) {
    set[(byte / 64) as usize] |= 1 << (byte % 64);
}

pub(super) const fn single(byte: u8) -> Set {
    let mut set = [0; 4];
    insert(&mut set, byte);
    set
}

const fn shorthand(code: u8) -> Set {
    let mut set = [0; 4];
    let mut byte = 0u8;
    while byte < 128 {
        let present = match code {
            b'd' => byte.is_ascii_digit(),
            b's' => matches!(byte, b' ' | b'\t'..=b'\r'),
            _ => byte == b'_' || byte.is_ascii_alphanumeric(),
        };
        if present {
            insert(&mut set, byte);
        }
        byte += 1;
    }
    set
}

pub(super) enum Item {
    One(u8),
    Many(Set),
}

impl Item {
    pub(super) const fn set(self) -> Set {
        match self {
            Self::One(b) => single(b),
            Self::Many(set) => set,
        }
    }
}

impl Parser<'_> {
    pub(super) fn escape(&mut self, start: usize, class: bool) -> Result<Item, Error> {
        let byte = self
            .take()
            .ok_or_else(|| self.error(start, ErrorKind::Syntax))?;
        let literal = match byte {
            b'd' | b's' | b'w' | b'D' | b'S' | b'W' => {
                let set = match byte.to_ascii_lowercase() {
                    b'd' => const { shorthand(b'd') },
                    b's' => const { shorthand(b's') },
                    _ => const { shorthand(b'w') },
                };
                return Ok(Item::Many(if byte.is_ascii_uppercase() {
                    set.map(|word| !word)
                } else {
                    set
                }));
            }
            b'x' => self.hex(start)? * 16 + self.hex(start)?,
            b'0' if !matches!(self.peek(), Some(b'0'..=b'9')) => 0,
            b'a' => 7,
            b'b' if class => 8,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 11,
            b'f' => 12,
            b'r' => b'\r',
            b if b == b' ' || b.is_ascii_punctuation() => b,
            _ => return Err(self.error(start, ErrorKind::Unsupported)),
        };
        Ok(Item::One(literal))
    }

    fn hex(&mut self, start: usize) -> Result<u8, Error> {
        match self.take() {
            Some(b @ b'0'..=b'9') => Ok(b - b'0'),
            Some(b @ (b'a'..=b'f' | b'A'..=b'F')) => Ok(b.to_ascii_lowercase() - b'a' + 10),
            _ => Err(self.error(start, ErrorKind::Syntax)),
        }
    }

    fn item(&mut self, start: usize) -> Result<Item, Error> {
        let at = self.pos;
        match self.take() {
            Some(b'\\') => self.escape(at, true),
            Some(b'[') if self.eat(b':') => Err(self.error(at, ErrorKind::Unsupported)),
            Some(b) => Ok(Item::One(b)),
            None => Err(self.error(start, ErrorKind::Syntax)),
        }
    }

    pub(super) fn class(&mut self, start: usize) -> Result<Expr, Error> {
        let negative = self.eat(b'^');
        let mut set = [0; 4];
        loop {
            // A closing bracket in the first position is literal.
            let at = self.pos;
            let first = self.item(start)?;
            if self.peek() == Some(b'-') && self.pattern.get(self.pos + 1) != Some(&b']') {
                self.pos += 1;
                let last = self.item(start)?;
                let (Item::One(lo), Item::One(hi)) = (first, last) else {
                    return Err(self.error(at, ErrorKind::Syntax));
                };
                if lo > hi {
                    return Err(self.error(at, ErrorKind::Syntax));
                }
                for byte in lo..=hi {
                    insert(&mut set, byte);
                }
            } else {
                for (word, other) in set.iter_mut().zip(first.set()) {
                    *word |= other;
                }
            }
            if self.eat(b']') {
                return Ok(Expr::Byte(if negative {
                    set.map(|word| !word)
                } else {
                    set
                }));
            }
        }
    }
}
