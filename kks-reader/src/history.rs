//! Saved messages beside the current reading. The host offers every input
//! here first, and whatever the panel has no use for goes on to the reader.
//! Nothing here can reach playback.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use kks_reader::clock::VirtualClock;
use kks_reader::document::{Document, Markdown};
use kks_reader::messages::{self, Entry};
use kks_reader::reader::{Command, Reader, Side, View};
use kks_reader::render;
use qat_terminal::input::{Button, Input, Mouse, MouseKind};
use qat_view::rows::{Label, Line, RowSink};

/// Cells kept at the left edge while the panel is away, and how far from
/// the edge a press still counts. The rest of that is the blank gutter.
const STRIP: usize = 1;
const EDGE: usize = 3;
/// Terminals this wide show the panel beside the reading. Narrower ones
/// show one at a time.
const WIDE: usize = 100;
/// The index, and the most a message takes. Both end in a two-cell divider.
const INDEX: usize = 42;
const PAGE: usize = 82;

pub enum Turn {
    /// Not for the panel.
    Pass,
    Stay,
    /// Answer this message.
    Reply(PathBuf),
}

#[derive(Default)]
pub struct History {
    /// Body rows and terminal columns.
    rows: usize,
    cols: usize,
    /// The file being read aloud, and its place in the index.
    reading: Option<PathBuf>,
    now: Option<usize>,
    items: Vec<Entry>,
    index: usize,
    /// An open message keeps its own place, like the main reading.
    message: Option<(PathBuf, Reader)>,
    open: bool,
    /// Keys go to the panel. Otherwise they go to the reading.
    focus: bool,
}

/// Painted rows in memory.
#[derive(Default)]
struct Rows(Vec<Vec<u8>>);

impl RowSink for Rows {
    fn writer(&mut self, index: usize) -> io::Result<impl Write + '_> {
        if self.0.len() <= index {
            self.0.resize(index + 1, Vec::new());
        }
        Ok(&mut self.0[index])
    }
}

/// Display width of a styled row.
fn cells(row: &[u8]) -> usize {
    Line::new(row, 1 << 20, Label::Off)
        .append_stream(&mut io::sink(), None, usize::MAX)
        .ok()
        .flatten()
        .map_or(0, |(_, column)| column)
}

/// `MM-DD HH:MM` from a daily snapshot's path. Other copies carry no time.
fn stamp(path: &Path) -> String {
    let daily = || {
        let day = path.parent()?.parent()?.file_name()?.to_str()?;
        let time = path.file_stem()?.to_str()?;
        if day.len() != 10 || time.len() != 8 {
            return None;
        }
        Some(format!(
            "{} {}",
            day.get(5..)?,
            time.get(..5)?.replace('-', ":")
        ))
    };
    daily().unwrap_or_else(|| "saved copy ".into())
}

impl History {
    pub fn new(doc: &Document) -> Self {
        Self {
            reading: doc
                .origin
                .strip_prefix("file ")
                .and_then(|path| Path::new(path).canonicalize().ok()),
            ..Self::default()
        }
    }

    pub fn resize(&mut self, rows: usize, cols: usize) {
        self.rows = render::body_rows(rows);
        self.cols = cols;
        self.fit();
    }

    fn fit(&mut self) {
        let (rows, cols) = (self.rows, self.room());
        if let Some((_, message)) = &mut self.message {
            message.rows = rows;
            message.cols = cols;
        }
    }

    const fn usable(&self) -> bool {
        self.rows >= 5 && self.cols >= 24
    }

    const fn wide(&self) -> bool {
        self.cols >= WIDE
    }

    const fn shown(&self) -> bool {
        self.usable() && self.open && (self.focus || self.wide())
    }

    /// Columns of the panel once shown, divider included.
    fn panel(&self) -> usize {
        match &self.message {
            _ if !self.wide() => self.cols,
            None => INDEX,
            Some(_) => (self.cols / 2).min(PAGE),
        }
    }

