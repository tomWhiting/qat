//! Byte grammar for the bounded compiler. Check pattern length before descent.
//! No counted repetition expands while parsing. Only groups recurse.

use super::{Error, ErrorKind, LIMIT, capture::Groups};
use std::ops::Range;

mod class;
#[cfg(test)]
mod tests;

pub const DEPTH: usize = 32;
const COUNT: usize = 4096;

#[expect(
    clippy::disallowed_types,
    reason = "branches and terms bounded by pattern bytes plus one"
)]
type Terms = Vec<Expr>;
#[expect(
    clippy::disallowed_types,
    reason = "one child per assertion, capture or quantifier, no count expansion"
)]
type Child = Box<Expr>;

#[derive(Debug, Eq, PartialEq)]
pub enum Expr {
    Byte([u64; 4]),
    Start,
    End,
    Seq(Terms),
    Alt(Terms),
    Group {
        slot: usize,
        expr: Child,
    },
    Repeat {
        expr: Child,
        min: usize,
        max: Option<usize>,
        lazy: bool,
    },
    Look {
        expr: Child,
        behind: bool,
        negative: bool,
        span: Range<usize>,
    },
}

pub fn parse(pattern: &[u8]) -> Result<Expr, Error> {
    with_groups(pattern, None)
}

pub fn with_groups(pattern: &[u8], groups: Option<&mut Groups>) -> Result<Expr, Error> {
    if pattern.len() > LIMIT {
        return Err(Error {
            span: LIMIT..pattern.len(),
            kind: ErrorKind::Limit,
        });
    }
    let mut parser = Parser {
        pattern,
        pos: 0,
        groups,
    };
    let expr = parser.branches(0, false)?;
    if parser.pos < pattern.len() {
        return Err(parser.error(parser.pos, ErrorKind::Syntax));
    }
    Ok(expr)
}

struct Parser<'a> {
    pattern: &'a [u8],
    pos: usize,
    groups: Option<&'a mut Groups>,
}

