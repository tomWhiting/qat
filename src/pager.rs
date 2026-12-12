//! Interactive presentation over retained source positions. Only the
//! foreground owner talks to the command terminal.

mod document;
mod interaction;
mod search;
mod syntax;

use std::io::{self, Write};

use qat_terminal::Size;

use crate::Options;
use crate::args::When;
use crate::style::Depth;
use document::{Inputs, Scratch};
use syntax::Budget;

#[derive(Clone, Copy)]
struct Place {
    file: usize,
    header: bool,
    byte: u64,
    number: Option<u64>,
    /// Byte in the styled line at the beginning of the selected wrap row.
    anchor: usize,
}

struct Pager {
    inputs: Inputs,
    top: Place,
    size: Size,
    numbers: bool,
    search: search::Search,
    end_origin: Option<Place>,
    depth: Depth,
    scratch: Scratch,
    column: Option<usize>,
}

pub fn run(options: &Options, depth: Depth) -> io::Result<Option<bool>> {
    if std::env::var_os("TERM").is_none_or(|v| v.is_empty() || v == "dumb") {
        return Ok(None);
    }
    let Some(terminal) = qat_terminal::probe()? else {
        return Ok(None);
    };
    let Some(inputs) = Inputs::open(options)? else {
        return Ok(None);
    };
    let Some(first) = inputs.docs.first() else {
        return Ok(Some(inputs.failed));
    };
    let mut pager = Pager {
        top: first.first(0, inputs.headers),
        inputs,
        size: terminal.size(),
        numbers: options.number,
        end_origin: None,
        search: search::Search::new(options.settings.keys, options.settings.max_query_bytes),
        depth,
        scratch: Scratch::default(),
        column: None,
    };
    if options.settings.paging == When::Auto {
        let live = pager.inputs.docs.iter().any(|d| d.pages.is_live());
        if (live || pager.fits()?) && pager.publish(live)? {
            return Ok(Some(pager.inputs.failed));
        }
    }
    // SAFETY: the CLI remains single threaded throughout. No output lock
    // crosses renderer creation. The child terminates with _exit.
    let handled = unsafe { terminal.run(|control| pager.interact(control)) }?;
    if handled.is_none() {
        pager.publish(false)?;
    }
    Ok(Some(handled.unwrap_or(pager.inputs.failed)))
}

impl Pager {
    const fn height(&self) -> usize {
        self.size.rows.saturating_sub(1)
    }

    /// Advance over completed operands, but never past a waiting producer.
    fn available(&self, mut at: Place) -> Option<Place> {
        loop {
            let source = self.inputs.docs.get(at.file)?;
            if at.header || at.byte < source.pages.end() || source.pages.is_live() {
                return Some(at);
            }
            let file = at.file + 1;
            at = self.inputs.docs.get(file)?.first(file, self.inputs.headers);
        }
    }

    fn fits(&mut self) -> io::Result<bool> {
        let mut cursor = self.top;
        let mut remaining = self.height();
        let mut budget = 64 * 1024_u64;
        while let Some(pos) = self.available(cursor) {
            if remaining == 0 || budget == 0 {
                return Ok(false);
            }
            let Some(item) = self.inputs.docs[pos.file].item(
                pos,
                self.size.cols,
                self.numbers,
                self.depth,
                &mut self.scratch,
            )?
            else {
                break;
            };
            let rows = item.line.count_up_to(remaining + 1);
            if rows > remaining {
                return Ok(false);
            }
            remaining -= rows;
            budget = budget.saturating_sub(item.next.byte - pos.byte);
            cursor = item.next;
        }
        Ok(true)
    }

