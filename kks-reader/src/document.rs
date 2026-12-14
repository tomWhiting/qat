//! The original writing, kept byte for byte, and its addressable blocks.
//!
//! Supported Markdown subset (see [`Markdown::limits`]): ATX headings,
//! paragraphs, list items and fenced code. Everything else is a paragraph.

use std::fmt;
use std::ops::Range;

/// Document-order identity, starting at 1. Shown and exchanged as a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(pub u32);

impl fmt::Display for BlockId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl BlockId {
    /// Accept `3` or `b3`. Reject signs, spaces and overflow.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('b').unwrap_or(text);
        if digits.is_empty() || digits.len() > 9 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok().map(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Heading(u8),
    Paragraph,
    ListItem { ordered: bool, depth: u8 },
    Code,
}

impl Kind {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Heading(_) => "heading",
            Self::Paragraph => "paragraph",
            Self::ListItem { .. } => "item",
            Self::Code => "code",
        }
    }
}

/// `span` is a half-open byte range in the original, from the first byte of
/// the block's first line to the end of its last line, excluding that
/// line's terminator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub id: BlockId,
    pub kind: Kind,
    pub span: Range<usize>,
}

/// Replaceable block finder.
pub trait Segmenter {
    fn name(&self) -> &'static str;
    fn limits(&self) -> &'static str;
    fn segment(&self, bytes: &[u8]) -> Vec<Block>;
}

pub struct Markdown;

impl Segmenter for Markdown {
    fn name(&self) -> &'static str {
        "markdown-blocks/1"
    }

    fn limits(&self) -> &'static str {
        "Recognised: ATX headings (# to ######), paragraphs, list items (-, *, + or digits \
         followed by . or )), fenced code (``` or ~~~, closed by a fence of the same character \
         at least as long, or by end of input). A list item or paragraph absorbs following \
         non-blank lines. Depth is leading spaces divided by two. Not recognised and read as \
         paragraphs or items: setext headings, block quotes, tables, HTML blocks, indented \
         code, thematic breaks. Inline markup is never parsed, so backticks and emphasis stay \
         in the block text. Lines are split on LF and a CR before LF is excluded from spans. \
         Invalid UTF-8 is kept in the bytes and shown escaped."
    }

    fn segment(&self, bytes: &[u8]) -> Vec<Block> {
        let mut blocks: Vec<Block> = Vec::new();
        let mut open: Option<(Kind, usize, usize)> = None;
        let mut fence: Option<(u8, usize)> = None;
        let close = |open: &mut Option<(Kind, usize, usize)>, blocks: &mut Vec<Block>| {
            if let Some((kind, start, end)) = open.take() {
                blocks.push(Block {
                    id: BlockId(0),
                    kind,
                    span: start..end,
                });
            }
        };
        let mut at = 0;
        while at < bytes.len() {
            let nl = bytes[at..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(bytes.len(), |n| at + n);
            let mut end = nl;
            if end > at && bytes[end - 1] == b'\r' {
                end -= 1;
            }
            let line = &bytes[at..end];
            let indent = line.iter().take_while(|&&b| b == b' ').count();
            let body = &line[indent..];
            let blank = body.iter().all(u8::is_ascii_whitespace);
            if let Some((ch, n)) = fence {
                if let Some(o) = open.as_mut() {
                    o.2 = end;
                }
                let run = body.iter().take_while(|&&b| b == ch).count();
                if run >= n && body[run..].iter().all(u8::is_ascii_whitespace) {
                    close(&mut open, &mut blocks);
                    fence = None;
                }
            } else if blank {
                close(&mut open, &mut blocks);
            } else if let Some(f) = fence_open(body).filter(|_| indent <= 3) {
                close(&mut open, &mut blocks);
                open = Some((Kind::Code, at, end));
                fence = Some(f);
            } else if let Some(level) = heading(body).filter(|_| indent <= 3) {
                close(&mut open, &mut blocks);
                blocks.push(Block {
                    id: BlockId(0),
                    kind: Kind::Heading(level),
                    span: at..end,
                });
            } else if let Some(ordered) = list_marker(body) {
                close(&mut open, &mut blocks);
                let depth = u8::try_from(indent / 2).unwrap_or(u8::MAX);
                open = Some((Kind::ListItem { ordered, depth }, at, end));
            } else if let Some(o) = open.as_mut() {
                o.2 = end;
            } else {
                open = Some((Kind::Paragraph, at, end));
            }
            if nl == bytes.len() {
                break;
            }
            at = nl + 1;
        }
        close(&mut open, &mut blocks);
        for (i, b) in blocks.iter_mut().enumerate() {
            b.id = BlockId(u32::try_from(i + 1).unwrap_or(u32::MAX));
        }
        blocks
    }
}

