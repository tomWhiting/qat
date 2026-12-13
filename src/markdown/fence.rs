//! Incremental fence recognition. An apparent delimiter can be invalidated
//! by the last byte of the line, even after its prefix has been displayed.

use std::io;

use super::{Fence, Highlighter, Markdown};
use crate::lang;

/// Probe only the unsettled suffix of a possible closer. An existing
/// rendering checkpoint can already be partway through the marker.
#[derive(Clone, Copy)]
pub struct Closer {
    marker: u8,
    remaining: usize,
    phase: Phase,
}

#[derive(Clone, Copy)]
enum Phase {
    Leading,
    Run,
    Trailing,
}

impl Markdown {
    pub(crate) fn closer(&self, starts_line: bool) -> Option<Closer> {
        // No current comment opener can consist of just fence markers
        // and spaces. Without a pending comment, the nested lexer can
        // advance safely until a byte disproves the closer.
        if !self.continues_comment() {
            return None;
        }
        if starts_line {
            self.fence.as_ref().map(Closer::new)
        } else if let Scan::Close(closer) = self.scan {
            Some(closer)
        } else {
            None
        }
    }
}

impl Closer {
    const fn new(fence: &Fence) -> Self {
        Self {
            marker: fence.marker,
            remaining: fence.len,
            phase: Phase::Leading,
        }
    }

    // Rejection is final, success still needs LF or actual EOF.
    pub(crate) fn probe(&mut self, bytes: &[u8], complete: bool) -> Option<bool> {
        if self.push(bytes) {
            complete.then_some(self.remaining == 0)
        } else {
            Some(false)
        }
    }

    // Once padding follows the run, even another marker rejects it.
    fn push(&mut self, bytes: &[u8]) -> bool {
        for &byte in bytes {
            match (self.phase, byte) {
                (Phase::Leading | Phase::Trailing, b' ') => {}
                (Phase::Run, b' ') if self.remaining == 0 => self.phase = Phase::Trailing,
                (Phase::Leading | Phase::Run, b) if b == self.marker => {
                    self.phase = Phase::Run;
                    self.remaining = self.remaining.saturating_sub(1);
                }
                _ => return false,
            }
        }
        true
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
    Close(Closer),
    Literal,
}

impl Scan {
    pub(super) fn begin(fence: Option<&Fence>) -> Self {
        fence.map_or(Self::Indent, |f| Self::Close(Closer::new(f)))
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
            Self::Close(closer) => {
                if !closer.push(text) {
                    *self = Self::Literal;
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
            Self::Close(closer) if closer.remaining == 0 => *fence = None,
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_run_survives_every_pair_of_cuts() {
        for (text, closes) in [
            ("~~ ~~", false),
            ("~~~~ ~", false),
            ("   ~~~~   ", true),
            (" ~~~~~~", true),
            (" ~~~ ", false),
            ("~~~~\t", false),
            ("\t~~~~", false),
            ("~~~~!", false),
            ("````", false),
            ("    ", false),
        ] {
            let fence = Fence {
                marker: b'~',
                len: 4,
                code: None,
            };
            let start = Scan::begin(Some(&fence));
            for i in 0..=text.len() {
                for j in i..=text.len() {
                    let mut scan = start.clone();
                    for part in [&text[..i], &text[i..j], &text[j..]] {
                        scan.push(part.as_bytes()).expect("bounded fragment");
                    }
                    let mut active = Some(fence);
                    assert_eq!(scan.finish(&mut active), closes, "{text:?} at {i}, {j}");
                    assert_eq!(active.is_none(), closes);
                }
            }
        }
    }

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
