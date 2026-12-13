use super::{Instruction, MAX_OPS, Op, Query};

pub const MAX_QUERY_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompileError {
    QueryBytes,
    Operations(usize),
    /// First byte at which the supported grammar no longer matches.
    Syntax(usize),
}

struct Parser<'q> {
    text: &'q str,
    pos: usize,
}

impl<'q> Parser<'q> {
    fn take(&mut self, token: &str) -> bool {
        if self.text[self.pos..].starts_with(token) {
            self.pos += token.len();
            return true;
        }
        false
    }

    fn space(&mut self) {
        while matches!(
            self.text.as_bytes().get(self.pos),
            Some(b' ' | b'\t' | b'\n' | b'\r')
        ) {
            self.pos += 1;
        }
    }

    fn require(&mut self, token: &str) -> Result<(), CompileError> {
        self.space();
        if self.take(token) {
            Ok(())
        } else {
            Err(CompileError::Syntax(self.pos))
        }
    }

    fn name(&mut self) -> Option<&'q str> {
        let start = self.pos;
        while let Some(&c) = self.text.as_bytes().get(self.pos) {
            if !(c.is_ascii_alphabetic() || c == b'_' || (self.pos > start && c.is_ascii_digit())) {
                break;
            }
            self.pos += 1;
        }
        (start != self.pos).then_some(&self.text[start..self.pos])
    }

    fn predicate(&mut self) -> Result<Op<'q>, CompileError> {
        self.require("(")?;
        self.require(".")?;
        let key = self.name().ok_or(CompileError::Syntax(self.pos))?;
        self.require("==")?;
        self.require("\"")?;
        let start = self.pos;
        for (index, byte) in self.text[start..].bytes().enumerate() {
            match byte {
                b'"' => {
                    self.pos = start + index + 1;
                    self.require(")")?;
                    return Ok(Op::Select(key, &self.text[start..start + index]));
                }
                b'\\' | 0..=31 => return Err(CompileError::Syntax(start + index)),
                _ => (),
            }
        }
        Err(CompileError::Syntax(self.text.len()))
    }

    fn path(&mut self, query: &mut Query<'q>) -> Result<(), CompileError> {
        let at = self.pos;
        self.require(".")?;
        if let Some(key) = self.name() {
            query.push(at, Op::Field(key))?;
        } else if !self.text[self.pos..].starts_with("[]") {
            return query.push(at, Op::Identity);
        }
        loop {
            let at = self.pos;
            if self.take("[]") {
                query.push(at, Op::Each)?;
            } else if self.take(".") {
                let key = self.name().ok_or(CompileError::Syntax(self.pos))?;
                query.push(at, Op::Field(key))?;
            } else {
                return Ok(());
            }
        }
    }
}

impl<'q> Query<'q> {
    /// Accept identity, ASCII identifier fields, array iteration, paths,
    /// pipe and select(.field == "text") with unescaped string constants.
    ///
    /// # Errors
    /// Reject syntax outside this subset or either compile limit.
    pub fn compile(text: &'q str) -> Result<Self, CompileError> {
        if text.len() > MAX_QUERY_BYTES {
            return Err(CompileError::QueryBytes);
        }
        let mut parser = Parser { text, pos: 0 };
        let mut query = Self {
            ops: [Instruction {
                offset: 0,
                op: Op::Identity,
            }; MAX_OPS],
            len: 0,
            iterators: 0,
        };
        loop {
            parser.space();
            let start = parser.pos;
            if parser.take("select") {
                query.push(start, parser.predicate()?)?;
            } else {
                parser.path(&mut query)?;
            }
            parser.space();
            if parser.pos == text.len() {
                return Ok(query);
            }
            parser.require("|")?;
        }
    }

    fn push(&mut self, offset: usize, op: Op<'q>) -> Result<(), CompileError> {
        let slot = self
            .ops
            .get_mut(self.len)
            .ok_or(CompileError::Operations(offset))?;
        *slot = Instruction { offset, op };
        self.iterators += usize::from(matches!(op, Op::Each));
        self.len += 1;
        Ok(())
    }
}
