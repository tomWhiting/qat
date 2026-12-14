//! Exact lexer restarts at settled byte positions. Layout and colour depth
//! affect paint, never the state passed to the following physical line.

mod comments;
mod domains;
mod scope;
pub(super) use comments::Comments;
pub(super) use domains::{Domains, Part};

use std::io::{self, Write};
use std::ops::Range;

use qat_source::lines::{End, Fragment};
use qat_source::pages::{LIMIT, Pages};

use crate::highlight::Highlighter;
use crate::lang::{Kind, Lang, RECORD_LINES};
use crate::markdown::Markdown;
use crate::out::{Layout, Out};
use crate::style::{Depth, Style};

#[derive(Clone)]
enum Syntax {
    Code(Highlighter),
    Prose(Markdown),
}

impl Syntax {
    const fn continues_comment(&self) -> bool {
        match self {
            Self::Code(code) => code.continues_comment(),
            Self::Prose(md) => md.continues_comment(),
        }
    }

    const fn initial(lang: &'static Lang) -> Option<Self> {
        match lang.kind {
            Kind::Code => Some(Self::Code(Highlighter::new(lang))),
            Kind::Markdown => Some(Self::Prose(Markdown::new())),
            Kind::Plain => None,
        }
    }

    fn line(&mut self, bytes: &[u8], width: usize, out: &mut Out<impl Write>) -> io::Result<()> {
        let text = content(bytes);
        match self {
            Self::Code(code) => code.line(text, out),
            Self::Prose(md) => md
                .fragment(
                    &Fragment {
                        bytes: text,
                        starts_line: true,
                        end: End::Eof,
                    },
                    width,
                    out,
                )
                .map(drop),
        }
    }
}

