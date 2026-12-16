//! Bounded input set and reusable rendering storage. Device handles for
//! named inputs are opened before acquisition and retained across promotion.

use std::fs::File;
use std::io::{self, IsTerminal, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use qat_source::pages::Pages;
use qat_view::rows::{Label, Line, content_width};

use super::syntax::{Budget, History, content};
use crate::Options;
use crate::args::{Arg, Parser};
use crate::lang::{self, Lang};
use crate::out::Out;
use crate::style::{Depth, Style};

use super::Place;
use super::search::Hit;

#[expect(
    clippy::disallowed_types,
    reason = "at most max_sources OS paths retained for headers and detection"
)]
pub(super) struct Document {
    pub pages: Pages,
    pub pipe: Option<File>,
    pub floor: Option<super::table::Floor>,
    name: PathBuf,
    language: Option<&'static Lang>,
    pub(super) history: History,
}

#[expect(
    clippy::disallowed_types,
    reason = "bounded by max_sources, storage allocated before terminal entry"
)]
pub(super) struct Inputs {
    pub docs: Vec<Document>,
    pub failed: bool,
    pub headers: bool,
}

impl Inputs {
    pub fn first(&self) -> Place {
        self.docs[0].first(0, self.headers)
    }

    /// Forget cached bytes and dependent lexer positions outside this
    /// frame. A live source always keeps its history.
    pub fn park_outside(&mut self, visible: std::ops::RangeInclusive<usize>) -> usize {
        let mut released = 0;
        for (i, doc) in self.docs.iter_mut().enumerate() {
            if !visible.contains(&i) {
                let bytes = doc.pages.park();
                if bytes != 0 {
                    doc.history = History::new();
                    released += bytes;
                }
            }
        }
        released
    }

    #[expect(
        clippy::disallowed_types,
        reason = "at most max_sources operands, checked before reservation"
    )]
    pub fn open(options: &Options) -> io::Result<Option<Self>> {
        if options.files > options.settings.max_sources {
            return Ok(None);
        }
        let mut docs = Vec::new();
        docs.try_reserve_exact(options.files.max(1))
            .map_err(io::Error::other)?;
        let mut failed = false;
        let mut stdin = false;
        let operands = || {
            Parser::new(std::env::args_os().skip(1)).filter_map(|a| match a {
                Arg::File(name) => Some(name),
                _ => None,
            })
        };
        // Inspect every operand before taking over. Never open a FIFO to probe it.
        if options.files == 0 && io::stdin().is_terminal() {
            return Ok(None);
        }
        for name in operands() {
            let unsafe_input = if name == "-" {
                io::stdin().is_terminal()
            } else {
                std::fs::metadata(&name).is_ok_and(|m| !m.is_file())
            };
            if unsafe_input {
                return Ok(None);
            }
        }
        let implicit = (options.files == 0).then(|| "-".into());
        for name in operands().chain(implicit) {
            let (pages, pipe) = if name == "-" {
                if stdin {
                    continue;
                }
                stdin = true;
                (
                    Pages::live()?,
                    Some(File::from(io::stdin().as_fd().try_clone_to_owned()?)),
                )
            } else {
                // The path might have changed after metadata().
                #[cfg(target_os = "macos")]
                const NONBLOCK: i32 = 4;
                #[cfg(target_os = "linux")]
                const NONBLOCK: i32 = 0x800;
                let file = match File::options()
                    .read(true)
                    .custom_flags(NONBLOCK)
                    .open(&name)
                {
                    Ok(file) if file.metadata()?.is_file() => file,
                    Ok(_) => return Ok(None),
                    Err(err) => {
                        drop(writeln!(
                            io::stderr().lock(),
                            "qat: {}: {err}",
                            name.as_encoded_bytes().escape_ascii()
                        ));
                        failed = true;
                        continue;
                    }
                };
                (Pages::parked_file(file)?, None)
            };
            docs.push(Document {
                floor: options
                    .table
                    .filter(|_| pipe.is_some())
                    .map(super::table::Floor::new),
                pages,
                pipe,
                name: name.into(),
                language: options
                    .lang
                    .or_else(|| options.json_table.then_some(&lang::JSONL)),
                history: History::new(),
            });
        }
        Ok(Some(Self {
            docs,
            failed,
            headers: options.files > 1,
        }))
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "single reusable styled line, capped at 1 MiB including SGR"
)]
#[derive(Default)]
pub(super) struct Scratch {
    bytes: Vec<u8>,
    pub pretty: bool,
    pub expansion: Option<super::expand::Expansion>,
    pub hit: Option<Hit>,
    pub cell: Option<Hit>,
    pub locate: Option<usize>,
}

