//! A terminal owns a frame, conversations own none. A second viewport
//! connects independently so it can follow even the same slot elsewhere.
use super::*;

struct Offset<'a, R>(&'a mut R, usize);
impl<R: RowSink> RowSink for Offset<'_, R> {
    fn writer(&mut self, i: usize) -> io::Result<impl Write + '_> {
        self.0.writer(self.1 + i)
    }
}
#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "two reusable visible column buffers, each no more than 512 rows"
)]
struct Column(Vec<Vec<u8>>);
impl RowSink for &mut Column {
    fn writer(&mut self, i: usize) -> io::Result<impl Write + '_> {
        Ok(&mut self.0[i])
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Layout {
    One,
    Columns,
    Rows,
}
#[expect(
    clippy::disallowed_types,
    reason = "a single view and an optional second connection per terminal"
)]
struct Panes {
    views: Vec<View>,
    focus: usize,
    layout: Layout,
    columns: [Column; 2],
    discard: bool,
    mouse: bool,
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "visible rows reused for two columns on terminals up to 512 rows tall"
)]
impl Panes {
    fn layout(&self, size: Size) -> Layout {
        match self.layout {
            Layout::Columns if size.cols >= 41 && size.rows <= 512 => Layout::Columns,
            Layout::Columns | Layout::Rows if size.rows >= 12 => Layout::Rows,
            _ => Layout::One,
        }
    }
    fn paint(
        &mut self,
        screen: &mut CachedScreen<49152>,
        size: Size,
        out: &mut impl Write,
    ) -> io::Result<()> {
        let layout = self.layout(size);
        for (i, v) in self.views.iter_mut().enumerate() {
            if (i == self.focus || layout != Layout::One) && v.refresh {
                v.fetch()?;
            }
        }
        let h = size.rows;
        let mut rows = screen.begin_region(&mut *out, h, 0..0)?.into_rows()?;
        match layout {
            Layout::One => self.views[self.focus].paint(Offset(&mut rows, 0), size, true)?,
            Layout::Rows => {
                let mid = h / 2;
                self.views[0].paint(
                    Offset(&mut rows, 0),
                    Size { rows: mid, ..size },
                    self.focus == 0,
                )?;
                self.views[1].paint(
                    Offset(&mut rows, mid),
                    Size {
                        rows: h - mid,
                        ..size
                    },
                    self.focus == 1,
                )?;
            }
            Layout::Columns => {
                let mid = size.cols / 2;
                for (i, col) in self.columns.iter_mut().enumerate() {
                    col.0.resize_with(h, Vec::new);
                    for line in &mut col.0 {
                        line.clear()
                    }
                    let width = if i == 0 { mid } else { size.cols - mid - 1 };
                    self.views[i].paint(
                        col,
                        Size {
                            cols: width,
                            ..size
                        },
                        i == self.focus,
                    )?;
                }
                for i in 0..h {
                    let mut row = rows.writer(i)?;
                    row.write_all(&self.columns[0].0[i])?;
                    write!(row, "{RESET}\x1b[{}G{DIM}│{RESET}", mid + 1)?;
                    row.write_all(&self.columns[1].0[i])?;
                }
            }
        }
        rows.finish()?;
        out.flush()
    }
    fn input(&mut self, mut input: Input, size: Size, out: &mut impl Write) -> io::Result<bool> {
        if input == Input::Byte(4) {
            if !self.discard
                && self.views.iter().any(|v| {
                    v.drafts.values().any(|d| {
                        !d.text.is_empty() || d.scratch.as_ref().is_some_and(|s| !s.text.is_empty())
                    }) || v.jobs.iter().any(|j| j.task == Task::Dictate)
                })
            {
                let v = &mut self.views[self.focus];
                v.help = false;
                v.picker = None;
                v.find = None;
                v.hits.clear();
                v.notice =
                    "Unsaved drafts · Ctrl-D again discards both views' drafts and detaches".into();
                self.discard = true;
                return Ok(false);
            }
            return Ok(true);
        }
        self.discard = false;
        let mut target = self.focus;
        match &mut input {
            Input::Key(Key::F(6), _) => {
                if self.views.len() == 1 {
                    let v = &self.views[0];
                    let slot = v.slot % v.meta.len() + 1;
                    let socket = if v.demo {
                        ".roost/demo.sock"
                    } else {
                        ".roost/host.sock"
                    };
                    let second =
                        UnixStream::connect(socket).and_then(|s| new_view(s, slot, v.demo));
                    match second {
                        Ok(view) => self.views.push(view),
                        Err(e) => {
                            self.views[0].notice = e.to_string();
                            return Ok(false);
                        }
                    }
                }
                self.layout = match self.layout {
                    Layout::One => Layout::Columns,
                    Layout::Columns => Layout::Rows,
                    Layout::Rows => Layout::One,
                };
                return Ok(false);
            }
            Input::Key(Key::F(7), _) if self.views.len() > 1 => {
                self.focus ^= 1;
                return Ok(false);
            }
            Input::Key(Key::F(8), _) => {
                self.mouse = !self.mouse;
                out.write_all(if self.mouse {
                    b"\x1b[?1000h"
                } else {
                    b"\x1b[?1000l"
                })?;
                out.flush()?;
                self.views[self.focus].notice = if self.mouse {
                    "Mouse captured"
                } else {
                    "Native selection · F8 restore mouse"
                }
                .into();
                return Ok(false);
            }
            Input::Mouse(m) => {
                match self.layout(size) {
                    Layout::Columns => {
                        let mid = size.cols / 2;
                        if usize::from(m.col) == mid + 1 {
                            return Ok(false);
                        }
                        target = usize::from(usize::from(m.col) > mid + 1);
                        if target == 1 {
                            m.col -= (mid + 1) as u16;
                        }
                    }
                    Layout::Rows => {
                        target = usize::from(usize::from(m.row) > size.rows / 2);
                        if target == 1 {
                            m.row -= (size.rows / 2) as u16;
                        }
                    }
                    Layout::One => {}
                }
                if m.button == Button::Left {
                    self.focus = target;
                }
            }
            _ => {}
        }
        let v = &mut self.views[target];
        let old = v.slot;
        v.input(input);
        if old != v.slot {
            v.fetch()?;
        }
        Ok(false)
    }
}

