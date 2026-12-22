//! Hit test the last painted pane in terminal cells. No per-cell hit map.
use super::*;

#[derive(Default)]
pub(super) struct Frame {
    pub w: usize,
    pub h: usize,
    pub first: usize,
    pub gap: usize,
    pub skip: usize,
    pub bar: &'static str,
    pub chrome: chrome::Hits,
}

fn key(k: Key) -> Input {
    Input::Key(k, Mods::NONE)
}

impl Frame {
    pub(super) fn shortcut(&self, col: usize) -> Option<Input> {
        // Only trusted shortcut rows participate. User-supplied status
        // lines and transient diagnostics have no pointer bindings.
        for (label, action) in [
            ("^P pick", Input::Byte(16)),
            ("^F find", Input::Byte(6)),
            ("^D detach", Input::Byte(4)),
            ("F1 help", key(Key::F(1))),
            ("F2 read", key(Key::F(2))),
            ("F3 dictate", key(Key::F(3))),
            ("[Actions]", key(Key::BackTab)),
            ("Shift-Tab", key(Key::BackTab)),
            ("[Cancel] Esc", key(Key::Escape)),
            ("[Copy text]", Input::Byte(25)),
            ("[View saved]", key(Key::F(3))),
            ("[Edit]", key(Key::F(3))),
            ("e edit current note", Input::Byte(b'e')),
            ("w working file", Input::Byte(b'w')),
            ("o original", Input::Byte(b'o')),
            ("[Save]", key(Key::F(4))),
            ("[Copy reported ID]", key(Key::F(5))),
            ("[Copy ID]", key(Key::F(5))),
            ("[Save a copy]", key(Key::F(6))),
            ("[Undo]", key(Key::F(7))),
            ("[Redo]", key(Key::F(8))),
            ("F6 split", key(Key::F(6))),
            ("F6 layout", key(Key::F(6))),
            ("F7 focus", key(Key::F(7))),
            ("Enter open", Input::Byte(13)),
            ("^Y copy", Input::Byte(25)),
            ("[Esc back]", key(Key::Escape)),
            ("Esc back", key(Key::Escape)),
            ("Esc cancel reply", key(Key::Escape)),
            ("Esc cancel search", key(Key::Escape)),
        ] {
            let Some(at) = self.bar.find(label) else {
                continue;
            };
            if label == "F7 focus" && self.bar.contains("layout") {
                // Clicking anywhere in an inactive pane already focused it.
                continue;
            }
            let start = 1 + table::width(&self.bar.as_bytes()[..at], self.w);
            let end = start + label.len();
            if (start..end).contains(&col)
                && (end <= self.w || table::width(self.bar.as_bytes(), self.w + 1) <= self.w)
            {
                return Some(action);
            }
        }
        None
    }

    fn position(&self, draft: &mut Draft, row: usize, col: usize) -> selection::Point {
        // Highlighting preserves the source cells. Hit the original bytes so
        // generated colour sequences can never become editor offsets.
        let line = Line::plain(&draft.text, self.w - 3, Label::Off).with_breaks();
        let y = self.skip + row - self.first;
        let hit = selection::point(None, &line, &draft.text, y, col.saturating_sub(4));
        draft.caret = hit.start;
        hit
    }
}

