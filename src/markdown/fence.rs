//! Incremental fence recognition. An apparent delimiter can be invalidated
//! by the last byte of the line, even after its prefix has been displayed.

use std::io;

use super::{Fence, Highlighter, Markdown};
use crate::lang;

/// Probe only the unsettled suffix of a possible closer. An existing
/// rendering checkpoint can already be partway through the marker.
pub struct Closer(Scan);

impl Markdown {
    pub(crate) fn closer(&self, starts_line: bool) -> Option<Closer> {
        // No current comment opener can consist of just fence markers
        // and spaces. Without a pending comment, the nested lexer can
        // advance safely until a byte disproves the closer.
        if !self.continues_comment() {
            return None;
        }
        let scan = if starts_line {
            Scan::begin(self.fence.as_ref())
        } else {
            self.scan.clone()
        };
        matches!(scan, Scan::Close { .. }).then_some(Closer(scan))
    }
}

impl Closer {
    pub(crate) fn push(&mut self, bytes: &[u8], complete: bool) -> io::Result<Option<bool>> {
        self.0.push(bytes)?;
        Ok(if complete {
            Some(self.0.finish(&mut None))
        } else if matches!(self.0, Scan::Literal) {
            Some(false)
        } else {
            None
        })
    }
}

/// Only a supported language name must fit. Longer labels select plain code.
const NAME_LIMIT: usize = 32;

#[derive(Clone, Default)]
pub(super) struct Name {
    bytes: [u8; NAME_LIMIT],
    len: usize,
    done: bool,
}

impl Name {
    fn push(&mut self, bytes: &[u8]) {
        if self.done {
            return;
        }
        for &b in bytes {
            if self.len == 0 && b.is_ascii_whitespace() {
                continue;
            }
            if b.is_ascii_whitespace() || matches!(b, b',' | b'{') {
                self.done = true;
                break;
            }
            if let Some(dest) = self.bytes.get_mut(self.len) {
                *dest = b;
            } else {
                self.done = true;
            }
            self.len += 1;
            if self.done {
                break;
            }
        }
    }

    fn code(&self) -> Option<Highlighter> {
        lang::by_name(self.bytes.get(..self.len)?)
            .filter(|l| l.kind == lang::Kind::Code)
            .map(Highlighter::new)
    }
}

#[derive(Clone)]
pub(super) enum Scan {
    Indent,
    Open {
        marker: u8,
        len: usize,
        info: Option<Name>,
    },
    Close {
        marker: u8,
        remaining: usize,
    },
    Literal,
}

impl Scan {
    pub(super) fn begin(fence: Option<&Fence>) -> Self {
        fence.map_or(Self::Indent, |f| Self::Close {
            marker: f.marker,
            remaining: f.len,
        })
    }

    pub(super) fn push(&mut self, mut text: &[u8]) -> io::Result<()> {
        if matches!(self, Self::Indent) {
            text = &text[text.iter().take_while(|&&b| b == b' ').count()..];
            let Some(&marker) = text.first() else {
                return Ok(());
            };
            *self = if matches!(marker, b'`' | b'~') {
                Self::Open {
                    marker,
                    len: 0,
                    info: None,
                }
            } else {
                Self::Literal
            };
        }
        match self {
            Self::Open { marker, len, info } => {
                if info.is_none() {
                    let run = text.iter().take_while(|&&b| b == *marker).count();
                    *len = len
                        .checked_add(run)
                        .ok_or_else(|| io::Error::other("fence length overflow"))?;
                    text = &text[run..];
                }
                if !text.is_empty() {
                    if *len < 3 || (*marker == b'`' && text.contains(&b'`')) {
                        *self = Self::Literal;
                    } else {
                        info.get_or_insert_with(Name::default).push(text);
                    }
                }
            }
            Self::Close { marker, remaining } => {
                for &b in text {
                    if b == *marker {
                        *remaining = remaining.saturating_sub(1);
                    } else if b != b' ' {
                        *self = Self::Literal;
                        break;
                    }
                }
            }
            Self::Indent | Self::Literal => {}
        }
        Ok(())
    }

    /// Commit the transition only at LF or EOF.
    pub(super) fn finish(&self, fence: &mut Option<Fence>) -> bool {
        match self {
            Self::Open { marker, len, info } if *len >= 3 => {
                *fence = Some(Fence {
                    marker: *marker,
                    len: *len,
                    code: info.as_ref().and_then(Name::code),
                });
            }
            Self::Close { remaining: 0, .. } => *fence = None,
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_name_and_alias_fits() {
        for language in lang::ALL.iter().filter(|l| l.kind == lang::Kind::Code) {
            for name in std::iter::once(language.name).chain(language.aliases.iter().copied()) {
                assert!(name.len() <= NAME_LIMIT, "{name}");
            }
        }
    }

    #[test]
    fn a_possible_closer_cannot_begin_a_comment() {
        for lang in lang::ALL {
            let block = lang.block_comment.map(|(open, _)| open);
            for open in lang.line_comments.iter().copied().chain(block) {
                for &marker in b"`~" {
                    assert!(
                        open.iter().any(|&b| b != marker && b != b' '),
                        "{}",
                        lang.name
                    );
                }
            }
        }
    }
}
