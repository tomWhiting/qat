//! A local Markdown buffer, never a composer. The same text-editing and row
//! primitives work here, but no key passes on to chat, commands or the queue.
mod actions;
mod undo;
use super::*;
use lodestone_json::Value;

const TOGGLE_SAVED: Input = Input::Key(Key::F(3), Mods::NONE);
const SAVED_BAR: &str = "  [Edit]  [Esc back]  ↑/↓ scroll  PgUp/PgDn page  Home/End";

fn clamp_skip(line: &Line<'_>, skip: usize, height: usize) -> usize {
    line.count_up_to(skip.saturating_add(height))
        .saturating_sub(height)
}

fn allowed(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
}

fn revision(id: &str) -> bool {
    id.len() == 40
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

// Private pages carry their own ID. Never substitute the newest document.
pub(super) fn target(page: &str) -> Option<&str> {
    let title = page.lines().next()?;
    title
        .strip_prefix("Touchstone ")
        .or_else(|| title.strip_prefix("Comment saved "))
        .or_else(|| title.strip_prefix("Current note "))
        .filter(|id| revision(id))
}

#[expect(
    clippy::disallowed_types,
    reason = "one bounded copy of the submitted text until acknowledgement"
)]
enum Pending {
    Load,
    Save { text: Vec<u8>, copy: bool },
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one active note, baseline, paste and pending write, each limited to PROMPT"
)]
pub(super) struct Note {
    thread: String,
    revision: String,
    // A blank document and a failed load both lack an ID. Only the former
    // may be edited and published as a new document.
    fresh: bool,
    // A failed listing may report a durable document. Never use a
    // diagnostic as the base of a write or as proof of the saved bytes.
    reported: Option<String>,
    base: Vec<u8>,
    draft: Draft,
    selection: selection::Selection,
    pending: Option<Pending>,
    paste: Option<Vec<u8>>,
    status: String,
    conflict: bool,
    discard: bool,
    actions: bool,
    scalar: [u8; 4],
    used: usize,
    skip: usize,
    browsing: bool,
    // The reader borrows the confirmed revision and bytes as a pair, even
    // when a save completes mid-read. Only its scroll position is separate.
    saved_skip: Option<usize>,
    undo: undo::Undo,
    copying: Option<&'static str>,
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one bounded note and its private reply and labels"
)]
impl Note {
    pub(super) fn opening(thread: String) -> Self {
        Self {
            thread,
            pending: Some(Pending::Load),
            status: "Opening note…".into(),
            ..Self::default()
        }
    }
    fn editable(&self) -> bool {
        self.fresh || !self.revision.is_empty()
    }
    fn dirty(&self) -> bool {
        self.draft.text != self.base
    }
    fn loaded(&mut self, reply: &str) -> bool {
        let Ok(row) = Value::parse(reply.as_bytes()) else {
            return false;
        };
        // A display prefix is not an editable document. Require a unique
        // field and the entire decoded string, including the last escape.
        let field = |name: &str, limit| {
            let mut fields = row
                .children()
                .filter(|c| c.key.is_some_and(|key| key.equals_str(name)));
            let value = fields.next()?.value;
            if fields.next().is_some() {
                return None;
            }
            let mut bytes = Vec::new();
            let mut len = 0;
            value
                .decode(|_, part| {
                    len += part.len();
                    if len <= limit {
                        bytes.extend_from_slice(part);
                    }
                })
                .ok()?;
            if len > limit {
                return None;
            }
            String::from_utf8(bytes).ok()
        };
        let (Some(id), Some(text)) = (field("revision", 40), field("text", PROMPT)) else {
            return false;
        };
        if !revision(&id) || text.trim().is_empty() || !allowed(&text) {
            return false;
        }
        self.revision = id;
        self.base = text.into_bytes();
        self.draft.text.clone_from(&self.base);
        self.draft.caret = self.base.len();
        self.status.clear();
        true
    }
    pub(super) fn copied(&mut self, result: &io::Result<String>) -> bool {
        let Some(message) = self.copying.take() else {
            return false;
        };
        // A slow clipboard must not replace a newer save outcome.
        if self.pending.is_none() && !self.discard && self.status.is_empty() {
            self.status = match result {
                Ok(_) => message.into(),
                Err(e) => wire::safe(&format!("{e}")),
            };
        }
        true
    }
    pub(super) fn complete(&mut self, reply: io::Result<String>) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let data = match reply {
            Ok(s) => s,
            Err(e) => {
                let diagnostic = format!("{e}");
                if matches!(pending, Pending::Save { copy, .. } if self.fresh || copy)
                    && let Some((id, _)) = diagnostic
                        .strip_prefix("Note ")
                        .and_then(|s| s.split_once(" saved but not listed: "))
                    && revision(id)
                {
                    self.reported = Some(id.into());
                    self.status = format!("Note saved but not listed · {id}");
                    return;
                }
                self.status = wire::safe(&diagnostic);
                self.conflict = matches!(pending, Pending::Save { copy: false, .. })
                    && self.status.starts_with("Note changed");
                return;
            }
        };
        match pending {
            Pending::Load => {
                if !self.loaded(&data) {
                    self.status = "Invalid note reply".into();
                }
            }
            Pending::Save { text, copy } => {
                // Only an unchanged in-place write can return the base ID.
                // Compare the submitted bytes, not edits made while waiting.
                let unchanged = !copy && text == self.base;
                let Some(id) = data
                    .trim_end()
                    .strip_prefix("Saved ")
                    .filter(|id| revision(id) && (*id == self.revision) == unchanged)
                else {
                    self.status = "Save unconfirmed · check history before retrying".into();
                    return;
                };
                id.clone_into(&mut self.revision);
                self.fresh = false;
                self.reported = None;
                // The user may have typed more while the backend was writing.
                self.base = text;
                self.conflict = false;
                self.status = if self.dirty() {
                    format!("Saved {id} · more edits not saved")
                } else if copy {
                    format!("Saved copy {id}")
                } else {
                    format!("Saved {id}")
                };
            }
        }
    }
    fn insert(&mut self, bytes: &[u8], typing: bool) {
        let d = &mut self.draft;
        let range = self.selection.draft(&d.text).unwrap_or(d.caret..d.caret);
        if d.text.len() - range.len() + bytes.len() > PROMPT {
            self.status = "Note limit 128 KiB · nothing inserted".into();
            return;
        }
        d.caret = range.start + bytes.len();
        // An identical replacement moves the caret but must not clear redo
        // or spend the undo budget on a copy of the same bytes.
        let changed = &d.text[range.clone()] != bytes;
        if changed {
            self.undo.record(d, range.clone(), bytes.len());
            d.text.splice(range, bytes.iter().copied());
        }
        self.undo.typing = changed && typing;
        self.selection.clear_draft();
    }
    fn paste(&mut self) {
        let Some(bytes) = self.paste.take() else {
            return;
        };
        if bytes.len() > PROMPT || !std::str::from_utf8(&bytes).is_ok_and(allowed) {
            self.status = "Invalid or oversized paste · nothing inserted".into();
        } else if !bytes.is_empty() {
            self.insert(&bytes, false);
        }
    }
    // Input delivers physical UTF-8 as single bytes. Never make a partial
    // character visible, or erase selected text for a rejected character.
    fn typed(&mut self, b: u8) {
        self.scalar[self.used] = b;
        self.used += 1;
        let scalar = self.scalar;
        let bytes = &scalar[..self.used];
        match std::str::from_utf8(bytes) {
            Ok(text) if allowed(text) => self.insert(bytes, true),
            Err(e) if e.error_len().is_none() && self.used < scalar.len() => return,
            _ => self.status = "Invalid character · nothing inserted".into(),
        }
        self.used = 0;
    }
    fn key(&mut self, input: Input) {
        if !matches!(input, Input::Byte(32..=126 | 128..=255)) {
            self.undo.typing = false;
        }
        // Only a continuation byte can extend a partial scalar. A new
        // lead byte starts its own character even after truncated input.
        if !matches!(input, Input::Byte(0x80..=0xbf)) {
            self.used = 0;
        }
        self.discard = false;
        if self.pending.is_none() && !self.conflict {
            self.status.clear();
        }
        match input {
            Input::PasteStart => self.paste = Some(Vec::new()),
            Input::Pasted(b) => {
                if let Some(buf) = &mut self.paste
                    && buf.len() <= PROMPT
                {
                    buf.push(b);
                }
            }
            Input::PasteEnd => self.paste(),
            Input::Byte(10 | 13 | 15) => self.insert(b"\n", false),
            Input::Byte(9) => self.insert(b"\t", false),
            Input::Byte(b @ 32..=126) => self.insert(&[b], true),
            Input::Key(Key::F(k @ (7 | 8)), _) => {
                self.selection.clear_draft();
                self.undo.step(&mut self.draft, k == 8);
            }
            Input::Byte(21) => {
                self.selection.span(0, self.draft.text.len());
                self.insert(b"", false);
            }
            Input::Byte(8 | 127) | bindings::BACKSPACE_WORD | Input::Key(Key::Delete, _) => {
                // Use the same bytes as paint and replacement. A live drag
                // can highlight text; a released drag in padding may not.
                if self.selection.draft(&self.draft.text).is_none() {
                    self.selection
                        .span(self.draft.caret, self.draft.delete_to(input));
                }
                self.insert(b"", false);
            }
            Input::Byte(b @ 128..=255) => self.typed(b),
            _ if self.draft.select_key(&mut self.selection, input) => (),
            _ => {
                self.selection.clear_draft();
                match input {
                    Input::Key(k @ (Key::Up | Key::Down), _) => self.draft.vertical(k == Key::Down),
                    Input::Key(Key::End, _) => self.draft.caret = self.draft.text.len(),
                    _ => self.draft.edit(input),
                }
            }
        }
    }

    fn toggle_saved(&mut self) {
        self.discard = false;
        if self.saved_skip.take().is_some() || self.revision.is_empty() {
            return;
        }
        self.used = 0;
        // Freeze the highlighted bytes. The mouse may be released while
        // reading, or after returning, without moving the draft caret.
        if self.selection.dragging() {
            if let Some(range) = self.selection.draft(&self.draft.text) {
                self.selection.span(range.start, range.end);
            } else {
                self.selection.clear_draft();
            }
        }
        self.saved_skip = Some(0);
    }
    fn scroll(&mut self, rows: isize) {
        self.discard = false;
        if let Some(skip) = &mut self.saved_skip {
            *skip = skip.saturating_add_signed(rows);
        } else {
            self.skip = self.skip.saturating_add_signed(rows);
            self.browsing = true;
        }
    }
    fn mouse(&mut self, m: Mouse, frame: &pointer::Frame) {
        let row = usize::from(m.row);
        let col = usize::from(m.col);
        if !self.editable() || m.button != Button::Left || frame.w < 20 || frame.h < 6 {
            return;
        }
        let release = m.kind == MouseKind::Release;
        if m.kind == MouseKind::Press && !(2..frame.h - 1).contains(&row) {
            return;
        }
        // A partial keystroke belongs to the old insertion point.
        self.used = 0;
        let d = &mut self.draft;
        let line = Line::plain(&d.text, frame.w - 3, Label::Off).with_breaks();
        let y = self.skip + row.clamp(2, frame.h - 2) - 2;
        let point = selection::point(None, &line, &d.text, y, col.saturating_sub(4));
        if m.kind == MouseKind::Press {
            self.browsing = false;
            self.discard = false;
            self.undo.typing = false;
            d.caret = point.start.min(d.text.len());
            self.selection.begin(row, col, point);
        } else if self.selection.extend_draft(row, col, release, point)
            && let Some(range) = self.selection.draft(&d.text)
        {
            d.caret = if point.start == range.start {
                range.start
            } else {
                range.end
            };
        }
    }
    fn footer(&self) -> &'static str {
        if self.actions {
            actions::BAR
        } else if self.saved_skip.is_some() {
            SAVED_BAR
        } else if !self.editable() {
            "  [Esc back]"
        } else if self.reported.is_some() {
            " [Actions] Shift-Tab  [Copy reported ID] [Save a copy] [Esc back]"
        } else if self.fresh {
            " [Save] [Actions] Shift-Tab  [Esc back]  [Undo] [Redo] [Copy text]"
        } else if self.conflict {
            " [Actions] Shift-Tab  [Save a copy] [View saved] [Esc back]"
        } else {
            " [Save] [Actions] Shift-Tab  [Esc back]  [Undo] [Redo] [View saved] [Copy ID] [Copy text]"
        }
    }
    pub(super) fn draw(
        &mut self,
        rows: &mut impl RowSink,
        frame: &mut pointer::Frame,
        focus: bool,
    ) -> io::Result<Option<(usize, usize)>> {
        let (w, h) = (frame.w, frame.h);
        let height = h - 3;
        frame.bar = self.footer();
        if self.actions {
            self.draw_actions(rows, w, h)?;
            return Ok(None);
        }
        if let Some(skip) = &mut self.saved_skip {
            field(rows, 0, w, TEAL, &format!("  Baseline {}", self.revision))?;
            let line = Line::plain(&self.base, w - 3, Label::Off).with_breaks();
            *skip = clamp_skip(&line, *skip, height);
            line.paint_rows(&mut Indent(rows, b"   "), *skip, 1, height)?;
            field(
                rows,
                h - 2,
                w,
                GOLD,
                &format!("  Read only   {}", self.status),
            )?;
            field(rows, h - 1, w, TEAL, frame.bar)?;
            return Ok(None);
        }
        let label = if self.dirty() { "Modified" } else { "Markdown" };
        let title = if self.reported.is_some() {
            format!("  Listing failed  ·  {label}")
        } else if self.fresh {
            format!("  No saved revision  ·  {label}")
        } else {
            format!("  Note  ·  {label}  {}", self.revision)
        };
        field(rows, 0, w, TEAL, &title)?;
        let d = &mut self.draft;
        let selected = self.selection.draft(&d.text);
        d.text.push(b' ');
        let mut line = Line::plain(&d.text, w - 3, Label::Off).with_breaks();
        let (row, col) = Draft::cursor(&line, d.caret, w - 3);
        // Keep the viewport steady as the caret moves within it.
        self.skip = if self.browsing {
            clamp_skip(&line, self.skip, height)
        } else {
            self.skip.min(row).max((row + 1).saturating_sub(height))
        };
        let skip = self.skip;
        if let Some(range) = selected {
            line.select(range);
        }
        let result = line.paint_rows(&mut Indent(rows, b"   "), skip, 1, height);
        d.text.pop();
        result?;
        let status = if self.discard {
            "Esc again to discard unsaved changes"
        } else {
            &self.status
        };
        field(rows, h - 2, w, GOLD, &format!("  {status}"))?;
        field(rows, h - 1, w, TEAL, frame.bar)?;
        Ok(
            (focus && self.editable() && (skip..skip + height).contains(&row))
                .then(|| (row - skip + 2, col + 4)),
        )
    }
}

