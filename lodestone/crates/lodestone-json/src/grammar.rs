//! One grammar for the top-level table projection and nested selection.
use super::{
    DEPTH, Error,
    token::{Lex, Progress},
};

pub trait Observer {
    fn key_start(&mut self, level: usize, pos: u64);
    fn key_byte(&mut self, _byte: u8) {}
    fn key_end(&mut self, level: usize, end: u64);
    fn begin(&mut self, level: usize, member: bool, b: u8, pos: u64);
    fn end(&mut self, level: usize, end: u64);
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

pub struct Grammar {
    stack: [Want; DEPTH + 1],
    level: usize,
    lex: Lex,
    pos: u64,
}

impl Grammar {
    pub const fn new() -> Self {
        Self {
            stack: [Want::Value; DEPTH + 1],
            level: 0,
            lex: Lex::Idle,
            pos: 0,
        }
    }

    pub fn feed(&mut self, bytes: &[u8], observer: &mut impl Observer) -> Result<(), Error> {
        for &b in bytes {
            match self.lex.step(b).ok_or(Error::Syntax(self.pos))? {
                Progress::Inside => {
                    if matches!(self.stack[self.level], Want::FirstKey | Want::Key) {
                        observer.key_byte(b);
                    }
                }
                Progress::End => {
                    self.pos += 1;
                    self.complete(self.pos, observer);
                    continue;
                }
                Progress::Delimiter => {
                    self.complete(self.pos, observer);
                    self.structural(b, observer)?;
                }
                Progress::Start => self.structural(b, observer)?,
            }
            self.pos += 1;
        }
        Ok(())
    }

    /// # Errors
    /// Reject empty, truncated or incomplete input at its exclusive end.
    pub fn finish(mut self, observer: &mut impl Observer) -> Result<(), Error> {
        if self.lex.number_complete() {
            self.complete(self.pos, observer);
        }
        if self.level == 0 && self.stack[0] == Want::Done && matches!(self.lex, Lex::Idle) {
            Ok(())
        } else {
            Err(Error::Syntax(self.pos))
        }
    }

    fn complete(&mut self, end: u64, observer: &mut impl Observer) {
        self.lex = Lex::Idle;
        let want = &mut self.stack[self.level];
        *want = match *want {
            Want::FirstKey | Want::Key => {
                observer.key_end(self.level, end);
                *want = Want::Colon;
                return;
            }
            Want::Member => Want::MoreKeys,
            Want::FirstItem | Want::Item => Want::MoreItems,
            Want::Value => Want::Done,
            _ => unreachable!(),
        };
        observer.end(self.level, end);
    }

    fn structural(&mut self, b: u8, observer: &mut impl Observer) -> Result<(), Error> {
        let want = &mut self.stack[self.level];
        match (*want, b) {
            (_, b' ' | b'\t' | b'\r' | b'\n') => (),
            (Want::FirstKey | Want::MoreKeys, b'}') | (Want::FirstItem | Want::MoreItems, b']') => {
                self.level -= 1;
                self.complete(self.pos + 1, observer);
            }
            (Want::FirstKey | Want::Key, b'"') => {
                observer.key_start(self.level, self.pos);
                self.lex = Lex::Text;
            }
            (Want::Colon, b':') => *want = Want::Member,
            (Want::MoreKeys, b',') => *want = Want::Key,
            (Want::MoreItems, b',') => *want = Want::Item,
            (Want::Value | Want::Member | Want::FirstItem | Want::Item, _) => {
                observer.begin(self.level, *want == Want::Member, b, self.pos);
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
