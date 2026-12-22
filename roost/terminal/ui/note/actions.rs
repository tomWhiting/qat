//! One-shot actions, not another keymap for the document. Shift-Tab is a
//! distinct terminal event: plain Tab, spaces and slashes stay literal.
use super::*;

pub(super) const OPEN: Input = Input::Key(Key::BackTab, Mods::NONE);
const BACK: Input = Input::Key(Key::Escape, Mods::NONE);
pub(super) const BAR: &str = "  [Cancel] Esc";

impl Note {
    // Fixed positions so a save completing while the menu is open cannot
    // move an action under the pointer. Even 20 x 6 fits the short labels.
    fn choices(&self) -> [(&'static str, Input); 8] {
        let key = |n| Input::Key(Key::F(n), Mods::NONE);
        [
            ("s Save", key(4)),
            ("b Back", BACK),
            ("u Undo", key(7)),
            ("r Redo", key(8)),
            ("c Copy", Input::Byte(25)),
            ("v Saved", TOGGLE_SAVED),
            ("i Copy ID", key(5)),
            ("a As copy", key(6)),
        ]
        .map(|(label, input)| {
            let visible = match input {
                Input::Key(Key::F(4), _) => !self.conflict && self.reported.is_none(),
                TOGGLE_SAVED => !self.revision.is_empty(),
                Input::Key(Key::F(5), _) => !self.fresh || self.reported.is_some(),
                Input::Key(Key::F(6), _) => self.conflict || self.reported.is_some(),
                _ => true,
            };
            (if visible { label } else { "" }, input)
        })
    }

    pub(super) fn action_key(&mut self, input: Input) -> Option<Input> {
        if !self.actions {
            if input != OPEN || !self.editable() || self.saved_skip.is_some() {
                return Some(input);
            }
            self.actions = true;
            self.discard = false;
            self.undo.typing = false;
            self.used = 0;
            return None;
        }
        self.actions = false;
        match input {
            BACK | OPEN => None,
            Input::Byte(b) if b.is_ascii_alphabetic() => self
                .choices()
                .into_iter()
                .find(|(label, _)| label.as_bytes().first() == Some(&b.to_ascii_lowercase()))
                .map(|(_, key)| key),
            // PasteStart closes the menu; pasted bytes never choose an action.
            Input::PasteStart | Input::Key(Key::F(3..=8), _) => Some(input),
            _ => None,
        }
    }

    pub(super) fn draw_actions(
        &self,
        rows: &mut impl RowSink,
        w: usize,
        h: usize,
    ) -> io::Result<()> {
        field(rows, 0, w, TEAL, "  Note actions")?;
        let width = (w / 2).min(16);
        for (i, pair) in self.choices().as_chunks::<2>().0.iter().enumerate() {
            let mut row = rows.writer(i + 1)?;
            write!(row, " {:width$}{}", pair[0].0, pair[1].0)?;
        }
        field(rows, h - 1, w, TEAL, BAR)
    }

    pub(super) fn action_click(&self, m: Mouse, frame: &pointer::Frame) -> Option<Input> {
        if m.kind != MouseKind::Press || m.button != Button::Left {
            return None;
        }
        let (row, col) = (usize::from(m.row), usize::from(m.col));
        if row == frame.h {
            return frame.shortcut(col);
        }
        if !(2..=5).contains(&row) || col < 2 {
            return None;
        }
        let width = (frame.w / 2).min(16);
        let offset = col - 2;
        if offset >= 2 * width {
            return None;
        }
        let (label, _) = self.choices()[(row - 2) * 2 + offset / width];
        (offset % width < label.len()).then(|| Input::Byte(label.as_bytes()[0]))
    }
}
