use std::io;
use std::ops::Range;
use std::path::Path;

use qat_terminal::Size;
use qat_terminal::input::{Button, Input, Key, MouseKind};
use qat_view::rows::{Label, Line, RowSink};
use qat_view::viewport::Viewport;

use super::{Entry, Message, copy, entries, snapshot};

pub enum Action {
    Stay,
    Back,
    Record,
    Copied,
}

#[derive(Default)]
pub struct Browser {
    items: Vec<Entry>,
    index: usize,
    oldest: bool,
    pub message: Option<Message>,
    preview: Option<String>,
    top: usize,
    drag: Option<Range<usize>>,
}

fn line(bytes: &[u8], size: Size) -> Line<'_> {
    Line::plain(bytes, size.cols, Label::Off).with_breaks()
}

impl Browser {
    pub fn new(file: Option<&Path>) -> io::Result<Self> {
        let mut browser = Self { items: entries()?, ..Self::default() };
        if let Some(file) = file {
            browser.open(file)?;
        }
        Ok(browser)
    }

    fn open(&mut self, file: &Path) -> io::Result<()> {
        let message = Message::open(file)?;
        self.index = self.items.iter().position(|e| e.path == file).unwrap_or(0);
        self.message = Some(message);
        self.top = 0;
        self.drag = None;
        Ok(())
    }

    fn head(&self, height: usize) -> usize {
        self.index.saturating_sub(height / 2).min(self.items.len().saturating_sub(height))
    }

    pub fn key(&mut self, input: Input, size: Size) -> io::Result<Action> {
        let height = size.rows - 3;
        let c = match input {
            Input::Byte(c) => c,
            Input::Key(Key::Escape, _) => b'q',
            Input::Key(Key::Down, _) => b'j',
            Input::Key(Key::Up, _) => b'k',
            Input::Key(Key::PageUp, _) => b'K',
            Input::Key(Key::PageDown, _) => b'J',
            Input::Mouse(m) if m.button == Button::WheelDown => b'j',
            Input::Mouse(m) if m.button == Button::WheelUp => b'k',
            Input::Mouse(m) if m.button == Button::Left => {
                let row = usize::from(m.row);
                if !(2..size.rows - 1).contains(&row) || self.preview.is_some() {
                    return Ok(Action::Stay);
                }
                let y = row - 2;
                if let Some(message) = &mut self.message {
                    let layout = line(&message.doc.bytes, size);
                    let row = layout.row(self.top) + y;
                    if m.kind == MouseKind::Press {
                        self.drag = None;
                    }
                    if let Some(hit) = layout.hit(row, usize::from(m.col).saturating_sub(1)) {
                        if m.kind == MouseKind::Press {
                            self.drag = Some(hit.clone());
                            message.selected = message.doc.blocks.iter()
                                .find(|b| b.span.contains(&hit.start))
                                .map_or(hit, |b| b.span.clone());
                        } else if let Some(origin) = &self.drag && hit != *origin {
                            message.selected = origin.start.min(hit.start)..origin.end.max(hit.end);
                        }
                    }
                    if m.kind == MouseKind::Release {
                        self.drag = None;
                    }
                } else if m.kind == MouseKind::Press
                    && let Some(item) = self.items.get(self.head(height) + y) {
                    self.open(&item.path.clone())?;
                }
                return Ok(Action::Stay);
            }
            _ => return Ok(Action::Stay),
        };
        let by = match c {
            b'j' => 1,
            b'k' => -1,
            b'J' => height as i64,
            b'K' => -(height as i64),
            b'g' => i64::MIN,
            b'G' => i64::MAX,
            _ => 0,
        };
        if c == b'q' {
            if self.preview.take().is_some() {
                self.top = self.message.as_ref().map_or(0, |m| m.selected.start);
            } else if self.message.take().is_none() {
                return Ok(Action::Back);
            }
        } else if let Some(message) = &mut self.message {
            if by != 0 {
                let bytes = self.preview.as_deref().map_or(&message.doc.bytes[..], str::as_bytes);
                let layout = line(bytes, size);
                let view = Viewport { starts: &[0], total: layout.count(), height };
                let to = view.scroll(layout.row(self.top), by).min(view.bottom());
                self.top = layout.offset(to);
            } else if let Some(text) = &self.preview {
                if c == b'y' {
                    copy(text)?;
                    return Ok(Action::Copied);
                }
                if c == b'v' {
                    self.preview = None;
                    self.top = message.selected.start;
                }
            } else {
                match c {
                    b'n' | b'N' => {
                        let blocks = &message.doc.blocks;
                        let at = blocks.partition_point(|b| b.span.start <= message.selected.start);
                        let i = if c == b'n' { at.min(blocks.len() - 1) } else { at.saturating_sub(2) };
                        message.selected = blocks[i].span.clone();
                        self.top = message.selected.start;
                    }
                    b'm' => {
                        let layout = line(&message.doc.bytes, size);
                        let from = layout.row(self.top);
                        if layout.row(message.selected.start) >= from + height
                            || layout.row(message.selected.end.saturating_sub(1)) < from {
                            self.top = message.selected.start;
                            return Err(io::Error::other("Selection restored · m dictate"));
                        }
                        message.passage(&message.link)?;
                        return Ok(Action::Record);
                    }
                    b'v' => {
                        self.preview = Some(message.draft()?);
                        self.top = 0;
                    }
                    _ => {}
                }
            }
        } else if by != 0 {
            let view = Viewport { starts: &[0], total: self.items.len(), height: 1 };
            self.index = view.scroll(self.index, by);
        } else {
            match c {
                b'\r' | b'\n' => {
                    if let Some(item) = self.items.get(self.index) {
                        self.open(&item.path.clone())?;
                    }
                }
                b'p' => {
                    let path = snapshot()?;
                    self.items = entries()?;
                    if self.oldest { self.items.reverse(); }
                    self.open(&path)?;
                }
                b's' => {
                    self.oldest = !self.oldest;
                    self.items.reverse();
                    self.index = self.items.len().saturating_sub(self.index + 1);
                }
                _ => {}
            }
        }
        Ok(Action::Stay)
    }