impl Scratch {
    fn renderer(
        &mut self,
        at: Place,
        next: Place,
        depth: Depth,
        pretty: bool,
    ) -> io::Result<(Out<&mut Self>, bool)> {
        let region = if let Some(expansion) = &self.expansion
            && let Some(hit) = self.hit.filter(|h| h.file == at.file)
            && hit.start.max(at.byte) < hit.end.min(next.byte)
        {
            let state = expansion.entry(at.byte, hit.start)?;
            let from = usize::try_from(hit.start.saturating_sub(at.byte)).expect("one piece");
            let to = usize::try_from(hit.end.min(next.byte) - at.byte).expect("one piece");
            Some((from..to, state))
        } else {
            None
        };
        let mut out = Out::terminal(self, depth);
        if let Some((range, state)) = region {
            out.expand(range, state);
            return Ok((out, true));
        }
        if pretty {
            out.layout = Some(crate::out::Layout::default());
        }
        Ok((out, false))
    }

    fn target(
        &self,
        at: Place,
        next: Place,
        end: u64,
        bytes: &[u8],
    ) -> (Option<std::ops::Range<usize>>, bool) {
        // Locate a zero-width boundary on its wrapped row without
        // inverting a byte that the expression did not consume.
        let point = self.hit.filter(|h| {
            h.file == at.file
                && h.start == h.end
                && h.start >= at.byte
                && (h.start < next.byte || h.start == end && next.byte == end)
        });
        let selection = self.selection(at, bytes).or_else(|| {
            let h = point?;
            let last = content(bytes).len().checked_sub(1)?;
            let pos = usize::try_from(h.start - at.byte).ok()?.min(last);
            Some(pos..pos + 1)
        });
        (selection, point.is_some())
    }

    fn selection(&self, at: Place, bytes: &[u8]) -> Option<std::ops::Range<usize>> {
        // Record spans may cross line endings, which occupy no painted
        // cells. Map just the visible intersection of each source piece.
        let painted_end = at.byte + content(bytes).len() as u64;
        self.hit
            .or(self.cell)
            .filter(|hit| hit.file == at.file && hit.start.max(at.byte) < hit.end.min(painted_end))
            .map(|hit| {
                let from = hit.start.saturating_sub(at.byte);
                let to = hit.end.min(painted_end) - at.byte;
                usize::try_from(from).expect("piece offset")
                    ..usize::try_from(to).expect("piece offset")
            })
    }
}

impl Write for Scratch {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > (1 << 20) - self.bytes.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.bytes
            .try_reserve(bytes.len())
            .map_err(io::Error::other)?;
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) struct Item<'a> {
    pub line: Line<'a>,
    pub next: Place,
    pub newline: bool,
    pub selected: Option<usize>,
    pub source: Option<usize>,
    pub revealed: bool,
}

impl Document {
    pub const fn first(&self, file: usize, header: bool) -> Place {
        Place {
            file,
            byte: self.pages.start(),
            number: Some(self.pages.first_line()),
            header,
            anchor: 0,
        }
    }

    pub fn records(&self) -> bool {
        self.language
            .unwrap_or_else(|| lang::detect(Some(&self.name), b""))
            .has(lang::RECORD_LINES)
    }

    pub fn dialect(&self) -> Option<qat_table::Dialect> {
        let ext = self.name.extension()?.as_encoded_bytes();
        if ext.eq_ignore_ascii_case(b"csv") {
            Some(qat_table::Dialect::Csv)
        } else if ext.eq_ignore_ascii_case(b"tsv") {
            Some(qat_table::Dialect::Tsv)
        } else {
            None
        }
    }

