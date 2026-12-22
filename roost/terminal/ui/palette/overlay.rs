//! Geometry, hit testing bounds and row composition for the command palette.
use super::*;
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one visible row and bounded command hints"
)]
impl Palette {
    pub(super) fn area(&self, size: Size) -> Area {
        let help = self.heading == "Help";
        let width = size
            .cols
            .saturating_sub(4)
            .clamp(20, if help { 112 } else { 82 });
        let height = if self.prompt {
            size.rows.clamp(6, 8)
        } else if self.heading == "Roost" {
            size.rows.saturating_sub(2).clamp(6, self.entries.len() + 4)
        } else {
            size.rows
                .saturating_sub(2)
                .clamp(6, if help { 32 } else { 16 })
        };
        let detail = help
            || self.heading == "Roost"
            || self.link.is_some()
            || self.editor.overflow
            || !self.error.is_empty()
            || matches!(self.entry().map(|e| e.action), Some(Unavailable | Live(..)));
        let count = height - 3 - usize::from(detail);
        let side = if self.prompt {
            String::new()
        } else {
            let heading = if self.grouped() {
                ["All Commands", "Actions", "Skills", "Provider"][self.group]
            } else if self.link.is_some() {
                "Link"
            } else {
                self.heading
            };
            let counter = format!(
                "{}/{}",
                (self.selected + 1).min(self.results.len()),
                self.results.len()
            );
            if heading.len() + counter.len() + 21 <= width {
                format!("{heading}  {counter}")
            } else if self.grouped() && width >= 26 {
                let short = ["All", "Act", "Skills", "API"][self.group];
                format!("{short} {counter}")
            } else if heading.len() + 12 <= width {
                heading.into()
            } else if self.grouped() && self.group == 0 {
                "Commands".into()
            } else {
                qat_view::rows::suffix(heading, width - 11).into()
            }
        };
        let input_width = width
            - 5
            - if side.is_empty() {
                0
            } else {
                2 + table::width(side.as_bytes(), width)
            };
        Area {
            x: size.cols.saturating_sub(width) / 2,
            y: size.rows.saturating_sub(height) / 2,
            width,
            height,
            count,
            side,
            input_width,
            start: (self.selected + 1).saturating_sub(count),
        }
    }

    fn visible_input(&self, width: usize) -> (&str, usize) {
        let text = std::str::from_utf8(&self.editor.text).unwrap_or("");
        let before = text.get(..self.editor.caret).unwrap_or("");
        let prefix = qat_view::rows::suffix(before, width - 1);
        (
            &text[before.len() - prefix.len()..],
            table::width(prefix.as_bytes(), width),
        )
    }

    pub(in crate::ui) fn cursor(&self, size: Size) -> (usize, usize) {
        let a = self.area(size);
        (
            a.y + 2 + usize::from(self.prompt),
            a.x + 4 + self.visible_input(a.input_width).1,
        )
    }