fn fence_open(body: &[u8]) -> Option<(u8, usize)> {
    let ch = *body.first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let run = body.iter().take_while(|&&b| b == ch).count();
    (run >= 3).then_some((ch, run))
}

fn heading(body: &[u8]) -> Option<u8> {
    let run = body.iter().take_while(|&&b| b == b'#').count();
    if !(1..=6).contains(&run) {
        return None;
    }
    matches!(body.get(run), None | Some(b' ' | b'\t')).then_some(run as u8)
}

fn list_marker(body: &[u8]) -> Option<bool> {
    if matches!(body, [b'-' | b'*' | b'+', b' ', ..]) {
        return Some(false);
    }
    let digits = body.iter().take_while(|b| b.is_ascii_digit()).count();
    if (1..=9).contains(&digits) && matches!(body[digits..], [b'.' | b')', b' ', ..]) {
        return Some(true);
    }
    None
}

/// Immutable once built. `available` is false for sessions that never kept
/// their original, such as imported legacy recordings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    pub origin: String,
    pub bytes: Vec<u8>,
    pub blocks: Vec<Block>,
    pub segmenter: String,
    pub available: bool,
}

impl Document {
    #[must_use]
    pub fn new(origin: &str, bytes: Vec<u8>, segmenter: &dyn Segmenter) -> Self {
        let blocks = segmenter.segment(&bytes);
        Self {
            origin: origin.into(),
            bytes,
            blocks,
            segmenter: segmenter.name().into(),
            available: true,
        }
    }

    #[must_use]
    pub fn unavailable(origin: &str) -> Self {
        Self {
            origin: origin.into(),
            bytes: Vec::new(),
            blocks: Vec::new(),
            segmenter: "none".into(),
            available: false,
        }
    }

    #[must_use]
    pub fn raw(&self, block: &Block) -> &[u8] {
        &self.bytes[block.span.clone()]
    }

    #[must_use]
    pub fn index(&self, id: BlockId) -> Option<usize> {
        self.blocks.iter().position(|b| b.id == id)
    }

    #[must_use]
    pub fn ids(&self) -> Vec<BlockId> {
        self.blocks.iter().map(|b| b.id).collect()
    }

    /// FNV-1a 64. Detects a changed original, not tampering.
    #[must_use]
    pub fn fingerprint(&self) -> u64 {
        self.bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_cover_only_content_lines() {
        let src = b"# T\n\npara one\nstill para\n\n- a\n  more a\n1. b\n\n~~~\n# not heading\n\n- x\n~~~\ntail";
        let doc = Document::new("t", src.to_vec(), &Markdown);
        let kinds: Vec<_> = doc.blocks.iter().map(|b| b.kind.name()).collect();
        assert_eq!(
            kinds,
            ["heading", "paragraph", "item", "item", "code", "paragraph"]
        );
        assert_eq!(doc.raw(&doc.blocks[1]), b"para one\nstill para");
        assert_eq!(doc.raw(&doc.blocks[2]), b"- a\n  more a");
        assert_eq!(doc.raw(&doc.blocks[5]), b"tail");
        let mut last = 0;
        for b in &doc.blocks {
            assert!(b.span.start >= last && b.span.end > b.span.start);
            assert!(src[last..b.span.start].iter().all(u8::is_ascii_whitespace));
            last = b.span.end;
        }
        assert_eq!(doc.bytes, src);
    }

    #[test]
    fn unterminated_fence_and_crlf() {
        let doc = Document::new("t", b"a\r\n\r\n```\r\ncode".to_vec(), &Markdown);
        assert_eq!(doc.raw(&doc.blocks[0]), b"a");
        assert_eq!(doc.blocks[1].kind, Kind::Code);
        assert_eq!(doc.raw(&doc.blocks[1]), b"```\r\ncode");
        assert_eq!(BlockId::parse("b12"), Some(BlockId(12)));
        assert_eq!(BlockId::parse("-1"), None);
        assert_eq!(BlockId::parse(""), None);
    }
}
