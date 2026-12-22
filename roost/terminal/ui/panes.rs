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
    // Offscreen projects need no renderer, subscription or history.
    parked: [BTreeMap<Endpoint, BTreeMap<usize, Draft>>; 2],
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
        if keys.chord().as_deref() == Some(notice.as_str()) {
            notice.clear();
        }
    }
    fn composing(&self) -> bool {
        let v = &self.views[self.focus];
        !self.discard
            && v.note.is_none()
            && v.palette.is_none()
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
            let label = match self.views[v].drafts[&j.slot].after_speech() {
                editor::AfterSpeech::Review => j.label(),
                editor::AfterSpeech::Send => "Transcribing to send · Esc cancel",
                editor::AfterSpeech::Queue => "Transcribing to queue · Esc cancel",
            };
            (j.slot, label)
        });
        let mut allow_read = mic.is_none() && self.audio(Task::Read).is_none();
        for (i, v) in self.views.iter_mut().enumerate() {
            v.mic = mic;
            // Hidden panes have no activity label to refresh.
            v.pulse_at = None;
            if i == self.focus || layout != Layout::One {
                if v.refresh {
                    v.refresh_view(allow_read)?;
                    allow_read &= !v.jobs.iter().any(|j| j.task == Task::Read);
                }
                v.status.launch(&v.endpoint);
            }
        }
        let draw = Instant::now();
        let h = size.rows;
        let mut rows = screen.begin_region(&mut *out, h, 0..0)?.into_rows()?;
        let panel = self.views[self.focus].palette.take();
        if let Some(ref p) = panel
            && size.cols >= 20
            && size.rows >= 6
        {
            let mut overlay = p.overlay(&mut rows, size);
            self.draw(Offset(&mut overlay, 0), layout, size)?;
            overlay.finish()?;
        } else {
            self.draw(Offset(&mut rows, 0), layout, size)?;
        }
        rows.finish()?;
        if let Some(p) = panel {
            if size.cols >= 20 && size.rows >= 6 {
                let (row, col) = p.cursor(size);
                write!(out, "\x1b[{row};{col}H\x1b[?25h")?;
            } else {
                out.write_all(b"\x1b[?25l")?;
            }
            self.views[self.focus].palette = Some(p);
        } else if let Some((mut row, mut col)) = self.views[self.focus].cursor {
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
    fn draw(&mut self, mut rows: impl RowSink, layout: Layout, size: Size) -> io::Result<()> {
        let h = size.rows;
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
        Ok(())
    }
    fn ensure_peer(&mut self) -> bool {
        if self.views.len() == 1 {
            let v = &self.views[0];
            let slot = v.slot % v.meta.len() + 1;
            let second = v.endpoint.connect().and_then(|s| {
                new_view(
                    v.endpoint.clone(),
                    s,
                    slot,
                    v.demo,
                    v.who.clone(),
                    v.voice,
                    v.keymap.clone(),
                )
            });
            match second {
                Ok(view) => self.views.push(view),
                Err(e) => {
                    self.views[0].notice = e.to_string();
                    return false;
                }
            }
        }
        true
    }

    fn switch(&mut self, target: usize, host: Endpoint, goal: palette::Goal) -> io::Result<()> {
        use palette::Goal;
        let current = &mut self.views[target];
        if current.reply.is_some()
            || current.palette.is_some()
            || current.find.is_some()
            || current.picker.is_some()
            || !current.jobs.is_empty()
            || current.details.is_some()
            || !current.hits.is_empty()
        {
            return Err(io::Error::other(
                "Finish the active dialog or helper in that pane first",
            ));
        }
        let different = current.endpoint != host;
        if different && current.closed && current.drafts.values().any(Draft::unsent) {
            return Err(io::Error::other(
                "Copy and clear unsent drafts on the closed host first",
            ));
        }
        if different
            && self.parked[target].len() >= 32
            && !self.parked[target].contains_key(&host)
            && current.drafts.values().any(Draft::unsent)
        {
            return Err(io::Error::other(
                "Finish an unsent draft before leaving another project",
            ));
        }
        let mut conn = host.connect()?;
        let n = match goal {
            Goal::New => wire::request(&mut conn, "new", 0, "")?
                .parse()
                .map_err(io::Error::other)?,
            Goal::Live(n) => n,
            Goal::Saved if !different => current.slot,
            Goal::Saved => wire::request(&mut conn, "ensure", 0, "browse")?
                .parse()
                .map_err(io::Error::other)?,
        };
        if different {
            let mut fresh = new_view(
                host.clone(),
                conn,
                n,
                false,
                current.who.clone(),
                current.voice,
                current.keymap.clone(),
            )?;
            fresh.trace = std::mem::take(&mut current.trace);
            fresh.rich = current.rich;
            fresh.fold = current.fold;
            fresh.activity = current.activity;
            if let Some(drafts) = self.parked[target].remove(&host) {
                fresh.drafts = drafts;
                fresh.drafts.entry(n).or_default();
                fresh.selected = fresh.drafts[&n].selection;
                fresh.refresh = true;
            }
            if current.drafts.values().any(Draft::unsent) {
                current.drafts.entry(current.slot).or_default().selection = current.selected;
                current.drafts.retain(|_, draft| draft.unsent());
                // A later voice mode change must never inherit consent from an inactive host.
                for d in current.drafts.values_mut() {
                    d.auto = false;
                }
                self.parked[target].insert(
                    current.endpoint.clone(),
                    std::mem::take(&mut current.drafts),
                );
            }
            *current = fresh;
        } else if n != current.slot {
            current.select(n);
            current.refresh_view(false)?;
        }
        if matches!(goal, Goal::Saved) {
            current.start_job(Task::Recent, "all\t\t");
        }
        Ok(())
    }
    fn jump(&mut self, source: usize, jump: palette::Jump, size: Size) -> io::Result<()> {
        let target = if jump.beside { source ^ 1 } else { source };
        if jump.beside {
            if size.rows < 12 && size.cols < 41 {
                return Err(io::Error::other(
                    "Widen or heighten the terminal to open two views",
                ));
            }
            if !self.ensure_peer() {
                return Ok(());
            }
        }
        self.switch(target, jump.host, jump.goal)?;
        if jump.beside {
            if self.layout == Layout::One {
                self.layout = Layout::Columns;
            }
            for view in &mut self.views {
                view.pointer = Default::default();
            }
        }
        self.focus = target;
        Ok(())
    }
    fn beside(&mut self, size: Size) -> io::Result<()> {
        let source = self.focus;
        let other = source ^ 1;
        let v = &self.views[source];
        let Some(dest) = v.picker.as_ref().and_then(|p| p.destination(&v.meta)) else {
            return Ok(());
        };
        let warning = if size.rows < 12 && size.cols < 41 {
            Some("Widen or heighten the terminal to open two views")
        } else if self.views.get(other).is_some_and(|v| {
            v.picker.is_some()
                || v.reply.is_some()
                || v.find.is_some()
                || v.details.is_some()
                || !v.hits.is_empty()
                || v.jobs.iter().any(|j| {
                    matches!(
                        j.task,
                        Task::Call | Task::Search | Task::Dictate | Task::Catalog | Task::Recent
                    )
                })
        }) {
            Some("Other pane has an active dialog or helper")
        } else {
            None
        };
        self.views[source].picker = None;
        if let Some(message) = warning {
            self.views[source].notice = message.into();
            return Ok(());
        }
        self.views[source].open_destination(dest, true);
        Ok(())
    }
    fn input(&mut self, mut input: Input, size: Size, out: &mut impl Write) -> io::Result<bool> {
        let editing = self.views[self.focus].note.is_some();
        if editing && !matches!(input, Input::Mouse(_)) {
            self.views[self.focus].note_key(input);
            return Ok(false);
        }
        if self.composing() {
            let Some(next) = self.views[self.focus].leader_key(input) else {
                return Ok(false);
            };
            input = next;
        } else {
            self.views[self.focus].leader = Default::default();
        }
        if let Some(panel) = self.views[self.focus].palette.take() {
            if let Input::Mouse(m) = input
                && (!self.mouse || m.col == 0 || m.row == 0)
            {
                self.views[self.focus].palette = Some(panel);
                return Ok(false);
            }
            if let Some(key) = panel.input(input, size, &mut self.views[self.focus]) {
                if key == Input::Byte(4)
                    && let Input::Mouse(m) = input
                {
                    self.detach_at = Some((m.col, m.row));
                    return Ok(false);
                }
                return self.input(key, size, out);
            }
            self.sync_identity(self.focus);
            return Ok(false);
        }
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
                    && !(m.kind == MouseKind::Motion && m.button == Button::None)
                    && (m.button != Button::Left
                        || (!editing && !self.views[self.focus].selection.dragging())))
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
                && (self
                    .parked
                    .iter()
                    .flat_map(|m| m.values())
                    .any(|d| d.values().any(Draft::unsent))
                    || self.views.iter().any(|v| {
                        v.drafts.values().any(Draft::unsent)
                            || v.reply.as_ref().is_some_and(|r| r.editor.unsent())
                            || v.jobs.iter().any(|j| j.task == Task::Dictate)
                    }))
            {
                let v = &mut self.views[self.focus];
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
                if !self.ensure_peer() {
                    return Ok(false);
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
                    b"\x1b[?1002h\x1b[?1003h"
                } else {
                    b"\x1b[?1003l\x1b[?1002l"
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
                if m.kind != MouseKind::Press && m.button == Button::Left {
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
                if editing {
                    if target == self.focus {
                        self.views[target].note_mouse(*m);
                    }
                    return Ok(false);
                }
                if m.kind == MouseKind::Motion && m.button == Button::None {
                    for (n, v) in self.views.iter_mut().enumerate() {
                        v.hover = (n == target).then_some((usize::from(m.row), usize::from(m.col)));
                    }
                    return Ok(false);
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
        if self.views[target]
            .picker
            .as_ref()
            .is_some_and(|p| p.beside(input))
        {
            self.beside(size)?;
            return Ok(false);
        }
        if matches!(input, Input::Key(Key::F(11), _)) {
            if self.composing() {
                let v = &mut self.views[self.focus];
                v.palette = Some(palette::Palette::open(v));
            }
            return Ok(false);
        }
        if matches!(input, Input::Key(Key::F(2 | 3) | Key::Escape, _))
            && self.views[target].find.is_none()
            && self.voice_key(input, target)
        {
            return Ok(false);
        }
        let v = &mut self.views[target];
        let old = v.slot;
        v.input(input);
        if old != v.slot {
            v.refresh_view(false)?;
        }
        self.sync_identity(target);
        Ok(false)
    }
    fn sync_identity(&mut self, target: usize) {
        if let [a, b] = &mut self.views[..]
            && a.who != b.who
        {
            let (source, other) = if target == 0 { (a, b) } else { (b, a) };
            other.who.clone_from(&source.who);
            other.refresh = true;
        }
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
    browse: bool,
) -> io::Result<bool> {
    let mut app = Panes {
        views: vec![view],
        parked: Default::default(),
        focus: 0,
        layout: Layout::One,
        columns: Default::default(),
        discard: false,
        detach_at: None,
        mouse: true,
    };
    if browse {
        app.views[0].start_job(Task::Recent, "");
    }
    let mut out = io::BufWriter::with_capacity(8192, io::stdout().lock());
    let mut screen = CachedScreen::default();

    let mut dirty = true;
    let mut next = Instant::now();
    let mut escape = None;
    loop {
        let now = Instant::now();
        let take = app.audio(Task::Dictate);
        for (i, v) in app.views.iter_mut().enumerate() {
            if v.pulse_at.is_some_and(|at| now >= at) {
                v.pulse_at = None;
                dirty = true;
            }
            dirty |= v.check_jobs(now);
            v.finish_open(i == app.focus);
            dirty |= v.poll_search(now);
        }
        for i in 0..app.views.len() {
            if let Some(jump) = app.views[i].jump.take() {
                if let Err(e) = app.jump(i, jump, control.size()) {
                    app.views[i].notice = wire::safe(&format!("{e}"));
                }
                dirty = true;
            }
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
        if escape.is_some_and(|t| now >= t) && !control.input_pending()? {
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
        dirty |= app.views[app.focus].leader.reveal(now);
        // The owner only releases the next byte when we poll again. A page
        // walk or paint can take longer than the Escape timeout. Don't put
        // either between the bytes of one terminal sequence, or schedule
        // zero-time wakeups for work we're deferring.
        let render = escape.is_none();
        dirty |= render && carry::step();
        if render && dirty && now >= next {
            // Only pages this frame looks at keep a walk going.
            carry::forget();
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
        let search = app
            .views
            .iter()
            .filter_map(|v| v.find.as_ref()?.deadline())
            .min();
        // A walk has no clock to wait for, so the loop comes straight back
        // to it after looking for input. With none pending this adds nothing.
        let walk = (render && carry::walking()).then_some(now);
        let pulse = app.views.iter().filter_map(|v| v.pulse_at).min();
        let leader = app.views[app.focus].leader.deadline();
        let deadline = [
            (render && dirty).then_some(next),
            escape,
            job,
            search,
            walk,
            pulse,
            leader,
        ]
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
            if !v.closed {
                watch[1 + i] = Watch::read(v.conn.as_raw_fd());
            }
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
                match wire::read(&mut v.conn) {
                    Ok(reply) if reply.is_empty() => v.refresh = true,
                    Ok(_) => return Err(io::Error::other("unexpected host reply")),
                    Err(_) => v.disconnected(),
                }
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
                    app.views[app.focus].leader = Default::default();
                    app.views[app.focus].notice = (*chord).into();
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