#[expect(
    clippy::disallowed_macros,
    reason = "one bounded Markdown save request"
)]
impl View {
    #[expect(
        clippy::disallowed_types,
        reason = "one active note buffer per view, allocated only when requested"
    )]
    pub(super) fn new_note(&mut self, selection: bool) -> bool {
        let mut caps = self.provider.split_whitespace();
        if caps.next() != Some("touchstone")
            || !caps.any(|c| c == "references")
            || self.provider.split_whitespace().any(|c| c == "observe")
        {
            self.notice = "Open a Longhand conversation to write a note".into();
            return false;
        }
        let thread = &self.meta[self.slot - 1].thread;
        if thread.is_empty() {
            self.notice = "Open a saved conversation first".into();
            return false;
        }
        // A pending private reply belongs to its original view, not this buffer.
        if self.note.is_some() || self.private_job_pending() {
            self.notice = "Already waiting for results · Esc stops waiting".into();
            return false;
        }
        let mut note = Note {
            thread: thread.clone(),
            fresh: true,
            status: "New note · not saved".into(),
            ..Note::default()
        };
        if selection {
            // Use Copy semantics, not Keep: these bytes are independent of
            // the original. Never fall back to an inferred latest answer.
            match self
                .selection
                .copy(&self.messages, &self.drafts[&self.slot].text)
            {
                Ok(Some(text)) if text.len() <= PROMPT && allowed(&text) => {
                    note.draft.text = text.into_bytes();
                    note.draft.caret = note.draft.text.len();
                    if self.rich {
                        note.status = self.keymap.help("New note · not saved · visible text only · {rich} before selecting for source");
                    }
                }
                other => {
                    self.notice = match other {
                        Err(e) => e,
                        Ok(None) => "Highlight text first · /note starts blank",
                        Ok(Some(_)) => "Select plain text up to 128 KiB",
                    }
                    .into();
                    return false;
                }
            }
        }
        self.note = Some(Box::new(note));
        true
    }

    pub(super) fn note_mouse(&mut self, m: Mouse) {
        let f = &self.pointer;
        let Some(note) = self.note.as_mut() else {
            return;
        };
        // A click can arrive in the same read as opening a note or
        // toggling its baseline. Never use a previous view's footer.
        if f.bar != note.footer() {
            return;
        }
        if note.actions {
            if let Some(key) = note.action_click(m, f) {
                self.note_key(key);
            }
            return;
        }
        match (m.kind, m.button) {
            (MouseKind::Press, Button::WheelUp) => note.scroll(-3),
            (MouseKind::Press, Button::WheelDown) => note.scroll(3),
            (MouseKind::Press, Button::Left) if usize::from(m.row) == f.h => {
                if let Some(key) = f.shortcut(usize::from(m.col)) {
                    self.note_key(key);
                }
            }
            _ if note.saved_skip.is_none() => note.mouse(m, f),
            _ => (),
        }
    }
    pub(super) fn note_key(&mut self, input: Input) {
        if matches!(input, Input::Mouse(_) | Input::Unrecognised) {
            return;
        }
        let Some(note) = self.note.as_mut() else {
            return;
        };
        let Some(input) = note.action_key(input) else {
            return;
        };
        if input == TOGGLE_SAVED {
            note.toggle_saved();
            return;
        }
        if matches!(input, Input::Key(Key::Escape, _)) {
            if note.saved_skip.take().is_some() {
                return;
            }
            if matches!(note.pending, Some(Pending::Save { .. })) {
                return;
            }
            if matches!(note.pending, Some(Pending::Load)) {
                self.jobs.retain(|job| job.task != Task::Touchstone);
            }
            if note.dirty() && !note.discard {
                note.discard = true;
            } else {
                self.note = None;
                self.pointer = Default::default();
                self.notice.clear();
            }
            return;
        }
        if !note.editable() {
            return;
        }
        if let Input::Key(k @ (Key::PageUp | Key::PageDown), _) = input {
            let page = self.pointer.h.saturating_sub(4) as isize;
            note.scroll(if k == Key::PageUp { -page } else { page });
            return;
        }
        // Only navigation can pass here. Never fall through to edit, clipboard or save.
        if let Some(skip) = &mut note.saved_skip {
            match input {
                Input::Key(Key::Up, _) => *skip = skip.saturating_sub(1),
                Input::Key(Key::Down, _) => *skip = skip.saturating_add(1),
                Input::Key(Key::Home, _) => *skip = 0,
                Input::Key(Key::End, _) => *skip = usize::MAX,
                _ => (),
            }
            return;
        }
        if matches!(input, Input::Key(Key::F(5), _) | Input::Byte(25)) {
            note.discard = false;
            let (text, message) = if input == Input::Byte(25) {
                let Some(range) = note
                    .selection
                    .draft(&note.draft.text)
                    .filter(|r| !r.is_empty())
                else {
                    note.status = "Select note text to copy".into();
                    return;
                };
                let Ok(text) = std::str::from_utf8(&note.draft.text[range]) else {
                    return;
                };
                (text.into(), "Copied selection")
            } else if let Some(id) = &note.reported {
                (id.clone(), "Copied reported ID")
            } else if note.fresh || note.dirty() || note.pending.is_some() {
                note.status = "Save the note before copying its ID".into();
                return;
            } else {
                (note.revision.clone(), "Copied saved ID")
            };
            let started = self.start_job(Task::Copy, &text);
            let note = self.note.as_mut().unwrap();
            note.copying = started.then_some(message);
            if !started {
                note.status.clone_from(&self.notice);
            } else if note.pending.is_none() {
                note.status.clear();
            }
            return;
        }
        let copy =
            matches!(input, Input::Key(Key::F(6), _)) && (note.conflict || note.reported.is_some());
        if !copy && !matches!(input, Input::Key(Key::F(4), _) | Input::Byte(19)) {
            note.browsing = false;
            note.key(input);
            return;
        }
        note.discard = false;
        note.undo.typing = false;
        if note.pending.is_some() {
            return;
        }
        if !copy && let Some(id) = &note.reported {
            note.status = format!("Check history · {id} saved but not listed");
            return;
        }
        if self
            .meta
            .get(self.slot - 1)
            .is_none_or(|m| m.thread != note.thread)
        {
            note.status = "Conversation changed · save refused".into();
            return;
        }
        let Ok(text) = std::str::from_utf8(&note.draft.text) else {
            note.status = "Incomplete UTF-8 · not saved".into();
            return;
        };
        if text.trim().is_empty() {
            note.status = "Empty note · not saved".into();
            return;
        }
        let request = if note.fresh {
            format!("{}\tnew-note {text}", note.thread)
        } else {
            let verb = if copy { "note-copy" } else { "revise" };
            format!("{}\t{verb} {} {text}", note.thread, note.revision)
        };
        let started = self.start_job(Task::Touchstone, &request);
        let note = self.note.as_mut().unwrap();
        if started {
            note.pending = Some(Pending::Save {
                text: note.draft.text.clone(),
                copy,
            });
            note.status = "Saving…".into();
        } else {
            note.status.clone_from(&self.notice);
        }
    }
}