enum Opening {
    Plain,
    Capture(usize),
    Look { behind: bool, negative: bool },
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.pattern.get(self.pos).copied()
    }

    fn take(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        Some(byte)
    }

    fn eat(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn error(&self, start: usize, kind: ErrorKind) -> Error {
        Error {
            span: start..self.pos.max(start + 1).min(self.pattern.len()),
            kind,
        }
    }

    fn branches(&mut self, depth: usize, in_look: bool) -> Result<Expr, Error> {
        let mut choices = Terms::new();
        loop {
            let mut sequence = Terms::new();
            while !matches!(self.peek(), None | Some(b')' | b'|')) {
                let atom = self.atom(depth, in_look)?;
                sequence.push(self.repeat(atom)?);
            }
            let branch = if sequence.len() == 1 {
                sequence.pop().expect("one term")
            } else {
                Expr::Seq(sequence)
            };
            if choices.is_empty() && self.peek() != Some(b'|') {
                return Ok(branch);
            }
            choices.push(branch);
            if !self.eat(b'|') {
                return Ok(Expr::Alt(choices));
            }
        }
    }

    fn atom(&mut self, depth: usize, in_look: bool) -> Result<Expr, Error> {
        let start = self.pos;
        match self.take().expect("term follows") {
            b'(' => self.group(start, depth, in_look),
            b'[' => self.class(start),
            b'.' => Ok(Expr::Byte(class::single(b'\n').map(|word| !word))),
            b'^' => Ok(Expr::Start),
            b'$' => Ok(Expr::End),
            b'\\' if self.eat(b'A') => Ok(Expr::Start),
            b'\\' if self.eat(b'z') => Ok(Expr::End),
            b'\\' => Ok(Expr::Byte(self.escape(start, false)?.set())),
            b'*' | b'+' | b'?' | b'{' | b'}' => Err(self.error(start, ErrorKind::Syntax)),
            b => Ok(Expr::Byte(class::single(b))),
        }
    }

    fn group(&mut self, start: usize, depth: usize, in_look: bool) -> Result<Expr, Error> {
        if depth == DEPTH {
            return Err(self.error(start, ErrorKind::Limit));
        }
        let opening = self.opening(start, in_look)?;
        let body = self.branches(
            depth + 1,
            in_look || matches!(opening, Opening::Look { .. }),
        )?;
        if !self.eat(b')') {
            return Err(self.error(start, ErrorKind::Syntax));
        }
        Ok(match opening {
            Opening::Plain => body,
            Opening::Capture(slot) => Expr::Group {
                slot,
                expr: Child::new(body),
            },
            Opening::Look { behind, negative } => Expr::Look {
                expr: Child::new(body),
                behind,
                negative,
                span: start..self.pos,
            },
        })
    }

    fn opening(&mut self, start: usize, in_look: bool) -> Result<Opening, Error> {
        if !self.eat(b'?') {
            return self.capture(start, false, in_look);
        }
        if self.eat(b':') {
            return Ok(Opening::Plain);
        }
        let behind = self.eat(b'<');
        if behind && self.groups.is_some() && !matches!(self.peek(), Some(b'!' | b'=')) {
            return self.capture(start, true, in_look);
        }
        let negative = self.eat(b'!');
        if !negative && !self.eat(b'=') {
            let kind = match self.take() {
                None | Some(b')') => ErrorKind::Syntax,
                Some(_) => ErrorKind::Unsupported,
            };
            return Err(self.error(start, kind));
        }
        if in_look {
            return Err(self.error(start, ErrorKind::Unsupported));
        }
        Ok(Opening::Look { behind, negative })
    }

    fn capture(&mut self, start: usize, named: bool, in_look: bool) -> Result<Opening, Error> {
        if self.groups.is_none() {
            return Ok(Opening::Plain);
        }
        let name = if named {
            let first = self.pos;
            if !self
                .take()
                .is_some_and(|b| b == b'_' || b.is_ascii_alphabetic())
            {
                return Err(self.error(start, ErrorKind::Syntax));
            }
            while self
                .peek()
                .is_some_and(|b| b == b'_' || b.is_ascii_alphanumeric())
            {
                self.pos += 1;
            }
            let bytes = &self.pattern[first..self.pos];
            if !self.eat(b'>') {
                self.take();
                return Err(self.error(start, ErrorKind::Syntax));
            }
            Some(std::str::from_utf8(bytes).expect("ASCII name"))
        } else {
            None
        };
        if in_look {
            return Err(self.error(start, ErrorKind::Unsupported));
        }
        self.groups
            .as_mut()
            .expect("capture profile")
            .add(name)
            .map(Opening::Capture)
            .map_err(|kind| self.error(start, kind))
    }

    fn repeat(&mut self, expr: Expr) -> Result<Expr, Error> {
        let start = self.pos;
        let (min, max) = match self.peek() {
            Some(b'*') => (0, None),
            Some(b'+') => (1, None),
            Some(b'?') => (0, Some(1)),
            Some(b'{') => self.bounds()?,
            _ => return Ok(expr),
        };
        // The closing brace or single-byte quantifier is still current.
        self.pos += 1;
        if self.eat(b'+') {
            return Err(self.error(start, ErrorKind::Unsupported));
        }
        Ok(Expr::Repeat {
            expr: Child::new(expr),
            min,
            max,
            lazy: self.eat(b'?'),
        })
    }

    fn bounds(&mut self) -> Result<(usize, Option<usize>), Error> {
        let start = self.pos;
        self.pos += 1;
        let min = self.count(start)?;
        let max = if !self.eat(b',') {
            Some(min)
        } else if self.peek() == Some(b'}') {
            None
        } else {
            Some(self.count(start)?)
        };
        if self.peek() != Some(b'}') || max.is_some_and(|n| n < min) {
            self.take();
            return Err(self.error(start, ErrorKind::Syntax));
        }
        Ok((min, max))
    }

    fn count(&mut self, start: usize) -> Result<usize, Error> {
        let digits = self.pos;
        let mut n = 0;
        while let Some(digit @ b'0'..=b'9') = self.peek() {
            self.pos += 1;
            n = n * 10 + usize::from(digit - b'0');
            if n > COUNT {
                return Err(self.error(start, ErrorKind::Limit));
            }
        }
        if self.pos == digits {
            self.take();
            return Err(self.error(start, ErrorKind::Syntax));
        }
        Ok(n)
    }
}
