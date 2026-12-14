//! The example's closed vocabulary. No interpolation, shell or source access.
//! `events | jq('...') | matches('...') | limit(n)` in this order.
//! Separate tokens with optional ASCII whitespace. Both quoted operands
//! use only `\\` and `\'` escapes. The count is an unsigned decimal usize.
use lodestone_jq::{CompileError, MAX_QUERY_BYTES, Query};
use lodestone_regex::{ErrorKind, LIMIT, Regex};
use std::ops::Range;

// Both operands may double when quoted. Cap whitespace and syntax too.
pub const MAX_BYTES: usize = 2 * (MAX_QUERY_BYTES + LIMIT) + 128;

#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    /// Half-open bytes in the original expression, possibly empty at EOF.
    pub span: Range<usize>,
    pub kind: Kind,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    ExpressionBytes,
    Utf8,
    Expected(&'static str),
    Escape,
    Limit,
    Jq(CompileError),
    Matches(ErrorKind),
}

struct Operand {
    start: usize,
    // The prepared jq program borrows its unquoted spelling. At most MAX_BYTES
    // of text between both operands, independent of the record count.
    text: String,
}

impl Operand {
    // Only quote and backslash may be escaped, and both must be escaped.
    // Recover the map on error without keeping an offset per source byte.
    fn boundary(&self, offset: usize) -> usize {
        self.start
            + offset
            + self.text.as_bytes()[..offset]
                .iter()
                .filter(|&&b| matches!(b, b'\'' | b'\\'))
                .count()
    }

    fn source(&self, range: Range<usize>) -> Range<usize> {
        self.boundary(range.start)..self.boundary(range.end)
    }
}

pub struct Expression {
    filter: Operand,
    pattern: Operand,
    count: usize,
}

impl Expression {
    pub fn parse(raw: impl AsRef<[u8]>) -> Result<Self, Error> {
        let bytes = raw.as_ref();
        if bytes.len() > MAX_BYTES {
            return Err(Error {
                span: MAX_BYTES..bytes.len(),
                kind: Kind::ExpressionBytes,
            });
        }
        let text = std::str::from_utf8(bytes).map_err(|e| {
            let at = e.valid_up_to();
            Error {
                span: at..e.error_len().map_or(bytes.len(), |n| at + n),
                kind: Kind::Utf8,
            }
        })?;
        let mut input = Parser { text, at: 0 };
        input.require("events")?;
        let filter = input.stage("jq")?;
        let pattern = input.stage("matches")?;
        let count = input.limit()?;
        input.space();
        if input.at != text.len() {
            return Err(input.expected("end of expression"));
        }
        Ok(Self {
            filter,
            pattern,
            count,
        })
    }

    /// Return exactly the arguments to `host::plan`, even for a zero limit.
    pub fn compile(&self) -> Result<(Query<'_>, Regex, usize), Error> {
        let filter = Query::compile(&self.filter.text).map_err(|e| Error {
            span: match e {
                CompileError::QueryBytes => {
                    self.filter.source(MAX_QUERY_BYTES..self.filter.text.len())
                }
                CompileError::Syntax(at) | CompileError::Operations(at) => self.query_span(at),
            },
            kind: Kind::Jq(e),
        })?;
        let pattern = Regex::new(self.pattern.text.as_bytes()).map_err(|e| Error {
            span: self.pattern.source(e.span),
            kind: Kind::Matches(e.kind),
        })?;
        Ok((filter, pattern, self.count))
    }

    /// Map a jq instruction or compile offset from this expression.
    pub fn query_span(&self, at: usize) -> Range<usize> {
        self.filter.source(at..(at + 1).min(self.filter.text.len()))
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        self.at = self.text.len() - self.text[self.at..].trim_ascii_start().len();
    }

    fn expected(&self, token: &'static str) -> Error {
        Error {
            span: self.at..(self.at + 1).min(self.text.len()),
            kind: Kind::Expected(token),
        }
    }

    fn require(&mut self, token: &'static str) -> Result<(), Error> {
        self.space();
        if !self.text[self.at..].starts_with(token) {
            return Err(self.expected(token));
        }
        self.at += token.len();
        Ok(())
    }

    fn open(&mut self, name: &'static str) -> Result<(), Error> {
        self.require("|")?;
        self.require(name)?;
        self.require("(")
    }

    fn limit(&mut self) -> Result<usize, Error> {
        self.open("limit")?;
        self.space();
        let start = self.at;
        let digits = self.text[start..]
            .split(')')
            .next()
            .unwrap_or_default()
            .trim_ascii_end();
        self.at += digits.len();
        let err = Error {
            span: start..self.at,
            kind: Kind::Limit,
        };
        // usize::from_str also accepts a leading plus.
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(err);
        }
        let n = digits.parse().map_err(|_| err)?;
        self.require(")")?;
        Ok(n)
    }

    fn stage(&mut self, name: &'static str) -> Result<Operand, Error> {
        self.open(name)?;
        self.require("'")?;
        let start = self.at;
        let mut text = String::new();
        let mut chars = self.text[start..].chars();
        loop {
            let Some(ch) = chars.next() else {
                return Err(self.expected("'"));
            };
            self.at += ch.len_utf8();
            match ch {
                '\'' => break,
                '\\' => match chars.next() {
                    Some(c @ ('\'' | '\\')) => {
                        text.push(c);
                        self.at += 1;
                    }
                    other => {
                        return Err(Error {
                            span: self.at - 1..self.at + other.map_or(0, char::len_utf8),
                            kind: Kind::Escape,
                        });
                    }
                },
                _ => text.push(ch),
            }
        }
        self.require(")")?;
        Ok(Operand { start, text })
    }
}