    pub fn language(&mut self) -> io::Result<Option<&'static Lang>> {
        self.detect()?;
        Ok(self.language)
    }

    pub fn json(&self) -> bool {
        self.language
            .unwrap_or_else(|| lang::detect(Some(&self.name), b""))
            .name
            == lang::JSON.name
    }

    pub fn has_comments(&self) -> bool {
        let lang = self
            .language
            .unwrap_or_else(|| lang::detect(Some(&self.name), b""));
        lang.kind == lang::Kind::Markdown
            || !lang.line_comments.is_empty()
            || lang.block_comment.is_some()
    }

    fn detect(&mut self) -> io::Result<()> {
        let pending = self.pages.is_live();
        if self.pages.start() == 0
            && self.language.is_none()
            && let Some(head) = self.pages.at(0)?
            && (!pending || head.bytes.ends_with(b"\n") || head.bytes.len() >= lang::SHEBANG_LIMIT)
        {
            self.language = Some(lang::detect(Some(&self.name), head.bytes));
        }
        Ok(())
    }

    pub fn ingest(&mut self, protect: u64) -> io::Result<()> {
        let pipe = self.pipe.as_mut().ok_or(io::ErrorKind::InvalidInput)?;
        self.pages.ingest(pipe, protect)?;
        if let Some(floor) = &mut self.floor {
            floor.retain(&mut self.pages)?;
        }
        self.detect()?;
        if let Some(lang) = self.language {
            self.history.retain(&mut self.pages, lang)?;
        }
        Ok(())
    }

    pub fn recover(&mut self, target: u64, budget: &mut Budget) -> io::Result<bool> {
        self.detect()?;
        let Some(lang) = self.language else {
            return Ok(false);
        };
        self.history.recover(&mut self.pages, lang, target, budget)
    }

    fn header<'a>(
        &self,
        at: Place,
        columns: usize,
        depth: Depth,
        buf: &'a mut Scratch,
    ) -> io::Result<Item<'a>> {
        let name: &[u8] = if self.name == Path::new("-") {
            b"standard input"
        } else {
            self.name.as_os_str().as_encoded_bytes()
        };
        let mut out = Out::terminal(&mut *buf, depth);
        out.paint(crate::style::theme::NOTICE, name)?;
        out.reset()?;
        out.flush()?;
        Ok(Item {
            line: Line::new(&buf.bytes, columns, Label::Off),
            next: Place {
                header: false,
                ..at
            },
            newline: true,
            selected: None,
            source: None,
            revealed: false,
        })
    }
    pub fn item<'a>(
        &mut self,
        at: Place,
        columns: usize,
        numbers: bool,
        depth: Depth,
        buf: &'a mut Scratch,
    ) -> io::Result<Option<Item<'a>>> {
        buf.bytes.clear();
        if at.header {
            return self.header(at, columns, depth, buf).map(Some);
        }
        self.detect()?;
        let pretty = buf.pretty && self.records();
        let live = self.pages.is_live();
        let end = self.pages.end();
        let Some(piece) = self.pages.at(at.byte)? else {
            return Ok(None);
        };
        let bytes = if live && at.byte + piece.bytes.len() as u64 == end {
            settled(piece.bytes)
        } else {
            piece.bytes
        };
        if bytes.is_empty() {
            return Ok(None);
        }
        let piece_continued = piece.continued;
        let newline = bytes.ends_with(b"\n");
        let mut next = Place {
            byte: at.byte + bytes.len() as u64,
            anchor: 0,
            ..at
        };
        if newline {
            next.number = next.number.and_then(|n| n.checked_add(1));
        }
        let label = line_label(numbers, piece.continued, at.number);
        let (selection, point) = buf.target(at, next, end, bytes);
        let locate = buf.locate.take();
        let (mut out, expanded) = buf.renderer(at, next, depth, pretty)?;
        if let Some(offset) = locate {
            out.locate(bytes, offset);
        } else if let Some(range) = &selection {
            out.track(bytes, range.clone());
        }
        let width = content_width(columns, label);
        let lang = self.language.unwrap_or(&lang::PLAIN);
        if !piece.continued && (newline || (!live && next.byte == end)) {
            if !self.history.line(lang, at.byte, bytes, width, &mut out)? {
                out.paint(Style::PLAIN, content(bytes))?;
            }
        } else if !self.history.render(
            &mut self.pages,
            lang,
            at.byte..next.byte,
            width,
            &mut out,
        )? {
            let raw = self.literal(at.byte, next.byte)?;
            if piece_continued && !expanded {
                out.layout = None;
            }
            out.clip(0, raw.len());
            out.paint(Style::PLAIN, raw)?;
        }
        out.reset()?;
        out.flush()?;
        let source = out.source_offset();
        let mut mapped = out.mapped().filter(|range| !range.is_empty());
        if expanded && let Some(state) = out.layout {
            buf.expansion
                .as_mut()
                .expect("expanded selection")
                .remember(next.byte, state);
        }
        let revealed = !expanded && locate.is_none() && mapped.is_none() && selection.is_some();
        if revealed && let Some(range) = selection {
            // Markdown may hide the bytes or replace them with generated
            // glyphs. Only expose the matching piece, retaining lexer state.
            buf.bytes.clear();
            let raw = self.literal(at.byte, next.byte)?;
            let mut literal = Out::terminal(&mut *buf, depth);
            literal.track(raw, range);
            literal.paint(Style::PLAIN, raw)?;
            literal.flush()?;
            mapped = literal.mapped();
        }
        let mut row = Line::new(&buf.bytes, columns, label);
        if pretty || expanded {
            row = row.with_breaks();
        }
        // Scrolling an expanded value is independent of the selection.
        let selected = if expanded && buf.cell.is_none() {
            None
        } else {
            mapped.as_ref().map(|r| r.start)
        };
        if !point && let Some(range) = mapped {
            row.select(range);
        }
        Ok(Some(Item {
            line: row,
            next,
            newline,
            selected,
            source,
            revealed,
        }))
    }

    fn literal(&mut self, start: u64, end: u64) -> io::Result<&[u8]> {
        let len = usize::try_from(end - start).expect("piece size");
        let bytes = self
            .pages
            .at(start)?
            .ok_or(io::ErrorKind::UnexpectedEof)?
            .bytes;
        Ok(content(&bytes[..len]))
    }
}