pub(super) fn content(bytes: &[u8]) -> &[u8] {
    let Some(line) = bytes.strip_suffix(b"\n") else {
        return bytes;
    };
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// A lexer restart can lie either side of a display cut. A fragment saves
/// the first *unconsumed* byte, so the next window sees all deferred input.
#[derive(Clone)]
struct Restart {
    layout: Option<Layout>,
    at: u64,
    starts_line: bool,
    syntax: Syntax,
}

impl Restart {
    /// Consume one deterministic lexer window, independent of display cuts.
    /// Leave a short live tail pending until its interpretation is known.
    fn advance(
        &mut self,
        pages: &mut Pages,
        width: usize,
        out: &mut Out<impl Write>,
    ) -> io::Result<bool> {
        let Some((part, raw)) = fragment(pages, self.at, self.starts_line)? else {
            return Ok(false);
        };
        let n = match &mut self.syntax {
            Syntax::Code(code) => code.fragment(&part, out),
            Syntax::Prose(md) => md.fragment(&part, width, out),
        }?;
        self.consume(&part, raw, n)?;
        Ok(true)
    }

    fn consume(&mut self, part: &Fragment<'_>, raw: &[u8], n: usize) -> io::Result<()> {
        let open = part.end == End::Open;
        if n > part.bytes.len() || (!open && n != part.bytes.len()) || (open && n == 0) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let used = if open { n } else { raw.len() };
        if let Some(layout) = &mut self.layout {
            if open {
                layout.advance(&raw[..used]);
            } else {
                *layout = Layout::default();
            }
        }
        self.at += used as u64;
        self.starts_line = raw.ends_with(b"\n");
        Ok(())
    }
}

// Search, fence lookahead and paint agree on provisional line ends.
fn fragment(
    pages: &mut Pages,
    at: u64,
    starts_line: bool,
) -> io::Result<Option<(Fragment<'_>, &[u8])>> {
    let live = pages.is_live();
    let end = pages.end();
    let bytes = pages.context_window(at)?;
    let newline = bytes.iter().position(|&b| b == b'\n');
    let open = newline.is_none() && end - at > LIMIT as u64;
    if bytes.is_empty() || (!open && newline.is_none() && live) {
        return Ok(None);
    }
    let raw = newline.map_or(bytes, |n| &bytes[..=n]);
    let part = Fragment {
        bytes: content(raw),
        starts_line,
        end: if open { End::Open } else { End::Eof },
    };
    Ok(Some((part, raw)))
}

type Entry = Option<Restart>;
const SLOTS: usize = 32;
const NEAR: usize = 16;
const STEP: u64 = 512;

pub(super) struct History {
    recent: [Entry; NEAR],
    newest: usize,
    local: [Entry; NEAR],
    sparse: [Entry; SLOTS],
    stride: u64,
    replay: Entry,
    // Target and left edge of the LF-free suffix scanned so far.
    rewind: Option<(u64, u64)>,
    before: Entry,
    after: Entry,
}

impl History {
    pub(super) const fn new() -> Self {
        Self {
            recent: [const { None }; NEAR],
            newest: 0,
            local: [const { None }; NEAR],
            sparse: [const { None }; SLOTS],
            stride: 1024,
            replay: None,
            rewind: None,
            before: None,
            after: None,
        }
    }

    /// Bracket the retained start with adjacent lexer cuts. The later cut
    /// is always in the visible interval before the next read. The earlier
    /// cut stays within one window of the new start even on a short read.
    pub(super) fn retain(&mut self, pages: &mut Pages, lang: &'static Lang) -> io::Result<()> {
        if pages.start() == 0 || lang.kind == Kind::Plain {
            return Ok(());
        }
        let mut cursor = self.after.take().unwrap_or_else(|| Restart {
            at: 0,
            starts_line: true,
            layout: lang.has(RECORD_LINES).then(Layout::default),
            syntax: Syntax::initial(lang).expect("code or Markdown"),
        });
        if cursor.at < pages.start() {
            let mut sink = Out::new(io::sink(), Depth::None);
            while cursor.at < pages.start() {
                self.before = Some(cursor.clone());
                if !cursor.advance(pages, 1, &mut sink)? {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
        }
        self.after = Some(cursor);
        Ok(())
    }

    fn predecessor(&self, lang: &'static Lang, earliest: u64, at: u64) -> Entry {
        if lang.kind == Kind::Plain {
            return None;
        }
        // Forward rendering normally asks for the state just produced.
        if let Some(last) = &self.recent[self.newest]
            && last.at == at
            && last.at >= earliest
        {
            return Some(last.clone());
        }
        self.recent
            .iter()
            .chain(&self.local)
            .chain(&self.sparse)
            .chain([&self.replay, &self.after])
            .flatten()
            .filter(|p| p.at >= earliest && p.at <= at)
            .max_by_key(|p| p.at)
            .cloned()
            .or_else(|| {
                if earliest != 0 {
                    return self.before.as_ref().filter(|p| p.at <= at).cloned();
                }
                Some(Restart {
                    at: 0,
                    starts_line: true,
                    layout: lang.has(RECORD_LINES).then(Layout::default),
                    syntax: Syntax::initial(lang)?,
                })
            })
    }

    /// A complete physical line needs no second page lookup or nearest
    /// predecessor search. The exact state is usually the newest one.
    pub(super) fn line(
        &mut self,
        lang: &'static Lang,
        at: u64,
        bytes: &[u8],
        width: usize,
        out: &mut Out<impl Write>,
    ) -> io::Result<bool> {
        // The caller established a complete physical line. A display
        // piece inside a long record must still resume from lexer state.
        if lang.has(RECORD_LINES) {
            Highlighter::new(lang).line(content(bytes), out)?;
            return Ok(true);
        }
        let Some(mut syntax) = self.exact(lang, at) else {
            return Ok(false);
        };
        syntax.line(bytes, width, out)?;
        if bytes.ends_with(b"\n") {
            self.save(at, at + bytes.len() as u64, syntax);
        }
        Ok(true)
    }

    fn exact(&self, lang: &'static Lang, at: u64) -> Option<Syntax> {
        if lang.kind == Kind::Plain || at == 0 {
            return Syntax::initial(lang);
        }
        self.recent[self.newest..]
            .iter()
            .chain(&self.recent[..self.newest])
            .chain(&self.local)
            .chain(&self.sparse)
            .chain([&self.replay, &self.after])
            .flatten()
            .find(|p| p.at == at && p.starts_line)
            .map(|p| p.syntax.clone())
    }

    fn save(&mut self, start: u64, next: u64, syntax: Syntax) {
        self.remember(
            start,
            Restart {
                at: next,
                starts_line: true,
                layout: None,
                syntax,
            },
        );
    }

    fn remember(&mut self, start: u64, restart: Restart) {
        let next = restart.at;
        // A full repaint can consume the entire recent ring. Preserve
        // nearby restarts independently of terminal height and file size.
        if start / STEP != next / STEP {
            let slot = usize::try_from(next / STEP % NEAR as u64).expect("bounded local grid");
            self.local[slot] = Some(restart.clone());
        }
        // Sample the first settled lexer position at or beyond each grid
        // point. Doubling the stride preserves every second restart.
        while next / self.stride > SLOTS as u64 {
            self.stride *= 2;
            for i in 0..SLOTS / 2 {
                self.sparse[i] = self.sparse[2 * i + 1].take();
            }
            self.sparse[SLOTS / 2..].fill(None);
        }
        if start / self.stride != next / self.stride {
            // A long line can cross multiple grid points. Only the last
            // needs a slot: all of them have the same restart offset.
            let index = usize::try_from(next / self.stride - 1).expect("bounded grid");
            self.sparse[index] = Some(restart.clone());
        }
        self.newest = (self.newest + 1) % NEAR;
        self.recent[self.newest] = Some(restart);
    }

    fn remember_piece(&mut self, start: u64, cursor: &Restart) {
        // A repaint often traverses the very same two windows. Repeated
        // insertions could evict the only restart before this piece.
        if !self.recent.iter().flatten().any(|p| p.at == cursor.at) {
            self.remember(start, cursor.clone());
        }
    }

    /// Render one display piece. Return false before writing anything if its
    /// entry state is unavailable or the producer may still change the line.
    pub(super) fn render(
        &mut self,
        pages: &mut Pages,
        lang: &'static Lang,
        range: Range<u64>,
        width: usize,
        out: &mut Out<impl Write>,
    ) -> io::Result<bool> {
        if lang.kind == Kind::Plain {
            return Ok(false);
        }
        let live = pages.is_live();
        let end = pages.end();
        let Some(piece) = pages.at(range.start)? else {
            return Ok(false);
        };
        if range.start + piece.bytes.len() as u64 != range.end {
            return Ok(false);
        }
        let newline = piece.bytes.ends_with(b"\n");
        if live && range.end == end && !newline {
            return Ok(false);
        }
        if !piece.continued && (newline || range.end == end) {
            return self.line(lang, range.start, piece.bytes, width, out);
        }
        let take = content(piece.bytes).len();
        let mut cursor = if lang.has(RECORD_LINES) && !piece.continued {
            let start = Restart {
                at: range.start,
                starts_line: true,
                layout: Some(Layout::default()),
                syntax: Syntax::Code(Highlighter::new(lang)),
            };
            // Complete JSONL records skip history. The first lexer window
            // can run past the display cut, so the next piece still needs
            // the restart at the preceding LF.
            if range.start != 0 {
                self.remember_piece(range.start - 1, &start);
            }
            start
        } else if let Some(previous) = self.predecessor(lang, pages.start(), range.start) {
            previous
        } else {
            return Ok(false);
        };
        let gap = range.start - cursor.at;
        if gap >= LIMIT as u64 {
            return Ok(false);
        }
        let skip = usize::try_from(gap).expect("bounded by window");
        // A cell has its own checkpoint at the display cut. The record
        // restart can still be inside an unrelated sibling's string.
        let whole = lang.has(RECORD_LINES) && !out.expanding();
        if whole && out.layout.is_some() {
            out.layout = cursor.layout;
        }
        if skip > 0 {
            let first = pages.context_window(cursor.at)?;
            if whole && let Some(layout) = &mut out.layout {
                layout.advance(&first[..skip]);
            }
            // A live prefix may already have been published literally.
            // Normal Markdown lines can hide bytes, so never clip those.
            if first[..skip].contains(&b'\n')
                || (lang.kind == Kind::Markdown
                    && cursor.starts_line
                    && (first.contains(&b'\n') || end - cursor.at <= LIMIT as u64))
            {
                return Ok(false);
            }
        }
        // Oversized lines emit source bytes in order. Clip before terminal
        // escaping, so display boundaries can differ from lexer boundaries.
        out.clip(skip, take);
        while cursor.at < range.end {
            let at = cursor.at;
            if !cursor.advance(pages, width, out)? {
                // Only the incomplete tail of a live window remains.
                out.paint(Style::PLAIN, pages.window(at)?)?;
                break;
            }
            if cursor.at < end || cursor.starts_line {
                self.remember_piece(at, &cursor);
            }
        }
        Ok(true)
    }

    // Find a record start before a continuation piece. Stop at the
    // nearest existing restart or the live floor. Only LF permits a
    // fresh lexer. A display cut or history eviction never does.
    fn record_start(
        &mut self,
        pages: &mut Pages,
        target: u64,
        cursor: &mut Restart,
        lang: &'static Lang,
        budget: &mut Budget,
    ) -> io::Result<bool> {
        let mut end = self
            .rewind
            .filter(|&(at, _)| at == target)
            .map_or(target, |(_, edge)| edge);
        let floor = cursor.at.max(pages.start());
        while end > floor {
            if budget.bytes < LIMIT as u64 {
                self.rewind = Some((target, end));
                return Ok(true);
            }
            let start = end.saturating_sub(LIMIT as u64).max(floor);
            let len = usize::try_from(end - start).expect("one window");
            let bytes = &pages.window(start)?[..len];
            budget.bytes -= end - start;
            if let Some(lf) = bytes.iter().rposition(|&b| b == b'\n') {
                let at = start + lf as u64 + 1;
                *cursor = Restart {
                    at,
                    starts_line: true,
                    layout: Some(Layout::default()),
                    syntax: Syntax::Code(Highlighter::new(lang)),
                };
                self.remember(at - 1, cursor.clone());
                end = at;
                break;
            }
            end = start;
        }
        self.rewind = Some((target, end));
        Ok(false)
    }

    /// Recover from the nearest valid predecessor. Preserve batch progress
    /// separately so a repaint cannot evict the work between input events.
    pub(super) fn recover(
        &mut self,
        pages: &mut Pages,
        lang: &'static Lang,
        target: u64,
        budget: &mut Budget,
    ) -> io::Result<bool> {
        if target == 0 || target > pages.end() || target < pages.start() {
            return Ok(false);
        }
        if lang.has(RECORD_LINES) && pages.at(target)?.is_none_or(|piece| !piece.continued) {
            return Ok(false);
        }
        let Some(mut cursor) = self.predecessor(lang, pages.start(), target) else {
            return Ok(false);
        };
        if cursor.at == target {
            return Ok(false);
        }
        if lang.has(RECORD_LINES) && self.record_start(pages, target, &mut cursor, lang, budget)? {
            return Ok(true);
        }
        let mut sink = Out::new(io::sink(), Depth::None);
        while cursor.at < target {
            if !budget.available() {
                self.replay = Some(cursor);
                return Ok(true);
            }
            let at = cursor.at;
            if !cursor.advance(pages, 1, &mut sink)? {
                return Ok(false);
            }
            budget.charge(cursor.at - at);
            if cursor.at > target || (cursor.at == pages.end() && !cursor.starts_line) {
                return Ok(false);
            }
            self.remember(at, cursor.clone());
        }
        Ok(false)
    }
}

const BATCH: u64 = 64 * 1024;

pub(super) struct Budget {
    lines: usize,
    bytes: u64,
}

impl Budget {
    pub(super) const fn available(&self) -> bool {
        self.lines != 0 && self.bytes >= LIMIT as u64
    }

    pub(super) const fn charge(&mut self, n: u64) {
        self.lines -= 1;
        self.bytes -= n;
    }
    pub(super) const fn new() -> Self {
        Self {
            lines: 256,
            bytes: BATCH,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::RUST;
    use crate::style::theme;

    #[test]
    fn replay_yields_and_retains_the_open_comment() {
        let input = format!("/*\r\n{}fn example() {{}}\n", "x\n".repeat(900));
        let mut pages = Pages::live().expect("history");
        pages.ingest(&mut input.as_bytes(), 0).expect("read");
        let target = 1804;
        let mut history = History::new();
        for more in [true, true, true, false] {
            assert_eq!(
                history
                    .recover(&mut pages, &RUST, target, &mut Budget::new())
                    .expect("replay"),
                more
            );
        }
        let mut syntax = history.exact(&RUST, target).expect("recovered");
        let mut actual = Out::new(Vec::new(), Depth::TrueColor);
        syntax
            .line(b"fn example() {}\n", 80, &mut actual)
            .expect("style");
        let mut expected = Out::new(Vec::new(), Depth::TrueColor);
        expected
            .paint(theme::COMMENT, b"fn example() {}")
            .expect("comment");
        actual.flush().expect("output");
        expected.flush().expect("output");
        assert_eq!(actual.into_inner(), expected.into_inner());
    }

    #[test]
    fn sparse_restarts_survive_resampling_after_local_eviction() {
        let mut history = History::new();
        for line in 0..10_000 {
            history.save(
                line * 19,
                (line + 1) * 19,
                Syntax::Code(Highlighter::new(&RUST)),
            );
        }
        assert_eq!(history.stride, 8192);
        for grid in 1..=190_000 / history.stride {
            let offset = (grid * history.stride).div_ceil(19) * 19;
            assert!(history.exact(&RUST, offset).is_some(), "{offset}");
        }
    }

    #[test]
    fn jsonl_cold_continuation_replays_only_the_active_record() {
        use crate::lang::JSONL;
        // Replaying the earlier short records would take over 100 batches.
        let prefix = "null\r\n".repeat(40_000);
        let input = format!("{prefix}\"{}\"\ntrue\n", "x".repeat(16 * LIMIT));
        let mut reader = input.as_bytes();
        let mut pages = Pages::live().expect("history");
        while pages.is_live() {
            pages.ingest(&mut reader, 0).expect("read");
        }
        let mut history = History::new();
        let origin = prefix.len() as u64;
        let at = pages.containing(origin + 11 * LIMIT as u64).expect("piece");
        let n = pages.at(at).expect("read").expect("piece").bytes.len();
        assert!(
            history
                .recover(&mut pages, &JSONL, at, &mut Budget::new())
                .expect("bounded")
        );
        // A different complete record must be immediately usable.
        let next = pages.end() - 5;
        assert!(
            !history
                .recover(&mut pages, &JSONL, next, &mut Budget::new())
                .expect("independent record")
        );
        let mut batches = 1;
        while history
            .recover(&mut pages, &JSONL, at, &mut Budget::new())
            .expect("replay")
        {
            batches += 1;
            assert!(batches <= 8, "replayed prior records");
        }
        let mut painted = Out::terminal(Vec::new(), Depth::TrueColor);
        assert!(
            history
                .render(&mut pages, &JSONL, at..at + n as u64, 80, &mut painted)
                .expect("render")
        );
        let mut expected = Out::terminal(Vec::new(), Depth::TrueColor);
        expected
            .paint(theme::STRING, &vec![b'x'; n])
            .expect("style");
        assert!(painted.into_inner() == expected.into_inner());
    }

    #[test]
    fn cold_replay_yields_inside_a_long_line_then_recovers() {
        for (lang, prefix) in [(&RUST, "/*"), (&crate::lang::MARKDOWN, "```rust\r\n/*")] {
            let line = format!("{prefix}{}\r\n", "x".repeat(11 * LIMIT));
            let target = line.len() as u64;
            let input = format!("{line}fn hidden() {{}}\n");
            let mut pages = Pages::live().expect("history");
            let mut reader = input.as_bytes();
            while pages.is_live() {
                pages.ingest(&mut reader, 0).expect("read");
            }
            let mut history = History::new();
            assert!(
                history
                    .recover(&mut pages, lang, target, &mut Budget::new())
                    .expect("first batch")
            );
            assert!(history.exact(lang, target).is_none());
            for _ in 0..4 {
                // A repaint can displace every entry in the ordinary caches.
                history.recent.fill(None);
                history.local.fill(None);
                history.sparse.fill(None);
                if !history
                    .recover(&mut pages, lang, target, &mut Budget::new())
                    .expect("replay")
                {
                    break;
                }
            }
            let mut syntax = history.exact(lang, target).expect("settled");
            let mut actual = Out::new(Vec::new(), Depth::TrueColor);
            syntax
                .line(b"fn hidden() {}\n", 80, &mut actual)
                .expect("style");
            let mut expected = Out::new(Vec::new(), Depth::TrueColor);
            expected
                .paint(theme::COMMENT, b"fn hidden() {}")
                .expect("comment");
            assert_eq!(actual.into_inner(), expected.into_inner());
        }
    }

    #[test]
    fn clipped_pieces_preserve_style_and_source_mapping_at_different_cuts() {
        let mut line = format!("/*{}*/\r\n", "x".repeat(4 * LIMIT + 20)).into_bytes();
        line[LIMIT - 5..LIMIT - 1].copy_from_slice("🌏".as_bytes());
        line[2 * LIMIT + 19] = 1;
        let mut pages = Pages::live().expect("history");
        let mut reader = line.as_slice();
        while pages.is_live() {
            pages.ingest(&mut reader, 0).expect("read");
        }
        let mut history = History::new();
        let mut at = 0;
        while let Some(piece) = pages.at(at).expect("piece") {
            let next = at + piece.bytes.len() as u64;
            let text = content(piece.bytes);
            let mut out = Out::terminal(Vec::new(), Depth::TrueColor);
            out.track(text, 0..text.len());
            let mut expected = Out::terminal(Vec::new(), Depth::TrueColor);
            expected
                .paint(theme::COMMENT, text)
                .expect("styled comment");
            assert!(
                history
                    .render(&mut pages, &RUST, at..next, 80, &mut out)
                    .expect("paint")
            );
            let mapped = out.mapped().expect("clipped source");
            let actual = out.into_inner();
            let wanted = expected.into_inner();
            assert!(actual == wanted, "different bytes at {at}");
            assert_eq!(mapped.end, actual.len());
            assert_ne!(mapped.start, 0);
            at = next;
        }
        assert_eq!(at, pages.end());
        assert!(history.exact(&RUST, at).is_some());
    }

    #[test]
    fn repeated_paint_cannot_evict_its_own_fragment_restart() {
        let input = format!("//{}\n", "x".repeat(40 * LIMIT));
        let mut reader = input.as_bytes();
        let mut pages = Pages::live().expect("history");
        while pages.is_live() {
            pages.ingest(&mut reader, 0).expect("read");
        }
        let at = pages.containing(34 * LIMIT as u64).expect("piece");
        let next = at + pages.at(at).expect("page").expect("source").bytes.len() as u64;
        let mut history = History::new();
        for _ in 0..12 {
            if !history
                .recover(&mut pages, &RUST, at, &mut Budget::new())
                .expect("replay")
            {
                break;
            }
        }
        for _ in 0..2 * NEAR {
            let mut out = Out::new(io::sink(), Depth::TrueColor);
            assert!(
                history
                    .render(&mut pages, &RUST, at..next, 80, &mut out)
                    .expect("paint")
            );
        }
    }

    #[test]
    fn no_restart_from_a_suffix_or_an_unsettled_live_tail() {
        let mut pages = Pages::live().expect("history");
        let input = vec![b'x'; qat_source::pages::LIMIT + 1];
        let mut reader = input.as_slice();
        while !reader.is_empty() {
            pages.ingest(&mut reader, 0).expect("read");
        }
        let mut history = History::new();
        for target in [42, pages.end()] {
            assert!(
                !history
                    .recover(&mut pages, &RUST, target, &mut Budget::new())
                    .expect("literal")
            );
            assert!(history.exact(&RUST, target).is_none());
        }
    }
}
