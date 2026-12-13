//! Keep possible closing lines out of both comment matchers until settled.
//! Only lookahead advances during a probe. Replay from the original lexer
//! cut once, even if the last byte of a very long line disproves the close.
use super::{Budget, End, LIMIT, Pages, Restart, Syntax, fragment};
use crate::{highlight::Tokens, markdown::Closer};
use std::io;

pub(super) enum Step {
    Advanced,
    Yield,
    Wait,
}

pub(super) enum Gate {
    New,
    Probe(u64, Closer),
    Replay { closing: bool },
}

impl Gate {
    pub(super) fn walk(
        &mut self,
        cursor: &mut Restart,
        pages: &mut Pages,
        budget: &mut Budget,
        out: &mut impl Tokens,
    ) -> io::Result<Step> {
        while budget.bytes >= LIMIT as u64 && budget.lines > 0 {
            let at = match self {
                Self::Probe(offset, _) => *offset,
                _ => cursor.at,
            };
            let Some((part, raw)) = fragment(pages, at, cursor.starts_line)? else {
                return Ok(Step::Wait);
            };
            budget.lines -= 1;
            let complete = part.end != End::Open;
            // A whole delimiter is classified before its nested lexer runs.
            if matches!(self, Self::New)
                && !(complete && cursor.starts_line)
                && let Syntax::Prose(md) = &cursor.syntax
                && let Some(closer) = md.closer(cursor.starts_line)
            {
                *self = Self::Probe(at, closer);
            }
            if let Self::Probe(offset, closer) = self {
                let bytes = if complete {
                    part.bytes
                } else {
                    part.bytes.strip_suffix(b"\r").unwrap_or(part.bytes)
                };
                budget.bytes -= raw.len() as u64;
                *offset += bytes.len() as u64;
                if let Some(closing) = closer.probe(bytes, complete) {
                    *self = Self::Replay { closing };
                }
                continue;
            }
            let closing = matches!(self, Self::Replay { closing: true });
            let n = match &mut cursor.syntax {
                Syntax::Code(code) => code.fragment(&part, out),
                Syntax::Prose(md) => md.comments(&part, closing, out),
            }?;
            cursor.consume(&part, raw, n)?;
            if cursor.starts_line {
                *self = Self::New;
            }
            budget.bytes -= cursor.at - at;
            return Ok(Step::Advanced);
        }
        Ok(Step::Yield)
    }
}