    /// Columns of text in it.
    fn room(&self) -> usize {
        self.panel() - if self.wide() { 2 } else { 0 }
    }

    fn width(&self) -> usize {
        if !self.usable() {
            0
        } else if self.shown() {
            self.panel()
        } else {
            STRIP
        }
    }

    /// First entry on screen. The selected one stays in view.
    fn head(&self) -> usize {
        let height = self.rows - 2;
        self.index
            .saturating_sub(height / 2)
            .min(self.items.len().saturating_sub(height))
    }

    const fn keys(&self) -> &'static str {
        if self.message.is_some() {
            "o reply · q back"
        } else if self.items.is_empty() {
            "q close"
        } else {
            "Enter read · o reply · q close"
        }
    }

    /// Show the panel with a fresh index. The first visit selects the
    /// message before the one being read, later visits the same one again.
    fn enter(&mut self) -> io::Result<Turn> {
        if !self.usable() {
            return Err(io::Error::other("needs at least 24 columns and 7 rows"));
        }
        let items = messages::entries()?;
        let find = |path: &Path| items.iter().position(|e| e.path == path);
        let kept = self.items.get(self.index).and_then(|e| find(&e.path));
        self.now = self.reading.as_deref().and_then(|reading| {
            items.iter().position(|e| {
                e.path.file_name() == reading.file_name()
                    && e.path.canonicalize().is_ok_and(|path| path == reading)
            })
        });
        self.index = kept
            .or_else(|| self.now.map(|at| at + 1))
            .unwrap_or(0)
            .min(items.len().saturating_sub(1));
        self.items = items;
        self.open = true;
        self.focus = true;
        Ok(Turn::Stay)
    }

    fn close(&mut self) {
        self.open = false;
        self.focus = false;
    }

    fn back(&mut self) {
        if self.message.take().is_none() {
            self.close();
        }
    }

    fn read(&mut self) -> io::Result<()> {
        if let Some(item) = self.items.get(self.index) {
            let path = item.path.clone();
            let bytes = messages::read(&path)?;
            let doc = Document::new(&path.to_string_lossy(), bytes, &Markdown);
            let mut message = Reader::new(doc, Box::<VirtualClock>::default(), 0, 0);
            message.view = View::Original;
            self.message = Some((path, message));
            self.fit();
        }
        Ok(())
    }

    fn reply(&self) -> Turn {
        let path = match &self.message {
            Some((path, _)) => Some(path),
            None => self.items.get(self.index).map(|item| &item.path),
        };
        path.map_or(Turn::Stay, |path| Turn::Reply(path.clone()))
    }

    /// Take one input, with the reader's own meaning for it if it has one.
    ///
    /// # Errors
    /// The saved messages could not be read. The panel stays as it was.
    pub fn input(&mut self, input: Input, command: Option<Command>) -> io::Result<Turn> {
        if let Input::Mouse(Mouse {
            kind: MouseKind::Press,
            button,
            col,
            row,
            ..
        }) = input
        {
            return self.press(button, usize::from(row), usize::from(col), command);
        }
        let held = self.shown() && self.focus;
        match input {
            Input::Byte(b'\t') if held => self.focus = false,
            Input::Byte(b'\t') => return self.enter(),
            _ if !held => return Ok(Turn::Pass),
            Input::Byte(b'\r' | b'\n') if self.message.is_none() => self.read()?,
            Input::Byte(b'o') => return Ok(self.reply()),
            // Help is painted over the reading. Uncover it.
            Input::Byte(b'?') => {
                self.focus = self.wide();
                return Ok(Turn::Pass);
            }
            _ => return Ok(self.step(command)),
        }
        Ok(Turn::Stay)
    }

    fn press(
        &mut self,
        button: Button,
        row: usize,
        col: usize,
        command: Option<Command>,
    ) -> io::Result<Turn> {
        let left = button == Button::Left;
        if !self.usable() || row == 0 || row > self.rows {
            return Ok(Turn::Pass);
        }
        if !self.shown() {
            return if left && col <= EDGE {
                self.enter()
            } else {
                Ok(Turn::Pass)
            };
        }
        let width = self.width();
        if col > width {
            // The pointer chooses: this one is for the reading.
            self.focus &= !left;
            return Ok(Turn::Pass);
        }
        if !left {
            return Ok(self.step(command));
        }
        if self.wide() && col + 1 >= width {
            self.close();
            return Ok(Turn::Stay);
        }
        self.focus = true;
        if row == 1 {
            self.back();
        } else if row == self.rows {
            let mut from = 1;
            for key in self.keys().split(" · ") {
                let to = from + key.chars().count();
                if (from..to).contains(&col) {
                    match key.as_bytes()[0] {
                        b'o' => return Ok(self.reply()),
                        b'q' => self.back(),
                        _ => self.read()?,
                    }
                    break;
                }
                from = to + 3;
            }
        } else if self.message.is_none() {
            let at = self.head() + row - 2;
            if at < self.items.len() {
                self.index = at;
                self.read()?;
            }
        }
        Ok(Turn::Stay)
    }

    /// Movement and `q` mean the same here as in the reader. Everything
    /// else is about playback and passes through.
    fn step(&mut self, command: Option<Command>) -> Turn {
        let Some(command) = command else {
            return Turn::Pass;
        };
        let last = self.items.len().saturating_sub(1);
        let page = self.rows - 3;
        let to = match command {
            Command::Quit => {
                self.back();
                return Turn::Stay;
            }
            Command::LineUp | Command::WheelUp => self.index.saturating_sub(1),
            Command::LineDown | Command::WheelDown => self.index + 1,
            Command::PageUp => self.index.saturating_sub(page),
            Command::PageDown => self.index + page,
            Command::Top => 0,
            Command::Bottom => last,
            _ => return Turn::Pass,
        };
        if let Some((_, message)) = &mut self.message {
            message.apply(command);
        } else {
            self.index = to.min(last);
        }
        Turn::Stay
    }

    /// The columns this panel takes now, painted.
    ///
    /// # Errors
    /// Propagates paint failures.
    pub fn side(&self) -> io::Result<Side> {
        let cols = self.width();
        if cols == 0 {
            return Ok(Side::default());
        }
        if !self.shown() {
            let mut rows = vec![vec![b' '; STRIP]; self.rows];
            rows[self.rows / 2] = "\x1b[0;2m›\x1b[0m".into();
            return Ok(Side { cols, rows });
        }
        let room = self.room();
        let height = self.rows - 2;
        let mut view = Rows::default();
        let title = if let Some((path, message)) = &self.message {
            render::frame_rows(message, &mut view)?;
            format!("‹ {}", stamp(path))
        } else {
            let from = self.head();
            for (i, item) in self.items.iter().enumerate().skip(from).take(height) {
                let now = if self.now == Some(i) { '▶' } else { ' ' };
                let text = format!("{now} {}  {}", stamp(&item.path), item.label);
                let mut line = Line::plain(text.as_bytes(), room, Label::Off);
                if i == self.index {
                    line.select(0..text.len());
                }
                line.paint_rows(&mut view, 0, i - from, 1)?;
            }
            format!("‹ Saved messages · {}", self.items.len())
        };
        // A message also paints its own info row and bar. Drop them.
        view.0.resize(height, Vec::new());
        let label = |style: &str, text: &str| {
            let text: String = text.chars().take(room).collect();
            format!("\x1b[0;{style}m{text}\x1b[0m").into_bytes()
        };
        let mut rows = Vec::with_capacity(self.rows);
        rows.push(label(if self.focus { "1" } else { "2" }, &title));
        rows.append(&mut view.0);
        rows.push(label("2", self.keys()));
        for row in &mut rows {
            let used = cells(row);
            row.resize(row.len() + room.saturating_sub(used), b' ');
            if self.wide() {
                row.extend_from_slice(" \x1b[0;2m│\x1b[0m".as_bytes());
            }
        }
        Ok(Side { cols, rows })
    }
}