    /// Publish each completed span once. A refusal to enter the alternate
    /// screen resumes from the first unseen byte.
    fn publish(&mut self, promote: bool) -> io::Result<bool> {
        let mut output = io::stdout().lock();
        let mut remaining = self.height();
        while let Some(at) = self.available(self.top) {
            self.top = at;
            let doc = &mut self.inputs.docs[at.file];
            let Some(item) = doc.item(
                at,
                self.size.cols,
                self.numbers,
                self.depth,
                &mut self.scratch,
            )?
            else {
                if !doc.pages.is_live() {
                    break;
                }
                output.flush()?;
                doc.ingest(at.byte)?;
                continue;
            };
            if promote && at.byte >= 256 * 1024 {
                output.flush()?;
                return Ok(false);
            }
            let budget = if promote { remaining } else { usize::MAX };
            let Some((rows, column)) = item.line.append_stream(&mut output, self.column, budget)?
            else {
                output.flush()?;
                return Ok(false);
            };
            remaining = remaining.saturating_sub(rows);
            let split_line = self.column.is_some() && item.newline;
            self.column = Some(column);
            if item.newline
                || (at.file + 1 < self.inputs.docs.len()
                    && item.next.byte == self.inputs.docs[at.file].pages.end()
                    && !self.inputs.docs[at.file].pages.is_live())
            {
                output.write_all(b"\n")?;
                self.column = None;
            }
            self.top = item.next;
            if split_line {
                // A stalled line was shown literally. Replay it once when
                // settled so it can supply context for the following line.
                let source = &mut self.inputs.docs[at.file];
                let byte = source.pages.previous(self.top.byte)?;
                if byte < at.byte {
                    source.item(
                        Place { byte, ..at },
                        self.size.cols,
                        self.numbers,
                        self.depth,
                        &mut self.scratch,
                    )?;
                }
            }
        }
        output.flush()?;
        Ok(true)
    }

    fn down(&mut self, mut steps: usize) -> io::Result<()> {
        while steps > 0 {
            let pos = self.top;
            let Some(item) = self.inputs.docs[pos.file].item(
                pos,
                self.size.cols,
                self.numbers,
                self.depth,
                &mut self.scratch,
            )?
            else {
                break;
            };
            let row = item.line.row(pos.anchor);
            let available = item.line.count_up_to(row + steps + 1) - row;
            if steps < available {
                self.top.anchor = item.line.offset(row + steps);
                break;
            }
            let last = item.line.offset(row + available - 1);
            let next = item.next;
            let Some(next) = self.available(next) else {
                self.top.anchor = last;
                break;
            };
            self.top = next;
            steps -= available;
        }
        Ok(())
    }

    /// Return the remaining rows when recovering wrap context needs
    /// another batch. Never measure a Markdown row with guessed state.
    fn up(&mut self, mut steps: usize, from_end: bool) -> io::Result<usize> {
        let mut budget = Budget::new();
        while steps > 0 {
            let pos = self.top;
            let doc = &mut self.inputs.docs[pos.file];
            if !from_end && pos.anchor > 0 && !pos.header && doc.recover(pos.byte, &mut budget)? {
                return Ok(steps);
            }
            if pos.anchor > 0
                && let Some(item) = doc.item(
                    pos,
                    self.size.cols,
                    self.numbers,
                    self.depth,
                    &mut self.scratch,
                )?
            {
                let row = item.line.row(pos.anchor);
                let count = row.min(steps);
                steps -= count;
                self.top.anchor = item.line.offset(row - count);
                if steps == 0 {
                    break;
                }
            }
            if pos.byte > doc.pages.start() {
                let previous = doc.pages.previous(pos.byte)?;
                let mut number = pos.number;
                if doc
                    .pages
                    .at(previous)?
                    .is_some_and(|p| p.bytes.ends_with(b"\n"))
                {
                    number = number.and_then(|n| n.checked_sub(1));
                }
                self.top = Place {
                    byte: previous,
                    number,
                    anchor: usize::MAX,
                    ..pos
                };
                steps -= 1;
            } else if !pos.header && self.inputs.headers {
                self.top = doc.first(pos.file, true);
                steps -= 1;
            } else if pos.file > 0 {
                self.top = self.end(pos.file - 1);
            } else {
                break;
            }
        }
        Ok(0)
    }

    fn end(&self, file: usize) -> Place {
        Place {
            file,
            byte: self.inputs.docs[file].pages.end(),
            header: false,
            number: None,
            anchor: 0,
        }
    }

