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
    detach_at: Option<(u16, u16)>,
    mouse: bool,
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "visible rows reused for two columns on terminals up to 512 rows tall"
)]
impl Panes {
    fn clear_chord(&mut self, keys: &bindings::Keys) {
        let notice = &mut self.views[self.focus].notice;
        if keys.chord() == Some(notice.as_str()) {
            notice.clear();
        }
    }
    fn composing(&self) -> bool {
        let v = &self.views[self.focus];
        !self.discard
            && !v.help
            && v.reply.is_none()
            && v.details.is_none()
            && v.find.is_none()
            && v.hits.is_empty()
            && v.picker.is_none()
    }
    fn layout(&self, size: Size) -> Layout {
        match self.layout {
            Layout::Columns if size.cols >= 41 && size.rows <= 512 => Layout::Columns,
            Layout::Columns | Layout::Rows if size.rows >= 12 => Layout::Rows,
            _ => Layout::One,
        }
    }
    fn audio(&self, task: Task) -> Option<(usize, usize)> {
        self.views.iter().enumerate().find_map(|(v, view)| {
            view.jobs
                .iter()
                .position(|j| j.task == task)
                .map(|i| (v, i))
        })
    }

    // The physical microphone belongs to this terminal. Its result still
    // belongs to the pane and slot which started it, even when hidden.
    fn voice_key(&mut self, input: Input, target: usize) -> bool {
        if let Some((owner, index)) = self.audio(Task::Dictate) {
            match input {
                Input::Key(Key::F(3), _) => {
                    self.views[owner].jobs[index].finish();
                    self.views[target].notice.clear();
                }
                Input::Key(Key::Escape, _) => {
                    let slot = self.views[owner].jobs.remove(index).slot;
                    let v = &mut self.views[owner];
                    if slot == v.slot {
                        v.selection.clear_draft()
                    }
                    let edited = v.drafts.get_mut(&slot).unwrap().stop_listening(true);
                    self.views[target].notice = if edited {
                        "Dictation cancelled · edits kept"
                    } else {
                        "Dictation cancelled"
                    }
                    .into();
                }
                Input::Key(Key::F(2), _) => {
                    self.views[target].notice = "Finish dictation before reading".into();
                }
                _ => return false,
            }
            return true;
        }
        if let Some((owner, index)) = self.audio(Task::Read) {
            if matches!(input, Input::Key(Key::F(2), _)) {
                self.views[owner].jobs.remove(index);
                self.views[target].notice = "Stopped reading".into();
                return true;
            }
            if matches!(input, Input::Key(Key::F(3), _)) && self.composing() {
                self.views[owner].jobs.remove(index);
            }
        }
        false
    }