#[cfg(test)]
mod safety;

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "0123456789abcdef0123456789abcdef01234567";

    pub(super) fn loaded() -> Note {
        let mut n = Note::opening("thread".into());
        n.complete(Ok(format!(r#"{{"revision":"{ID}","text":"initial"}}"#)));
        assert_eq!(n.revision, ID);
        n
    }

    #[test]
    fn only_the_private_page_heading_can_supply_an_id() {
        assert_eq!(
            target(&format!("Comment saved {ID}\nMarkdown other")),
            Some(ID)
        );
        assert_eq!(target(&format!("Touchstone {ID}\nmore")), Some(ID));
        for s in [
            format!("other\nTouchstone {ID}"),
            format!("Touchstone {ID}0"),
            "Touchstone HEAD".into(),
        ] {
            assert_eq!(target(&s), None);
        }
    }

    #[test]
    fn waiting_for_a_save_does_not_consume_later_typing() {
        let mut n = loaded();
        n.key(Input::Byte(b'!'));
        n.pending = Some(Pending::Save {
            text: n.draft.text.clone(),
            copy: false,
        });
        n.key(Input::Byte(13));
        n.key(Input::Byte(b'/'));
        let next = "a".repeat(40);
        n.complete(Ok(format!("Saved {next}\n")));
        assert_eq!(n.base, b"initial!");
        assert_eq!(n.draft.text, b"initial!\n/");
        assert_eq!(n.revision, next);
        assert!(n.dirty());
        n.pending = Some(Pending::Save {
            text: n.draft.text.clone(),
            copy: false,
        });
        n.complete(Ok("Saved HEAD".into()));
        assert_eq!(n.revision, next);
        assert!(n.dirty());
        assert!(n.status.contains("unconfirmed"));
    }

    #[test]
    fn reject_a_whole_paste_or_scalar_without_losing_the_selection() {
        let mut n = loaded();
        n.key(Input::Byte(0));
        for rejected in [
            vec![b'a'; PROMPT + 1],
            vec![0xf0],
            "x\u{85}y".as_bytes().to_vec(),
        ] {
            n.key(Input::PasteStart);
            for b in rejected {
                n.key(Input::Pasted(b));
            }
            n.key(Input::PasteEnd);
            assert_eq!(n.draft.text, b"initial");
            assert_eq!(n.selection.draft(&n.draft.text), Some(0..7));
        }
        n.insert(&vec![b'x'; PROMPT - 2], false);
        for b in "🌋".bytes() {
            n.key(Input::Byte(b));
        }
        assert_eq!(n.draft.text.len(), PROMPT - 2);
        for b in "é".bytes() {
            n.key(Input::Byte(b));
        }
        assert!(n.draft.text.ends_with("é".as_bytes()));
        assert_eq!(n.draft.text.len(), PROMPT);
        n.key(Input::Byte(0));
        n.key(Input::Byte(0xf0));
        assert_eq!(n.draft.text.len(), PROMPT);
        n.key(Input::Byte(b'z'));
        assert_eq!(n.draft.text, b"z");
    }

    #[test]
    fn undo_never_mutates_the_saved_revision_or_redoes_across_a_new_edit() {
        let mut n = loaded();
        let undo = Input::Key(Key::F(7), Mods::NONE);
        let redo = Input::Key(Key::F(8), Mods::NONE);
        n.key(Input::Byte(21));
        n.key(Input::PasteStart);
        for b in "🦀\nline".bytes() {
            n.key(Input::Pasted(b));
        }
        n.key(Input::PasteEnd);
        n.key(Input::Key(Key::Home, Mods::NONE));
        n.key(Input::Key(Key::Delete, Mods::NONE));
        assert_eq!(n.draft.text, b"\nline");
        n.key(undo);
        assert_eq!(n.draft.text, "🦀\nline".as_bytes());
        n.key(undo);
        assert!(n.draft.text.is_empty());
        n.key(undo);
        assert!(!n.dirty());
        n.key(redo);
        n.key(Input::Byte(b'x'));
        n.key(redo);
        assert_eq!(n.draft.text, b"x");
        assert_eq!(n.base, b"initial");
        assert_eq!(n.revision, ID);
    }
}