fn line_label(numbers: bool, continued: bool, number: Option<u64>) -> Label {
    if !numbers {
        Label::Off
    } else if continued {
        Label::Continuation(number.unwrap_or(1))
    } else {
        number.map_or(Label::Unknown, Label::Number)
    }
}

/// A trailing CR and at most three bytes of an unfinished scalar remain
/// provisional until the next read. Malformed interior bytes stay visible.
fn settled(bytes: &[u8]) -> &[u8] {
    if let Some(before) = bytes.strip_suffix(b"\r") {
        return before;
    }
    let tail = bytes.len().saturating_sub(3);
    for i in (tail..bytes.len()).rev() {
        match bytes[i] {
            0x80..=0xbf => {}
            0xc2..=0xf4
                if std::str::from_utf8(&bytes[i..]).is_err_and(|e| e.error_len().is_none()) =>
            {
                return &bytes[..i];
            }
            _ => break,
        }
    }
    bytes
}

#[cfg(test)]
impl Inputs {
    pub(super) fn fixture(paths: &[&str]) -> io::Result<Self> {
        let mut docs = Vec::new();
        for path in paths {
            docs.push(Document {
                pages: Pages::parked_file(File::open(path)?)?,
                pipe: None,
                floor: None,
                name: PathBuf::from(path),
                language: Some(&lang::PLAIN),
                history: History::new(),
            });
        }
        Ok(Self {
            docs,
            failed: false,
            headers: paths.len() > 1,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_visible_files_keep_read_buffers() -> io::Result<()> {
        let mut inputs = Inputs::fixture(&[file!(); 4])?;
        assert_eq!(inputs.park_outside(1..=2), 0);
        for doc in &mut inputs.docs {
            assert!(doc.pages.window(0)?.starts_with(b"//!"));
        }
        assert_eq!(inputs.park_outside(1..=2), 2 * 65536);
        assert_eq!(inputs.park_outside(1..=2), 0);
        for (i, doc) in inputs.docs.iter_mut().enumerate() {
            assert_eq!(doc.pages.resident_head() > 0, (1..=2).contains(&i));
            assert!(doc.pages.window(0)?.starts_with(b"//!"));
        }
        Ok(())
    }

    #[test]
    fn keep_only_incomplete_suffixes() {
        let text = "é一🙂";
        for (i, letter) in text.char_indices() {
            for split in 1..letter.len_utf8() {
                assert_eq!(
                    settled(&text.as_bytes()[..i + split]),
                    &text.as_bytes()[..i]
                );
            }
        }
        assert_eq!(settled(b"a\xff\r"), b"a\xff");
        assert_eq!(settled(b"a\xc3x"), b"a\xc3x");
        assert_eq!(settled(text.as_bytes()), text.as_bytes());
    }
}