    fn paint(
        &mut self,
        screen: &mut CachedScreen<49152>,
        size: Size,
        out: &mut impl Write,
    ) -> io::Result<()> {
        let started = Instant::now();
        let layout = self.layout(size);
        let mic = self.audio(Task::Dictate).map(|(v, i)| {
            let j = &self.views[v].jobs[i];
            (j.slot, j.label())
        });
        let mut allow_read = mic.is_none() && self.audio(Task::Read).is_none();
        for (i, v) in self.views.iter_mut().enumerate() {
            v.mic = mic;
            if i == self.focus || layout != Layout::One {
                if v.refresh {
                    v.fetch(allow_read)?;
                    allow_read &= !v.jobs.iter().any(|j| j.task == Task::Read);
                }
                v.status.launch();
            }
        }
        let draw = Instant::now();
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
        if let Some((mut row, mut col)) = self.views[self.focus].cursor {
            if self.focus == 1 {
                match layout {
                    Layout::Columns => col += size.cols / 2 + 1,
                    Layout::Rows => row += size.rows / 2,
                    Layout::One => {}
                }
            }
            write!(out, "\x1b[{row};{col}H\x1b[?25h")?;
        } else {
            out.write_all(b"\x1b[?25l")?;
        }
        out.flush()?;
        let end = Instant::now();
        for (i, v) in self.views.iter_mut().enumerate() {
            if (i == self.focus || layout != Layout::One) && v.trace.active() {
                v.frame(started, draw, end, i == self.focus);
            }
        }
        Ok(())
    }
    fn input(&mut self, mut input: Input, size: Size, out: &mut impl Write) -> io::Result<bool> {
        // Do not exit on mouse-down. The terminal would send the trailing
        // SGR release into the shell that takes back the foreground.
        let armed = self.detach_at.take();
        if let Input::Mouse(m) = input
            && m.kind == MouseKind::Release
            && m.button == Button::Left
            && m.mods.is_empty()
            && armed == Some((m.col, m.row))
        {
            input = Input::Byte(4);
        }
        if let Input::Mouse(m) = input
            && (!self.mouse
                || (m.kind != MouseKind::Press
                    && (m.button != Button::Left || !self.views[self.focus].selection.dragging()))
                || !m.mods.is_empty()
                || m.col == 0
                || m.row == 0
                || usize::from(m.col) > size.cols
                || usize::from(m.row) > size.rows)
        {
            return Ok(false);
        }
        if input == Input::Byte(4) {
            if !self.discard
                && self.views.iter().any(|v| {
                    v.drafts.values().any(Draft::unsent)
                        || v.reply.as_ref().is_some_and(|r| r.editor.unsent())
                        || v.jobs.iter().any(|j| j.task == Task::Dictate)
                })
            {
                let v = &mut self.views[self.focus];
                v.help = false;
                v.picker = None;
                v.find = None;
                v.hits.clear();
                v.details = None;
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
                    let second = UnixStream::connect(socket)
                        .and_then(|s| new_view(s, slot, v.demo, v.who.clone(), v.voice));
                    match second {
                        Ok(view) => self.views.push(view),
                        Err(e) => {
                            self.views[0].notice = e.to_string();
                            return Ok(false);
                        }
                    }
                }
                for view in &mut self.views {
                    view.pointer = Default::default();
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
                    b"\x1b[?1002h"
                } else {
                    b"\x1b[?1002l"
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
                let point = (m.col, m.row);
                // A drag belongs to the pane where it began, even across a divider.
                if m.kind != MouseKind::Press {
                    match self.layout(size) {
                        Layout::Columns => {
                            let mid = (size.cols / 2) as u16;
                            m.col = if self.focus == 0 {
                                m.col.min(mid)
                            } else {
                                m.col.max(mid + 2)
                            };
                        }
                        Layout::Rows => {
                            let mid = (size.rows / 2) as u16;
                            m.row = if self.focus == 0 {
                                m.row.min(mid)
                            } else {
                                m.row.max(mid + 1)
                            };
                        }
                        Layout::One => {}
                    }
                }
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
                if matches!(m.button, Button::Left | Button::Right) {
                    self.focus = target;
                }
                let Some(action) = self.views[target].mouse(*m) else {
                    return Ok(false);
                };
                // Toolbar keys use the same paths as physical keys, including
                // the unsaved-draft check. Wheel events stay with their pane.
                if action == Input::Byte(4) {
                    self.detach_at = Some(point);
                    return Ok(false);
                }
                if matches!(action, Input::Key(Key::F(6 | 7), _)) {
                    return self.input(action, size, out);
                }
                input = action;
            }
            _ => {}
        }
        if matches!(input, Input::Key(Key::F(2 | 3) | Key::Escape, _))
            && self.voice_key(input, target)
        {
            return Ok(false);
        }
        let v = &mut self.views[target];
        let old = v.slot;
        v.input(input);
        if old != v.slot {
            v.fetch(false)?;
        }
        if let [a, b] = &mut self.views[..]
            && a.who != b.who
        {
            let (source, other) = if target == 0 { (a, b) } else { (b, a) };
            other.who.clone_from(&source.who);
            other.refresh = true;
        }
        Ok(false)
    }
}