    pub fn paint(&self, out: &mut impl RowSink, size: Size, note: &str, backend: &str) -> io::Result<()> {
        let height = size.rows - 3;
        let header: String;
        let hint: String;
        let footer;
        if let Some(message) = &self.message {
            let (bytes, selected) = if let Some(text) = &self.preview {
                header = "Reply draft".into();
                hint = "y copy draft · q back".into();
                footer = "j k scroll";
                (text.as_bytes(), 0..0)
            } else {
                header = message.link.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                hint = format!("{backend} · m dictate · drag or n/N");
                footer = "v review replies · q back";
                (&message.doc.bytes[..], message.selected.clone())
            };
            Line::plain(header.as_bytes(), size.cols, Label::Off).paint_rows(out, 0, 0, 1)?;
            let mut layout = line(bytes, size);
            layout.select(selected);
            layout.paint_rows(out, layout.row(self.top), 1, height)?;
        } else {
            let order = if self.oldest { "oldest" } else { "newest" };
            header = format!("Messages · {} · {order}", self.items.len());
            hint = self.items.get(self.index).map_or_else(|| "p add clipboard".to_string(),
                |item| item.path.components().rev().take(3).collect::<Vec<_>>().iter()
                    .rev().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"));
            footer = "p add · s sort · Enter open · q back";
            Line::plain(header.as_bytes(), size.cols, Label::Off).paint_rows(out, 0, 0, 1)?;
            let head = self.head(height);
            for (i, entry) in self.items.iter().skip(head).take(height).enumerate() {
                let mut row = Line::plain(entry.label.as_bytes(), size.cols, Label::Off);
                if head + i == self.index { row.select(0..entry.label.len()); }
                row.paint_rows(out, 0, i + 1, 1)?;
            }
        }
        let status = if note.is_empty() { &hint } else { note };
        Line::plain(status.as_bytes(), size.cols, Label::Off).paint_rows(out, 0, size.rows - 2, 1)?;
        Line::plain(footer.as_bytes(), size.cols, Label::Off).paint_rows(out, 0, size.rows - 1, 1)?;
        Ok(())
    }
}