impl View {
    #[expect(
        clippy::disallowed_macros,
        reason = "one selected message identifier and keyboard hints"
    )]
    pub(super) fn mouse(&mut self, m: Mouse) -> Option<Input> {
        let (row, col) = (usize::from(m.row), usize::from(m.col));
        let frame = &self.pointer;
        if row > frame.h || col > frame.w || frame.h < 6 || frame.w < 20 {
            return None;
        }
        let left = m.button == Button::Left;
        let right = m.button == Button::Right;
        if m.kind != MouseKind::Press {
            if left && frame.first > 0 {
                if m.kind == MouseKind::Release
                    && let Some(id) = self.selection.heading_click(row, col)
                    && self.selected == Some(id)
                    && self
                        .targets
                        .iter()
                        .any(|&(start, _, key, skip)| start == row && key == id && skip == 0)
                {
                    self.selection = Default::default();
                    return Some(Input::Byte(12));
                }
                if m.kind == MouseKind::Release && self.click_link(row, col) {
                    return None;
                }
                self.drag(row, col, m.kind == MouseKind::Release);
            }
            return None;
        }
        let wheel = match m.button {
            Button::WheelUp => -3_isize,
            Button::WheelDown => 3,
            Button::Left | Button::Right => 0,
            _ => return None,
        };
        if let Some((_, offset)) = &mut self.details {
            *offset = offset.saturating_add_signed(wheel);
            return (right || (left && row == frame.h)).then(|| key(Key::Escape));
        }
        if self.find.is_some() {
            return Some(Input::Mouse(m));
        }
        if !self.hits.is_empty() {
            if let Some(hit) = self.hits.get_mut(self.hit) {
                hit.offset = hit.offset.saturating_add(wheel);
            }
            if right {
                return Some(key(Key::Escape));
            }
            if left && row == frame.h {
                return frame.shortcut(col);
            }
            return None;
        }
        if self.picker.is_some() {
            return Some(Input::Mouse(m));
        }
        if frame.first == 0 {
            return self.review_mouse(row, col, wheel, left);
        }
        if wheel != 0 {
            self.scroll += wheel as i64;
            return None;
        }
        let editing = self.reply.is_some();
        if row == frame.h {
            if left && frame.bar.is_empty() {
                return self.chrome_click(row, col);
            }
            return if left { frame.shortcut(col) } else { None };
        }
        if left || right {
            self.selection = Default::default();
        }
        if frame.gap > 0 && (row >= frame.h - frame.gap || row + frame.gap == frame.first) {
            return None;
        }
        if row >= frame.first {
            if left {
                let d = if let Some(reply) = self.reply.as_mut() {
                    &mut reply.editor
                } else {
                    self.drafts.get_mut(&self.slot)?
                };
                let hit = frame.position(d, row, col);
                if !editing && col >= 4 {
                    self.selection.begin(row, col, hit);
                }
            }
            return None;
        }
        if editing {
            return None;
        }
        if row == 1 && left {
            return self.chrome_click(row, col);
        }
        if left
            && let Some(key) =
                self.menu
                    .click(&self.drafts[&self.slot], row, frame.first - frame.gap)
        {
            return Some(key);
        }
        if row + 1 + frame.gap == frame.first && left {
            if self.drafts.get(&self.slot)?.anchor.is_some() {
                self.follow_tail();
                self.notice.clear();
            } else if self.question != "0" {
                // A click refers to the displayed request, even with
                // other rooms waiting. Ctrl-G alone cycles the queue.
                self.reply = Some(reply::Reply {
                    token: self.question.clone(),
                    ..Default::default()
                });
                self.notice.clear();
            }
            return None;
        }
        let &(first, _, id, skip) = self
            .targets
            .iter()
            .find(|(a, b, _, _)| (*a..=*b).contains(&row))?;
        let heading = skip == 0 && first == row;
        // A click on a call's own row inside an open group chooses that call.
        let call = self
            .messages
            .get(&id)
            .filter(|m| !heading && !m.folded)
            .and_then(|m| {
                let body = first + usize::from(skip == 0);
                let y = skip.saturating_sub(1) + row.checked_sub(body)?;
                (y < m.height).then(|| m.call_at(y))?
            });
        if self.messages.get(&id)?.tool() && (heading || call.is_some()) {
            self.focus(id, call);
            if right {
                return Some(Input::Byte(12));
            }
            self.toggle(id, call);
            return None;
        }
        if left && heading {
            // Wait for mouse-up before distinguishing a click from a drag.
            self.selection.begin_heading(row, col, id);
        } else if left
            && let Some(hit) = selection::transcript(&self.messages, &self.targets, row, col)
        {
            self.selection.begin(row, col, hit);
        }
        let msg = self.messages.get_mut(&id)?;
        self.selected = Some(id);
        if right {
            return Some(Input::Byte(12));
        }
        self.notice = format!("{}  ·  ^L info  ^Y copy  F2 read  ^B fork", msg.key);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolled_editor_uses_source_offsets() {
        // Twelve content cells, with one wrapped row above the editor window.
        let frame = Frame {
            w: 15,
            h: 8,
            first: 5,
            gap: 0,
            skip: 1,
            bar: "",
            chrome: Default::default(),
        };
        let mut d = Draft::default();
        d.text
            .extend_from_slice("abcdefghijkl青x\n\tfoo\n".as_bytes());
        for (row, col, expected) in [
            (5, 4, 12),
            (5, 5, 12),
            (5, 6, 15),
            (5, 13, 16),
            (6, 5, 17),
            (6, 12, 18),
            (7, 4, 22),
        ] {
            frame.position(&mut d, row, col);
            assert_eq!(d.caret, expected, "row {row}, col {col}");
        }
    }

    #[test]
    fn read_only_footer_actions_require_the_whole_label() {
        for (bar, input) in [
            ("  w working file", Input::Byte(b'w')),
            ("  o original", Input::Byte(b'o')),
            ("  [View saved]", key(Key::F(3))),
            ("  [Edit]", key(Key::F(3))),
        ] {
            let mut frame = Frame {
                bar,
                w: bar.len(),
                ..Default::default()
            };
            assert_eq!(frame.shortcut(3), Some(input));
            assert_eq!(frame.shortcut(frame.w), Some(input));
            frame.w -= 1;
            assert_eq!(frame.shortcut(3), None);
        }
    }

    #[test]
    fn truncated_and_custom_footers_have_no_actions() {
        let mut frame = Frame {
            w: 16,
            bar: "  ^P pick   ^D detach",
            ..Default::default()
        };
        assert_eq!(frame.shortcut(4), Some(Input::Byte(16)));
        assert_eq!(frame.shortcut(10), None);
        assert_eq!(frame.shortcut(13), None);
        frame.w = 21;
        assert_eq!(frame.shortcut(13), Some(Input::Byte(4)));
        frame.bar = "";
        assert_eq!(frame.shortcut(13), None);
    }
}
