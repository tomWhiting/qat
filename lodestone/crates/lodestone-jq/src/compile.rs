use super::{Instruction, Literal, MAX_OPS, Name, Op, Query};
use lodestone_json::{Error as JsonError, TextError, Value};

pub const MAX_QUERY_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompileError {
    QueryBytes,
    Operations(usize),
    /// First byte at which the supported grammar no longer matches.
    Syntax(usize),
}

/// A validated string token, with its text when it has no escapes.
#[derive(Clone, Copy)]
struct Token<'q> {
    value: Value<'q>,
    plain: Option<&'q str>,
}

impl<'q> Token<'q> {
    /// Unescaped text needs no decoding and keeps the identifier path.
    const fn name(self) -> Name<'q> {
        match self.plain {
            Some(text) => Name::Ident(text),
            None => Name::Quoted(self.value),
        }
    }
}

/// A parsed constant. Text keeps its unescaped form for [`Op::Select`].
enum Constant<'q> {
    Text(Token<'q>),
    Other(Literal<'q>),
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

    /// `(KEY == LITERAL)` or `(KEY != LITERAL)`. KEY is any name spelling.
    /// LITERAL is a JSON string, number, null, true or false. An unescaped
    /// name and text under `==` compile to [`Op::Select`], which keeps the
    /// paired walk. Other comparisons compile to [`Op::Compare`].
    ///
    /// `(has(TEXT))` with one JSON string constant compiles to [`Op::Has`].
    fn predicate(&mut self) -> Result<Op<'q>, CompileError> {
        self.require("(")?;
        self.space();
        if self.take("has") {
            self.require("(")?;
            self.space();
            let key = self.token()?.name();
            self.require(")")?;
            self.require(")")?;
            return Ok(Op::Has(key));
        }
        self.require(".")?;
        let key = if let Some(key) = self.name() {
            Name::Ident(key)
        } else if self.text[self.pos..].starts_with('"') {
            self.token()?.name()
        } else if self.take("[") {
            self.space();
            let key = self.token()?;
            self.require("]")?;
            key.name()
        } else {
            return Err(CompileError::Syntax(self.pos));
        };
        self.space();
        let negate = if self.take("==") {
            false
        } else if self.take("!=") {
            true
        } else {
            return Err(CompileError::Syntax(self.pos));
        };
        self.space();
        let literal = self.literal()?;
        self.require(")")?;
        Ok(match (key, literal, negate) {
            (
                Name::Ident(key),
                Constant::Text(Token {
                    plain: Some(text), ..
                }),
                false,
            ) => Op::Select(key, text),
            (key, literal, negate) => Op::Compare {
                key,
                literal: match literal {
                    Constant::Text(text) => Literal::Constant(text.value),
                    Constant::Other(literal) => literal,
                },
                negate,
            },
        })
    }

    /// A JSON string, number or keyword constant, validated by the JSON
    /// grammar. A keyword must not run into a following name.
    fn literal(&mut self) -> Result<Constant<'q>, CompileError> {
        let rest = &self.text.as_bytes()[self.pos..];
        match rest.first() {
            Some(b'"') => return Ok(Constant::Text(self.token()?)),
            Some(b'-' | b'0'..=b'9') => {
                let start = self.pos;
                let len = rest
                    .iter()
                    .position(|b| !matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'))
                    .unwrap_or(rest.len());
                let raw = &rest[..len];
                let number = Value::parse(raw).map_err(|error| match error {
                    JsonError::Syntax(at) | JsonError::Depth(at) => CompileError::Syntax(
                        start + usize::try_from(at).unwrap_or(usize::MAX - start),
                    ),
                })?;
                self.pos += len;
                return Ok(Constant::Other(Literal::Constant(number)));
            }
            _ => (),
        }
        for (word, literal) in [
            ("null", Literal::Null),
            ("true", Literal::True),
            ("false", Literal::False),
        ] {
            if rest.starts_with(word.as_bytes())
                && !rest
                    .get(word.len())
                    .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_')
            {
                self.pos += word.len();
                return Ok(Constant::Other(literal));
            }
        }
        Err(CompileError::Syntax(self.pos))
    }

    /// After `[`: optional space, an optional minus directly before decimal
    /// digits, optional space and `]`. Leading zeros are accepted, as jq
    /// lexes them. Minus zero is the first element.
    fn index(&mut self) -> Result<Op<'q>, CompileError> {
        self.space();
        if self.text[self.pos..].starts_with('"') {
            let name = self.token()?;
            self.require("]")?;
            return Ok(match name.name() {
                Name::Ident(name) => Op::Field(name),
                Name::Quoted(name) => Op::Quoted(name),
            });
        }
        let back = self.take("-");
        let start = self.pos;
        let mut position = 0_usize;
        while let Some(&c @ b'0'..=b'9') = self.text.as_bytes().get(self.pos) {
            position = position
                .checked_mul(10)
                .and_then(|p| p.checked_add(usize::from(c - b'0')))
                .unwrap_or(usize::MAX);
            self.pos += 1;
        }
        if self.pos == start {
            return Err(CompileError::Syntax(self.pos));
        }
        self.require("]")?;
        Ok(if back && position > 0 {
            Op::FromEnd(position)
        } else {
            Op::Index(position)
        })
    }

    /// A JSON string token, validated by the JSON grammar. An isolated
    /// surrogate escape is rejected, as jq rejects it in a string literal.
    fn token(&mut self) -> Result<Token<'q>, CompileError> {
        let start = self.pos;
        let bytes = self.text.as_bytes();
        if bytes.get(start) != Some(&b'"') {
            return Err(CompileError::Syntax(start));
        }
        let mut end = start + 1;
        let mut escaped = false;
        loop {
            match bytes.get(end) {
                None => return Err(CompileError::Syntax(self.text.len())),
                Some(b'"') => break,
                Some(b'\\') => {
                    escaped = true;
                    end += 2;
                }
                Some(_) => end += 1,
            }
        }
        let at = |offset: u64| {
            CompileError::Syntax(start + usize::try_from(offset).unwrap_or(usize::MAX - start))
        };
        let value = Value::parse(&bytes[start..=end]).map_err(|error| match error {
            JsonError::Syntax(offset) | JsonError::Depth(offset) => at(offset),
        })?;
        match value.decode(|_, _| {}) {
            Err(TextError::UnpairedSurrogate(offset)) => return Err(at(offset)),
            Err(_) => return Err(CompileError::Syntax(start)),
            Ok(()) => (),
        }
        self.pos = end + 1;
        Ok(Token {
            value,
            plain: (!escaped).then(|| &self.text[start + 1..end]),
        })
    }

    /// One `?` immediately after a field name, index or array iteration.
    /// Identity, a selection, a repeated `?` and a separated `?` stay
    /// unsupported.
    fn optional(&mut self, query: &mut Query<'q>) {
        if self.take("?") {
            query.ops[query.len - 1].optional = true;
        }
    }

    /// The name after a dot, as an identifier or a string token.
    fn dotted(&mut self) -> Result<Option<Op<'q>>, CompileError> {
        if let Some(key) = self.name() {
            return Ok(Some(Op::Field(key)));
        }
        if !self.text[self.pos..].starts_with('"') {
            return Ok(None);
        }
        Ok(Some(match self.token()?.name() {
            Name::Ident(name) => Op::Field(name),
            Name::Quoted(name) => Op::Quoted(name),
        }))
    }

    /// A bracket suffix after `[` has been taken: iteration, an index or a
    /// quoted name.
    fn bracket(&mut self) -> Result<Op<'q>, CompileError> {
        if self.take("]") {
            Ok(Op::Each)
        } else {
            self.index()
        }
    }

    fn path(&mut self, query: &mut Query<'q>) -> Result<(), CompileError> {
        let at = self.pos;
        self.require(".")?;
        if let Some(op) = self.dotted()? {
            query.push(at, op)?;
            self.optional(query);
        } else if !self.text[self.pos..].starts_with('[') {
            return query.push(at, Op::Identity);
        }
        loop {
            let at = self.pos;
            if self.take("[") {
                query.push(at, self.bracket()?)?;
            } else if self.take(".") {
                // jq 1.7 also accepts `.a."b"`, `.a.[0]` and `.a.[]`.
                let op = if let Some(op) = self.dotted()? {
                    op
                } else if self.take("[") {
                    self.bracket()?
                } else {
                    return Err(CompileError::Syntax(self.pos));
                };
                query.push(at, op)?;
            } else {
                return Ok(());
            }
            self.optional(query);
        }
    }
}

impl<'q> Query<'q> {
    /// Accept identity, identifier and quoted fields, array iteration,
    /// constant array indices, optional `?` on a field, index or iteration,
    /// paths, pipe, select(.field == "text") with JSON string constants and
    /// select(has("key")) with a JSON string key.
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
                optional: false,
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
        *slot = Instruction {
            offset,
            op,
            optional: false,
        };
        self.iterators += usize::from(matches!(op, Op::Each));
        self.len += 1;
        Ok(())
    }
}