    fn draw(&mut self, output: &mut impl Write, recovering: bool) -> io::Result<()> {
        for doc in &self.inputs.docs {
            doc.pages.verify()?;
        }
        let mut cursor = self.top;
        let mut painted = 0;
        let mut revealed = false;
        while painted < self.height() {
            let Some(pos) = self.available(cursor) else {
                break;
            };
            let remaining = self.height() - painted;
            let Some(item) = self.inputs.docs[pos.file].item(
                pos,
                self.size.cols,
                self.numbers,
                self.depth,
                &mut self.scratch,
            )?
            else {
                break;
            };
            revealed |= item.revealed;
            let anchor = if painted == 0 {
                item.selected.unwrap_or(pos.anchor)
            } else {
                pos.anchor
            };
            let row = item.line.row(anchor);
            if painted == 0 && (pos.anchor == usize::MAX || item.selected.is_some()) {
                self.top.anchor = item.line.offset(row);
            }
            painted += item.line.paint(output, row, painted + 1, remaining)?;
            cursor = item.next;
        }
        write!(output, "\x1b[{};1H", self.size.rows)?;
        if let Some(direction) = self.search.editing() {
            return self.search.draw_prompt(direction, self.size.cols, output);
        }
        self.status(output, revealed, recovering)
    }

    fn status(&self, output: &mut impl Write, revealed: bool, recovering: bool) -> io::Result<()> {
        let doc = &self.inputs.docs[self.top.file];
        let state = if self.search.paused(&self.inputs.docs, self.top).is_some()
            || doc.pages.paused(self.top.byte)
        {
            "paused: Space to advance"
        } else if doc.pages.is_live() {
            "live"
        } else if doc.pipe.is_some() {
            "EOF"
        } else {
            "file"
        };
        let keys = self.search.keys;
        let mut buffer = [0; 256];
        let mut label = &mut buffer[..];
        write!(label, "q quit  {} numbers  ", char::from(keys.toggle))?;
        if self.search.message.is_empty() {
            write!(label, "{} find  ", char::from(keys.forward))?;
        } else {
            write!(label, "{}", self.search.message)?;
            if let Some(key) = self.search.wrap_key() {
                write!(label, "  {} wrap", char::from(key))?;
            } else if let Some(hit) = self.scratch.hit {
                write!(
                    label,
                    "  {}{} prev/next  byte {}",
                    char::from(keys.previous),
                    char::from(keys.next),
                    hit.start
                )?;
            }
            if revealed {
                label.write_all(b"  raw source")?;
            }
            label.write_all(b"  ")?;
        }
        if recovering {
            label.write_all(b"styling  ")?;
        }
        write!(label, "{state}  {}..{}", doc.pages.start(), doc.pages.end())?;
        if let Some(number) = self.top.number {
            write!(label, "  line {number}")?;
        }
        let len = 256 - label.len();
        output.write_all(&buffer[..len.min(self.size.cols)])
    }

    /// Bound replay per poll so a distant jump can be cancelled.
    fn resolve(
        &mut self,
        mut cursor: Place,
        target: Option<u64>,
    ) -> io::Result<Option<(Place, Option<u64>)>> {
        let initial = cursor.byte;
        for _ in 0..256 {
            if target.is_some_and(|n| cursor.number >= Some(n))
                || (target.is_none() && cursor.byte >= self.top.byte)
            {
                if target.is_some() {
                    self.top = cursor;
                } else {
                    self.top.number = cursor.number;
                }
                return Ok(None);
            }
            let doc = &mut self.inputs.docs[cursor.file];
            if cursor.byte < doc.pages.start() {
                return Ok(None);
            }
            if target.is_some() {
                // A numbered jump needs syntax at its destination. Collect
                // restart states during the same forward walk. Resolving
                // just the gutter for a visible row needs only delimiters.
                let Some(item) = doc.item(
                    cursor,
                    self.size.cols,
                    self.numbers,
                    self.depth,
                    &mut self.scratch,
                )?
                else {
                    return Ok(None);
                };
                if item.next.byte == doc.pages.end() {
                    self.top = cursor;
                    return Ok(None);
                }
                cursor = item.next;
            } else {
                let Some(piece) = doc.pages.at(cursor.byte)? else {
                    return Ok(None);
                };
                cursor.byte += piece.bytes.len() as u64;
                if piece.bytes.ends_with(b"\n") {
                    cursor.number = cursor.number.and_then(|n| n.checked_add(1));
                }
            }
            if cursor.byte - initial >= 65536 {
                break;
            }
        }
        Ok(Some((cursor, target)))
    }
}
