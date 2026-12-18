//! Geometry, hit testing bounds and row composition for the command palette.
use super::*;
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one visible row and bounded command hints"
)]
impl Palette {
    pub(super) fn area(&self, size: Size) -> Area {
        let width = size.cols.saturating_sub(4).clamp(20, 70);
        let height = if self.prompt {
            6
        } else {
            size.rows.saturating_sub(3).clamp(6, 12)
        };
        Area {
            x: size.cols.saturating_sub(width) / 2,
            y: size.rows.saturating_sub(height) / 3,
            width,
            height,
            start: (self.selected + 1).saturating_sub(height - 3),
        }
    }

    fn visible_input(&self, width: usize) -> (&str, usize) {
        let text = std::str::from_utf8(&self.editor.text).unwrap_or("");
        let before = text.get(..self.editor.caret).unwrap_or("");
        let prefix = qat_view::rows::suffix(before, width - 6);
        (
            &text[before.len() - prefix.len()..],
            table::width(prefix.as_bytes(), width),
        )
    }

    pub(in crate::ui) fn cursor(&self, size: Size) -> (usize, usize) {
        let a = self.area(size);
        (a.y + 2, a.x + 4 + self.visible_input(a.width).1)
    }

    fn line(&self, out: &mut impl Write, a: &Area, i: usize) -> io::Result<()> {
        let w = a.width - 4;
        let normal = "\x1b[0;48;5;235;38;5;253m";
        let muted = "\x1b[0;48;5;235;38;5;248m";
        let accent = "\x1b[0;1;48;5;235;38;5;79m";
        let selected = "\x1b[0;1;48;5;24;38;5;231m";
        write!(out, "\x1b[{}G", a.x + 1)?;
        let mut label = |style: &str, title: &str, right: &str| -> io::Result<()> {
            let (left, right_edge) = if i == 0 {
                ("╭", "╮")
            } else if i == a.height - 1 {
                ("╰", "╯")
            } else {
                ("│", "│")
            };
            write!(out, "{muted}{left}{style} ")?;
            let hint = if table::width(right.as_bytes(), w) + 15 <= w {
                right
            } else {
                ""
            };
            cell(
                out,
                title.as_bytes(),
                w - table::width(hint.as_bytes(), w),
                false,
            )?;
            write!(out, "{hint} {muted}{right_edge}{RESET}")
        };
        let current = self.entry();
        if i == 0 {
            if let Some(target) = &self.link {
                return label(accent, target, "");
            }
            if self.prompt {
                let entry = current.unwrap();
                return label(
                    accent,
                    match entry.action {
                        Native(m) => m.name,
                        _ => &entry.title,
                    },
                    "",
                );
            }
            if let Some(Entry {
                action: Live(host, _),
                ..
            }) = current
            {
                let path = self.hosts[*host].cwd.to_str().unwrap_or("");
                return label(
                    accent,
                    self.heading,
                    qat_view::rows::suffix(path, w.saturating_sub(19)),
                );
            }
            return label(
                accent,
                if self.grouped() {
                    ["Commands", "Actions", "Skills", "Provider"][self.group]
                } else {
                    self.heading
                },
                &format!(
                    "{}/{}",
                    (self.selected + 1).min(self.results.len()),
                    self.results.len()
                ),
            );
        }
        if i == 1 {
            write!(out, "{muted}│\x1b[0;48;5;237;38;5;255m› ")?;
            if !self.prompt && self.editor.text.is_empty() {
                write!(out, "\x1b[38;5;248m")?;
                cell(out, b"Type to search", w, false)?;
            } else {
                cell(out, self.visible_input(a.width).0.as_bytes(), w, false)?;
            }
            return write!(out, "{muted}│{RESET}");
        }
        if i == a.height - 1 {
            if let Some(entry) = current
                && matches!(entry.action, Unavailable)
            {
                return label(
                    muted,
                    entry
                        .hint
                        .rsplit_once(" · ")
                        .map_or(&entry.hint, |(_, why)| why),
                    "",
                );
            }
            if let Some(Entry {
                action: Binding(name),
                hint,
                ..
            }) = current
                && !self.editor.overflow
                && (!self.editor.text.is_empty() || self.selected != 0)
            {
                let keys = if hint == "Unbound" || hint.ends_with('…') {
                    "KEYS"
                } else {
                    hint
                };
                return label(
                    muted,
                    &format!("{keys} = {name}   ·   /keys to edit   /reload"),
                    "Esc  Close",
                );
            }
            let hint = if self.editor.overflow {
                "Ctrl-U to reset · input too long or multiline"
            } else if !self.error.is_empty() {
                self.error
            } else if self.prompt {
                match current.unwrap().action {
                    Prompt("name" | "me") => "Enter  Save name",
                    Start(..) => "Enter  Open    Ctrl-O  Beside",
                    Prompt("protocol") => "Enter  Inspect",
                    Prompt("resume") => "Enter  Open",
                    Skill => "Enter  Run skill",
                    _ => "Ctrl-Y  Confirm",
                }
            } else if current.is_some_and(|e| matches!(e.action, Live(..) | Start(..))) {
                "Enter  Open   Ctrl-O  Beside"
            } else if self.heading == "Help" {
                "Type to filter · ?? literal · /keys to edit"
            } else if self.grouped() && w >= 36 {
                "↑↓  Choose    Tab  Category"
            } else if w < 36 {
                "↑↓  Enter  Esc"
            } else {
                "↑↓  Navigate    Enter  Choose"
            };
            return label(muted, hint, "Esc  Close");
        }
        if self.prompt {
            let entry = current.unwrap();
            let text = match (entry.action, i) {
                (Permission, 2) => self.options.target.clone(),
                (Permission, 3) => entry.hint.clone(),
                (Permission, 4) => "This conversation · pending requests stay open".into(),
                (Voice("mic shared"), 2) => "Shared VoiceCore can log microphone audio".into(),
                (Voice("mic shared"), 3) => "Use this route for dictation in this pane?".into(),
                (Native(_), 2) => "JSON object · may change provider state".into(),
                (Native(m), 3) if m.fields.contains(&"threadId") => {
                    let required = m
                        .required
                        .iter()
                        .copied()
                        .filter(|&k| k != "threadId")
                        .collect::<Vec<_>>();
                    if required.is_empty() {
                        "Uses current thread".into()
                    } else {
                        format!("Current thread · needs {}", required.join(", "))
                    }
                }
                (Native(m), 3) if !m.required.is_empty() => {
                    format!("Required  {}", m.required.join(", "))
                }
                (Native(m), 4) if !m.fields.is_empty() => {
                    format!("Fields  {}", m.fields.join(", "))
                }
                (Prompt("name" | "me"), 2) => "Enter a new name".into(),
                (Prompt("resume"), 2) => "Paste or type the saved session ID".into(),
                (Prompt("send" | "queue"), 2) => {
                    "Applies to the conversation draft below the palette".into()
                }
                (Prompt("protocol"), 2) => "Optional filter · leave empty for all methods".into(),
                (Start(..), 2) => "Enter or paste the absolute project directory".into(),
                (Skill, 2) => "Optional instructions for this skill".into(),
                (Skill, 3) => entry.hint.clone(),
                (Prompt(_), 2) => "Confirm this action or press Esc to cancel".into(),
                _ => String::new(),
            };
            return label(normal, &text, "");
        }
        let index = a.start + i - 2;
        if let Some(&(_, id)) = self.results.get(index) {
            let e = &self.entries[id];
            let unavailable;
            let hint = if matches!(e.action, Unavailable) {
                unavailable = if let Some((source, _)) = e.hint.rsplit_once(" · ")
                    && table::width(source.as_bytes(), w) + 30 <= w
                {
                    format!("{source} · Unavailable")
                } else {
                    "Unavailable".into()
                };
                &unavailable
            } else if matches!(e.action, Skill | Info)
                && table::width(e.hint.as_bytes(), w) + 15 > w
            {
                e.hint
                    .split_once(" · ")
                    .map_or(&*e.hint, |(source, _)| source)
            } else {
                &e.hint
            };
            return label(
                if index == self.selected {
                    selected
                } else {
                    normal
                },
                &e.title,
                hint,
            );
        }
        label(muted, if index == 0 { &self.empty } else { "" }, "")
    }