    fn line(&self, out: &mut impl Write, a: &Area, i: usize) -> io::Result<()> {
        let w = a.width - 5;
        let normal = "\x1b[0m";
        let muted = "\x1b[0;38;5;248m";
        let accent = "\x1b[0;1;38;5;79m";
        let selected = "\x1b[0;1m";
        write!(out, "\x1b[{}G", a.x + 1)?;
        // Keep the terminal background everywhere, even on the cursor row.
        let edge = "\x1b[0;38;5;245m";
        if i == 0 || i == a.height - 1 {
            let (l, r) = if i == 0 {
                ("╭", "╮")
            } else {
                ("╰", "╯")
            };
            return write!(out, "{edge}{l}{}{r}{RESET}", "─".repeat(a.width - 2));
        }
        let mut label = |style: &str, title: &str, right: &str| -> io::Result<()> {
            let mark = if style == selected { '›' } else { ' ' };
            write!(out, "{edge}│{style}{mark} ")?;
            let rw = table::width(right.as_bytes(), w);
            if rw > 0 && rw + 10 < w {
                cell(out, title.as_bytes(), w - rw - 1, false)?;
                write!(out, " {right}")?;
            } else {
                cell(out, title.as_bytes(), w, false)?;
            }
            write!(out, " {edge}│{RESET}")
        };
        let current = self.entry();
        if self.prompt && i == 1 {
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
        if i == 1 + usize::from(self.prompt) {
            write!(out, "{edge}│\x1b[0m› ")?;
            if !self.prompt && self.editor.text.is_empty() {
                write!(out, "\x1b[38;5;248m")?;
                let hint = if self.heading.starts_with("Comments") {
                    "Filter these results"
                } else {
                    "Type to search"
                };
                cell(out, hint.as_bytes(), a.input_width, false)?;
            } else {
                cell(
                    out,
                    self.visible_input(a.input_width).0.as_bytes(),
                    a.input_width,
                    false,
                )?;
            }
            if !a.side.is_empty() {
                write!(out, "\x1b[1;38;5;79m  {}", a.side)?;
            }
            return write!(out, " {edge}│{RESET}");
        }
        if i == a.height - 2 && (self.prompt || a.count < a.height - 3) {
            if let Some(link) = &self.link {
                return label(muted, link, "");
            }
            if let Some(Entry {
                action: Live(host, _),
                ..
            }) = current
            {
                let path = self.hosts[*host].cwd.to_str().unwrap_or("");
                return label(muted, qat_view::rows::suffix(path, w), "");
            }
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
                &self.error
            } else if self.heading == "Roost" {
                if self.prompt {
                    "Enter  Open session"
                } else {
                    "↑↓  Choose    Enter  Open"
                }
            } else if self.prompt {
                match current.unwrap().action {
                    Prompt("name" | "me") => "Enter  Save name",
                    Start(..) => "Enter  Open    Ctrl-O  Beside",
                    Prompt("protocol") => "Enter  Inspect",
                    Prompt("comments") => "Enter  Search comments",
                    Prompt("resume") => "Enter  Open",
                    Assign("agent") => "Enter  Start agent",
                    Assign(_) => "Enter  Dispatch",
                    Skill => "Enter  Run skill",
                    _ => "Enter  Run request",
                }
            } else {
                "Type to filter · /keys to edit · /reload to apply"
            };
            return label(muted, hint, "Esc  Close");
        }
        if self.prompt {
            let entry = current.unwrap();
            let text = match (entry.action, i - 1) {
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
                (Assign("agent"), 2) => {
                    "Describe the task · new session with tools in a linked checkout".into()
                }
                (Assign(_), 2) => "Describe the task · sends only the chosen material".into(),
                (Prompt("name" | "me"), 2) => "Enter a new name".into(),
                (Prompt("resume"), 2) => "Paste or type the saved session ID".into(),
                (Prompt("comments"), 2) => {
                    "Literal text in original notes, working files and passages".into()
                }
                (Prompt("protocol"), 2) => "Optional filter · leave empty for all methods".into(),
                (Start(..), 2) => "Enter or paste the absolute project directory".into(),
                (Skill, 2) => "Optional instructions for this skill".into(),
                (Skill, 3) => entry.hint.clone(),
                _ => String::new(),
            };
            return label(normal, &text, "");
        }
        let index = a.start + i - 2;
        if let Some(&(_, id)) = self.results.get(index) {
            let e = &self.entries[id];
            let unavailable;
            let hint = if matches!(e.action, OlderComments) {
                "Enter"
            } else if matches!(e.action, CommentMatch(_)) {
                e.hint.get(..8).unwrap_or("")
            } else if matches!(e.action, Unavailable) {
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
                if matches!(e.action, Binding(_)) {
                    e.title
                        .split_once("   ")
                        .map_or(&*e.title, |(_, about)| about)
                } else {
                    &e.title
                },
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

#[expect(
    clippy::disallowed_types,
    reason = "one compact search label per open panel"
)]
pub(super) struct Area {
    pub(super) count: usize,
    side: String,
    input_width: usize,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_caret_and_last_visible_choice_stay_inside_the_outline() {
        let mut p = Palette::new("codex send resume recent skills models");
        p.editor.text = "資料🪶".repeat(9).into_bytes();
        p.editor.caret = p.editor.text.len();
        p.selected = p.results.len() - 1;
        for heading in ["Commands", "Help", "Reasoning effort"] {
            p.heading = heading;
            for cols in 20..=125 {
                for rows in [6, 7, 8, 10, 18, 40] {
                    let size = Size { cols, rows };
                    let a = p.area(size);
                    let (y, x) = p.cursor(size);
                    assert!(a.x + a.width <= cols && a.y + a.height <= rows);
                    assert_eq!(y, a.y + 2);
                    assert!(x >= a.x + 4 && x < a.x + 4 + a.input_width);
                    assert!((a.start..a.start + a.count).contains(&p.selected));
                    assert!(a.count + 3 <= a.height);
                }
            }
        }
    }
}