#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "one initial foreground view, never more than two"
)]
pub(super) fn run(control: &mut Control<Terminal>, view: View) -> io::Result<bool> {
    let mut app = Panes {
        views: vec![view],
        focus: 0,
        layout: Layout::One,
        columns: Default::default(),
        discard: false,
        mouse: true,
    };
    let mut out = io::BufWriter::with_capacity(8192, io::stdout().lock());
    let mut screen = CachedScreen::default();
    let mut keys = Decoder::new();
    let mut dirty = true;
    let mut next = Instant::now();
    let mut escape = None;
    loop {
        let now = Instant::now();
        for v in &mut app.views {
            dirty |= v.check_jobs();
        }
        if escape.is_some_and(|t| now >= t) {
            for input in keys.expire() {
                if app.input(input, control.size(), &mut out)? {
                    return Ok(false);
                }
            }
            escape = None;
            dirty = true;
        }
        if dirty && now >= next {
            app.paint(&mut screen, control.size(), &mut out)?;
            dirty = false;
            next = Instant::now() + Duration::from_millis(8);
        }
        let job = app
            .views
            .iter()
            .any(|v| !v.jobs.is_empty())
            .then(|| now + Duration::from_millis(32));
        let deadline = [dirty.then_some(next), escape, job]
            .into_iter()
            .flatten()
            .min();
        let timeout = deadline.map_or(-1, |t| {
            t.saturating_duration_since(Instant::now())
                .as_nanos()
                .div_ceil(1_000_000) as i32
        });
        let mut watch = [Watch::CONTROL, Watch::read(-1), Watch::read(-1)];
        for (v, w) in app.views.iter().zip(&mut watch[1..]) {
            *w = Watch::read(v.conn.as_raw_fd());
        }
        let event = control.poll_many(&mut watch, timeout)?;
        for (v, w) in app.views.iter_mut().zip(&watch[1..]) {
            if w.ready() {
                if !wire::read(&mut v.conn)?.is_empty() {
                    return Err(io::Error::other("unexpected host reply"));
                }
                v.refresh = true;
                dirty = true;
            }
        }
        match event {
            Event::Key(b) => {
                for input in keys.feed(b) {
                    if app.input(input, control.size(), &mut out)? {
                        return Ok(false);
                    }
                }
                escape = keys
                    .pending()
                    .then(|| Instant::now() + Duration::from_millis(35));
                dirty = true
            }
            Event::Resize(_) => {
                screen.invalidate();
                dirty = true
            }
            Event::Document | Event::Timeout => {}
        }
    }
}