    pub(in crate::ui) fn overlay<'a, R: RowSink>(
        &'a self,
        rows: &'a mut R,
        size: Size,
    ) -> Overlay<'a, R> {
        let area = self.area(size);
        Overlay {
            rows,
            panel: self,
            next: area.y,
            area,
            pending: None,
            line: Vec::new(),
        }
    }
}

pub(super) struct Area {
    pub(super) x: usize,
    pub(super) y: usize,
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) start: usize,
}

// Only an open palette buffers a row. Emit skipped blank rows too. The screen
// compares the composed bytes, so closing needs no invalidate or full repaint.
#[expect(
    clippy::disallowed_types,
    reason = "one visible row including both panes"
)]
pub(in crate::ui) struct Overlay<'a, R> {
    rows: &'a mut R,
    panel: &'a Palette,
    area: Area,
    next: usize,
    pending: Option<usize>,
    line: Vec<u8>,
}
impl<R: RowSink> Overlay<'_, R> {
    fn flush_before(&mut self, limit: usize) -> io::Result<()> {
        if let Some(i) = self.pending.take() {
            let mut out = self.rows.writer(i)?;
            out.write_all(&self.line)?;
            self.line.clear();
            if self.next == i && i < self.area.y + self.area.height {
                self.panel.line(&mut out, &self.area, i - self.area.y)?;
                self.next += 1;
            }
        }
        while self.next < limit.min(self.area.y + self.area.height) {
            self.panel.line(
                &mut self.rows.writer(self.next)?,
                &self.area,
                self.next - self.area.y,
            )?;
            self.next += 1;
        }
        Ok(())
    }
    pub(in crate::ui) fn finish(mut self) -> io::Result<()> {
        self.flush_before(usize::MAX)
    }
}
impl<R: RowSink> RowSink for Overlay<'_, R> {
    fn writer(&mut self, i: usize) -> io::Result<impl Write + '_> {
        self.flush_before(i)?;
        self.pending = Some(i);
        Ok(&mut self.line)
    }
}