#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "one initial foreground view, never more than two"
)]
pub(super) fn run(
    control: &mut Control<Terminal>,
    view: View,
    mut keys: bindings::Keys,
) -> io::Result<bool> {
    let mut app = Panes {
        views: vec![view],
        focus: 0,
        layout: Layout::One,
        columns: Default::default(),
        discard: false,
        detach_at: None,
        mouse: true,
    };
    let mut out = io::BufWriter::with_capacity(8192, io::stdout().lock());
    let mut screen = CachedScreen::default();

    let mut dirty = true;
    let mut next = Instant::now();
    let mut escape = None;
    loop {
        let now = Instant::now();
        let take = app.audio(Task::Dictate);
        for v in &mut app.views {
            dirty |= v.check_jobs(now);
        }
        // The result still goes to its owner. Also show completion or
        // failure in the pane the operator can currently see.
        if let Some((owner, _)) = take
            && app.audio(Task::Dictate).is_none()
        {
            next = now;
            if owner != app.focus {
                app.views[app.focus].notice = app.views[owner].notice.clone();
            }
        }
        if escape.is_some_and(|t| now >= t) {
            app.clear_chord(&keys);
            for input in keys.expire(app.composing()) {
                if app.input(input, control.size(), &mut out)? {
                    return Ok(false);
                }
            }
            escape = None;
            next = now;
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
            .flat_map(|v| v.jobs.iter().chain(v.status.running.iter()))
            .map(|job| job.poll_at(now))
            .min();
        let deadline = [dirty.then_some(next), escape, job]
            .into_iter()
            .flatten()
            .min();
        let timeout = deadline.map_or(-1, |t| {
            t.saturating_duration_since(Instant::now())
                .as_nanos()
                .div_ceil(1_000_000) as i32
        });
        // Two host sockets and at most one foreground voice job per pane.
        let mut watch = [
            Watch::CONTROL,
            Watch::read(-1),
            Watch::read(-1),
            Watch::read(-1),
            Watch::read(-1),
        ];
        for (i, v) in app.views.iter().enumerate() {
            watch[1 + i] = Watch::read(v.conn.as_raw_fd());
            if let Some(fd) = v.jobs.iter().find_map(|j| j.wake_fd()) {
                watch[3 + i] = Watch::read(fd);
            }
        }
        let event = control.poll_many(&mut watch, timeout)?;
        for (i, v) in app.views.iter_mut().enumerate() {
            if watch[3 + i].ready()
                && let Some(job) = v.jobs.iter_mut().find(|j| j.wake_fd().is_some())
            {
                job.progress();
                dirty = true;
            }
            if watch[1 + i].ready() {
                if !wire::read(&mut v.conn)?.is_empty() {
                    return Err(io::Error::other("unexpected host reply"));
                }
                v.refresh = true;
                dirty = true;
            }
        }
        match event {
            Event::Key(b) => {
                // The owner acknowledges one byte at a time. Drain bursts before
                // painting, but never make a lone key wait for the stream timer.
                let mut immediate = false;
                let focus = app.focus;
                app.views[focus].trace.input();
                app.clear_chord(&keys);
                for input in keys.feed(b, app.composing()) {
                    immediate |= !matches!(input, Input::Pasted(_) | Input::PasteStart);
                    if app.input(input, control.size(), &mut out)? {
                        return Ok(false);
                    }
                }
                if let Some(chord) = keys.chord() {
                    app.views[app.focus].notice = chord.into();
                    immediate = true;
                }
                if immediate && !control.input_pending()? {
                    next = Instant::now();
                }
                escape = keys
                    .pending()
                    .then(|| Instant::now() + Duration::from_millis(35));
                dirty = true
            }
            Event::Resize(_) => {
                app.detach_at = None;
                for view in &mut app.views {
                    view.pointer = Default::default();
                }
                next = Instant::now();
                screen.invalidate();
                dirty = true
            }
            Event::Document | Event::Timeout => {}
        }
    }
}
