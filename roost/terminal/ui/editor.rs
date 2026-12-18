//! Prompt editing and recall for one conversation.
use super::*;
use bindings::BACKSPACE_WORD;

const MAX_STASH: usize = 32;

#[derive(Clone, Copy, Default)]
pub(super) enum AfterSpeech {
    #[default]
    Review,
    Send,
    Queue,
}

/// Only the recogniser-owned suffix may be replaced. Once the user edits
/// it the visible words belong to them, including intentional deletions.
#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "current and last edited recognition snapshots, each at most 128 KiB"
)]
struct Take {
    after: AfterSpeech,
    end: usize,
    tail: usize,
    previous: String,
    frozen: String,
    touched: bool,
    pasted: bool,
}

impl Take {
    fn edit(&mut self, from: usize, to: usize, inserted: usize) {
        // A keystroke after Send changes the draft the user approved.
        self.after = AfterSpeech::Review;
        self.touched = true;
        if from > self.end {
            return;
        }
        let start = self.end - self.tail;
        if self.tail > 0 && (to > start || from == self.end) {
            self.frozen.clone_from(&self.previous);
            self.tail = 0;
        }
        self.end = self.end.max(to) - (to - from) + inserted;
    }
    // Some engines revise punctuation and casing before an edit. In that
    // case keep the words already edited and advance by spoken word count.
    fn suffix<'a>(&self, text: &'a str) -> &'a str {
        if let Some(rest) = text.strip_prefix(&self.frozen) {
            return rest;
        }
        let mut words = self.frozen.split_whitespace().count();
        if words == 0 {
            return text;
        }
        let mut inside = false;
        for (at, c) in text.char_indices() {
            if c.is_whitespace() {
                if inside {
                    words -= 1;
                    if words == 0 {
                        return &text[at..];
                    }
                }
                inside = false
            } else {
                inside = true
            }
        }
        ""
    }
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "move a bounded prompt between the editor, recall and stash"
)]
struct Scratch {
    text: Vec<u8>,
    caret: usize,
    overflow: bool,
    pasted: bool,
    resume_id: bool,
}

impl Scratch {
    fn unsent(&self) -> bool {
        !self.text.is_empty() || self.overflow
    }
}

struct Recall {
    original: Scratch,
    // Distance from the newest history entry, counting that entry as one.
    depth: usize,
}

struct Stashed {
    prompt: Scratch,
    recall: Option<Recall>,
}

impl Stashed {
    fn bytes(&self) -> usize {
        self.prompt.text.len() + self.recall.as_ref().map_or(0, |r| r.original.text.len())
    }
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one prompt and recall scratch, plus history and stash each capped at 32 entries and 128 KiB per slot"
)]
pub(super) struct Draft {
    pub(super) text: Vec<u8>,
    pub(super) caret: usize,
    pub(super) anchor: Option<(u64, usize)>,
    history: Vec<Vec<u8>>,
    recall: Option<Recall>,
    stash: Vec<Stashed>,
    pub(super) pasted: bool,
    pub(super) resume_id: bool,
    pub(super) overflow: bool,
    pub(super) auto: bool,
    pub(super) legacy_name: String,
    // Local IDs only. Never keep inactive transcript bodies or styles.
    pub(super) fold_exceptions: Vec<u64>,
    /// Calls opened or closed against the pane's setting, by local ID.
    pub(super) open_calls: Vec<u64>,
    pub(super) selection: Option<u64>,
    take: Option<Take>,
}
impl Draft {
    pub(super) fn listening(&self) -> bool {
        self.take.is_some()
    }
    pub(super) fn after_speech(&self) -> AfterSpeech {
        self.take.as_ref().map_or(AfterSpeech::Review, |t| t.after)
    }
    pub(super) fn set_after_speech(&mut self, after: AfterSpeech) {
        if let Some(take) = &mut self.take {
            take.after = after;
        }
    }
    pub(super) fn listen(&mut self) {
        self.take = Some(Take {
            end: self.caret,
            pasted: self.pasted,
            ..Default::default()
        });
    }
    fn changed(&mut self, from: usize, to: usize, inserted: usize) {
        if let Some(t) = &mut self.take {
            t.edit(from, to, inserted)
        }
    }
    #[expect(
        clippy::disallowed_types,
        reason = "move the latest bounded helper snapshot into the editor"
    )]
    pub(super) fn recognise(&mut self, text: String) -> Result<usize, &'static str> {
        let take = self.take.as_mut().ok_or("Dictation no longer active")?;
        let start = take.end - take.tail;
        let rest = take.suffix(&text);
        if self.text.len() - take.tail + rest.len() > PROMPT {
            return Err("Dictation exceeds remaining draft space");
        }
        let same = self.text[start..take.end]
            .iter()
            .zip(rest.bytes())
            .take_while(|(a, b)| **a == *b)
            .count();
        let unchanged = rest.floor_char_boundary(same);
        self.text
            .splice(start + unchanged..take.end, rest.bytes().skip(unchanged));
        if self.caret >= take.end {
            self.caret = self.caret - take.tail + rest.len()
        } else if self.caret > start + unchanged {
            self.caret = start + unchanged
        }
        take.tail = rest.len();
        take.end = start + take.tail;
        take.previous = text;
        self.pasted = true;
        self.resume_id = false;
        Ok(start + unchanged)
    }
    pub(super) fn stop_listening(&mut self, cancel: bool) -> bool {
        let Some(t) = self.take.take() else {
            return false;
        };
        if cancel && !t.touched {
            let start = t.end - t.tail;
            self.text.drain(start..t.end);
            if self.caret > start {
                self.caret = self.caret.saturating_sub(t.tail).max(start)
            }
            self.pasted = t.pasted;
        }
        t.touched
    }

    fn take_prompt(&mut self) -> Scratch {
        Scratch {
            text: std::mem::take(&mut self.text),
            caret: std::mem::take(&mut self.caret),
            overflow: std::mem::take(&mut self.overflow),
            pasted: std::mem::take(&mut self.pasted),
            resume_id: std::mem::take(&mut self.resume_id),
        }
    }

    fn restore(&mut self, prompt: Scratch) {
        self.text = prompt.text;
        self.caret = prompt.caret;
        self.overflow = prompt.overflow;
        self.pasted = prompt.pasted;
        self.resume_id = prompt.resume_id;
    }

    pub(super) fn unsent(&self) -> bool {
        !self.text.is_empty()
            || self.overflow
            || !self.stash.is_empty()
            || self.recall.as_ref().is_some_and(|r| r.original.unsent())
    }

    /// Replace a typed command or prefill an empty editor after a stash.
    pub(super) fn replace_command(&mut self, prefix: &str) -> bool {
        if self.listening() || self.overflow || self.pasted || prefix.len() > PROMPT {
            return false;
        }
        self.text.clear();
        self.text.extend_from_slice(prefix.as_bytes());
        self.caret = self.text.len();
        self.resume_id = false;
        true
    }

    pub(super) fn stash_len(&self) -> usize {
        self.stash.len()
    }

    pub(super) fn stash(&mut self) -> &'static str {
        if self.listening() {
            return "Finish dictation before stashing";
        }
        if self.text.is_empty() && !self.overflow {
            if !self.unsent() {
                return "No stashed prompts";
            }
            self.accepted();
            return "Prompt restored";
        }
        let used = self.stash.iter().map(Stashed::bytes).sum::<usize>()
            + self.text.len()
            + self.recall.as_ref().map_or(0, |r| r.original.text.len());
        if self.stash.len() >= MAX_STASH || used > PROMPT {
            return "Stash full · draft unchanged";
        }
        // A heavily edited prompt can retain far more capacity than its text.
        self.text.shrink_to_fit();
        let saved = Stashed {
            prompt: self.take_prompt(),
            recall: self.recall.take(),
        };
        self.stash.push(saved);
        "Prompt stashed · Ctrl-S on empty to restore"
    }

    // An interrupted history search takes priority over an older stash.
    pub(super) fn accepted(&mut self) {
        if let Some(r) = self.recall.take()
            && r.original.unsent()
        {
            self.restore(r.original);
        } else if let Some(saved) = self.stash.pop() {
            self.restore(saved.prompt);
            self.recall = saved.recall;
        } else {
            self.restore(Scratch::default());
        }
    }

    pub(super) fn remember(&mut self) {
        let mut sent = std::mem::take(&mut self.text);
        if self.history.last() != Some(&sent) {
            while self.history.len() >= 32
                || self.history.iter().map(|s| s.len()).sum::<usize>() + sent.len() > PROMPT
            {
                self.history.remove(0);
            }
            sent.shrink_to_fit();
            self.history.push(sent);
            // A suspended recall must keep pointing at the same entry. If
            // evicted, Ctrl-T advances to the oldest surviving entry.
            for saved in &mut self.stash {
                if let Some(r) = &mut saved.recall {
                    r.depth = (r.depth + 1).min(self.history.len() + 1);
                }
            }
        }
        self.accepted();
    }

    fn recall(&mut self, older: bool) {
        let depth = self.recall.as_ref().map_or(0, |r| r.depth);
        if older && depth < self.history.len() {
            if let Some(r) = &mut self.recall {
                r.depth += 1;
            } else {
                self.text.shrink_to_fit();
                self.recall = Some(Recall {
                    original: self.take_prompt(),
                    depth: 1,
                });
            }
        } else if !older && depth > 0 {
            if depth == 1 {
                let original = self.recall.take().unwrap().original;
                self.restore(original);
                return;
            }
            self.recall.as_mut().unwrap().depth -= 1;
        } else {
            return;
        }
        let depth = self.recall.as_ref().unwrap().depth;
        self.text
            .clone_from(&self.history[self.history.len() - depth]);
        self.caret = self.text.len();
        self.overflow = false;
        self.pasted = true;
        self.resume_id = false;
    }

    /// Locate the insertion point in the painted line, before the extra EOF
    /// space. Use QAT hits so tabs, styles and wide glyphs share paint rules.
    pub(super) fn cursor(line: &Line<'_>, offset: usize, width: usize) -> (usize, usize) {
        let mut row = line.row(offset);
        // QAT associates a hard break with the following row. The caret on
        // that LF still belongs at the end of the row being edited.
        if row > 0
            && line.offset(row) == offset
            && line.hit(row, 0).is_none_or(|r| r.start > offset)
        {
            row -= 1;
        }
        let mut lo = 0;
        let mut hi = width.saturating_sub(1);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if line.hit(row, mid).is_some_and(|r| r.end <= offset) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        (row, lo)
    }

    pub(super) fn vertical(&mut self, down: bool) {
        let line_start = |pos| {
            self.text[..pos]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |n| n + 1)
        };
        let line_end = |pos| {
            self.text[pos..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(self.text.len(), |n| n + pos)
        };
        let start = line_start(self.caret);
        let column = self.text[start..self.caret]
            .iter()
            .filter(|b| **b & 0xc0 != 0x80)
            .count();
        let to = if down {
            let end = line_end(self.caret);
            if end == self.text.len() {
                return;
            }
            end + 1
        } else {
            if start == 0 {
                return;
            }
            line_start(start - 1)
        };
        let end = line_end(to);
        self.caret = (to..end)
            .filter(|i| self.text[*i] & 0xc0 != 0x80)
            .nth(column)
            .unwrap_or(end);
    }

    fn previous(&self) -> usize {
        let mut i = self.caret.saturating_sub(1);
        while i > 0 && self.text[i] & 0xc0 == 0x80 {
            i -= 1
        }
        i
    }
    fn next(&self) -> usize {
        let mut i = (self.caret + 1).min(self.text.len());
        while i < self.text.len() && self.text[i] & 0xc0 == 0x80 {
            i += 1
        }
        i
    }
    // A word is a run of non-whitespace. Keep punctuation, combining marks
    // and emoji sequences with their neighbours, and cross hard breaks.
    fn word_left(&self) -> usize {
        let Ok(before) = std::str::from_utf8(&self.text[..self.caret]) else {
            return self.caret;
        };
        before
            .trim_end()
            .trim_end_matches(|c: char| !c.is_whitespace())
            .len()
    }

    fn word_right(&self) -> usize {
        let Ok(after) = std::str::from_utf8(&self.text[self.caret..]) else {
            return self.caret;
        };
        self.text.len()
            - after
                .trim_start()
                .trim_start_matches(|c: char| !c.is_whitespace())
                .len()
    }

    pub(super) fn select_key(
        &mut self,
        selection: &mut selection::Selection,
        input: Input,
    ) -> bool {
        if input == Input::Byte(0) {
            self.caret = self.text.len();
            selection.span(0, self.caret);
            return true;
        }
        let range = selection.draft(&self.text);
        if let Input::Key(
            k @ (Key::Left | Key::Right | Key::Home | Key::End | Key::Up | Key::Down),
            mods,
        ) = input
            && (mods == Mods::SHIFT
                || (matches!(k, Key::Left | Key::Right) && mods == Mods::SHIFT.union(Mods::ALT)))
        {
            let anchor = range.map_or(self.caret, |r| {
                if r.start == self.caret {
                    r.end
                } else {
                    r.start
                }
            });
            match k {
                Key::Up | Key::Down => self.vertical(k == Key::Down),
                Key::End => self.caret = self.text.len(),
                _ if mods.contains(Mods::ALT) => self.edit(Input::Key(k, Mods::ALT)),
                _ => self.edit(Input::Key(k, Mods::NONE)),
            }
            selection.span(anchor, self.caret);
            return true;
        }
        if let Some(range) = range {
            match input {
                Input::Key(k @ (Key::Left | Key::Right), Mods::NONE) => {
                    self.caret = if k == Key::Left {
                        range.start
                    } else {
                        range.end
                    };
                    selection.clear_draft();
                    return true;
                }
                Input::Byte(8 | 15 | 32..=255)
                | Input::Key(Key::Delete, _)
                | BACKSPACE_WORD
                | Input::PasteStart => {
                    self.caret = range.start;
                    self.changed(range.start, range.end, 0);
                    self.text.drain(range);
                    selection.clear_draft();
                    if matches!(
                        input,
                        Input::Byte(8 | 127) | Input::Key(Key::Delete, _) | BACKSPACE_WORD
                    ) {
                        if self.text.is_empty() {
                            self.pasted = false;
                            self.resume_id = false;
                        }
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }
    pub(super) fn edit(&mut self, input: Input) {
        match input {
            Input::Key(Key::Left, Mods::ALT) => self.caret = self.word_left(),
            Input::Key(Key::Right, Mods::ALT) => self.caret = self.word_right(),
            Input::Key(Key::Left, _) => self.caret = self.previous(),
            Input::Key(Key::Right, _) => self.caret = self.next(),
            Input::Key(Key::Home, _) | Input::Byte(1) => self.caret = 0,
            Input::Byte(5) => self.caret = self.text.len(),
            Input::Byte(18 | 20) if self.listening() => {}
            Input::Byte(18) => self.recall(true),
            Input::Byte(20) => self.recall(false),
            Input::Byte(21) => {
                self.recall = None;
                self.changed(0, self.text.len(), 0);
                self.restore(Scratch::default());
            }
            Input::Byte(8 | 127) | BACKSPACE_WORD | Input::Key(Key::Delete, _) => {
                let to = match input {
                    BACKSPACE_WORD => self.word_left(),
                    Input::Key(Key::Delete, Mods::ALT) => self.word_right(),
                    Input::Key(Key::Delete, _) => self.next(),
                    _ => self.previous(),
                };
                if to != self.caret {
                    let start = self.caret.min(to);
                    let end = self.caret.max(to);
                    self.changed(start, end, 0);
                    self.text.drain(start..end);
                    self.caret = start;
                }
            }
            Input::PasteStart => {
                // Pasting an ID after an explicitly typed /resume is useful.
                // Never execute approvals supplied through a paste.
                self.resume_id =
                    !self.pasted && self.text == b"/resume " && self.caret == self.text.len();
                self.pasted = true;
            }
            Input::Pasted(13) => self.insert(b'\n'),
            Input::Byte(15) => self.insert(b'\n'),
            Input::Byte(b @ 32..=255) | Input::Pasted(b @ (32..=255 | 9 | 10)) => self.insert(b),
            _ => {}
        }
        if self.text.is_empty() && input != Input::PasteStart {
            self.pasted = false;
            self.resume_id = false;
        }
    }
    fn insert(&mut self, b: u8) {
        if self.text.len() == PROMPT {
            self.overflow = true;
            return;
        }
        self.changed(self.caret, self.caret, 1);
        self.text.insert(self.caret, b);
        self.caret += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_edits_cross_lines_without_splitting_unicode_or_overdeleting_selection() {
        let mut d = Draft::default();
        type_text(&mut d, "cafe\u{301}  東京");
        d.edit(Input::Byte(15));
        type_text(&mut d, "  🐦\u{200d}🔥\u{3000}end");
        let left = Input::Key(Key::Left, Mods::ALT);
        let right = Input::Key(Key::Right, Mods::ALT);
        d.edit(left);
        d.edit(left);
        assert_eq!(&d.text[d.caret..], "🐦\u{200d}🔥\u{3000}end".as_bytes());
        d.edit(BACKSPACE_WORD);
        assert_eq!(d.text, "cafe\u{301}  🐦\u{200d}🔥\u{3000}end".as_bytes());
        d.edit(left);
        assert_eq!(d.caret, 0);
        d.edit(BACKSPACE_WORD);
        d.edit(Input::Byte(127));
        d.edit(right);
        assert_eq!(d.caret, "cafe\u{301}".len());
        let mut selection = selection::Selection::default();
        assert!(d.select_key(
            &mut selection,
            Input::Key(Key::Right, Mods::ALT.union(Mods::SHIFT))
        ));
        assert!(d.select_key(&mut selection, BACKSPACE_WORD));
        assert_eq!(d.text, "cafe\u{301}\u{3000}end".as_bytes());
        d.edit(Input::Key(Key::Delete, Mods::ALT));
        assert_eq!(d.text, "cafe\u{301}".as_bytes());
    }

    #[test]
    fn streamed_revisions_follow_the_insertion_and_keep_the_caret() {
        let mut d = Draft::default();
        type_text(&mut d, "<>");
        d.caret = 1;
        d.listen();
        d.recognise("A 🐦".into()).unwrap();
        d.recognise("A 🪶".into()).unwrap();
        assert_eq!(d.text, "<A 🪶>".as_bytes());
        d.caret = 0;
        type_text(&mut d, "!");
        d.recognise("A 🪶 lands".into()).unwrap();
        assert_eq!(d.text, "!<A 🪶 lands>".as_bytes());
        assert_eq!(d.caret, 1);
        d.caret = 3;
        d.edit(Input::Byte(127));
        type_text(&mut d, "One");
        d.recognise("A 🪶 lands gently".into()).unwrap();
        assert_eq!(d.text, "!<One 🪶 lands gently>".as_bytes());
        assert_eq!(d.caret, 5);
        assert!(d.stop_listening(true));
        assert_eq!(d.text, "!<One 🪶 lands gently>".as_bytes());
    }

    #[test]
    fn cancelled_partial_and_capacity_preserve_original() {
        let mut d = Draft::default();
        type_text(&mut d, "ok");
        d.listen();
        d.recognise(" preview".into()).unwrap();
        assert!(d.recognise("x".repeat(PROMPT)).is_err());
        assert_eq!(d.text, b"ok preview");
        assert!(!d.stop_listening(true));
        assert_eq!(d.text, b"ok");
        assert_eq!(d.caret, 2);
        assert!(!d.pasted);
    }
    fn type_text(d: &mut Draft, text: &str) {
        for b in text.bytes() {
            d.edit(Input::Byte(b));
        }
    }

    #[test]
    fn each_success_restores_one_prompt_and_empty_stash_key_pops() {
        let mut d = Draft::default();
        type_text(&mut d, "one");
        d.edit(Input::Byte(1));
        d.stash();
        assert!(d.unsent());
        assert!(d.text.is_empty());
        type_text(&mut d, "two");
        d.stash();
        type_text(&mut d, "three");
        d.remember();
        assert_eq!(d.text, b"two");
        assert_eq!(d.caret, 3);
        assert_eq!(d.stash_len(), 1);
        d.edit(Input::Byte(21));
        assert!(d.unsent());
        d.stash();
        assert_eq!(d.text, b"one");
        assert_eq!(d.caret, 0);
        d.stash();
        type_text(&mut d, "/go 2");
        d.accepted();
        assert_eq!(d.text, b"one");
        d.edit(Input::Byte(21));
        assert!(!d.unsent());
        d.edit(Input::Byte(18));
        assert_eq!(d.text, b"three");
    }

    #[test]
    fn recall_and_its_original_draft_survive_an_intervening_send() {
        let mut d = Draft::default();
        for text in ["first", "second"] {
            type_text(&mut d, text);
            d.remember();
        }
        type_text(&mut d, "/resume ");
        d.edit(Input::PasteStart);
        d.edit(Input::Pasted(b'x'));
        d.edit(Input::Key(Key::Left, Mods::NONE));
        d.edit(Input::Byte(18));
        d.edit(Input::Byte(18));
        type_text(&mut d, "!");
        d.stash();
        type_text(&mut d, "third");
        d.remember();
        assert_eq!(d.text, b"first!");
        assert!(d.pasted && !d.resume_id);
        d.edit(Input::Byte(20));
        assert_eq!(d.text, b"second");
        d.edit(Input::Byte(20));
        assert_eq!(d.text, b"third");
        d.edit(Input::Byte(20));
        assert_eq!(d.text, b"/resume x");
        assert_eq!(d.caret, 8);
        assert!(d.pasted && d.resume_id);
    }

    #[test]
    fn overflow_is_preserved_and_byte_limit_never_evicts() {
        let mut d = Draft::default();
        d.text.resize(PROMPT, b'x');
        d.caret = PROMPT;
        d.edit(Input::Pasted(b'!'));
        d.stash();
        assert!(!d.overflow);
        type_text(&mut d, "y");
        d.stash();
        assert_eq!(d.text, b"y");
        assert_eq!(d.caret, 1);
        assert_eq!(d.stash_len(), 1);
        d.edit(Input::Byte(21));
        d.stash();
        assert!(d.overflow);
        assert_eq!(d.text.len(), PROMPT);
        assert_eq!(d.caret, PROMPT);
    }

    #[test]
    fn count_limit_preserves_both_active_and_oldest_draft() {
        let mut d = Draft::default();
        for byte in b'A'..b'A' + 32 {
            d.edit(Input::Byte(byte));
            d.stash();
        }
        type_text(&mut d, "keep");
        d.stash();
        assert_eq!(d.text, b"keep");
        for byte in (b'A'..b'A' + 32).rev() {
            d.accepted();
            assert_eq!(d.text, [byte]);
        }
        assert_eq!(d.stash_len(), 0);
    }

    #[test]
    fn pasted_prefix_stays_literal_after_another_paste_and_stash() {
        let mut d = Draft::default();
        d.edit(Input::PasteStart);
        for b in b"/resume " {
            d.edit(Input::Pasted(*b));
        }
        d.edit(Input::PasteStart);
        d.edit(Input::Pasted(b'x'));
        assert!(!d.replace_command("/resume y"));
        d.stash();
        assert!(d.replace_command("/name "));
        assert_eq!(d.caret, 6);
        d.accepted();
        assert_eq!(d.text, b"/resume x");
        assert!(d.pasted && !d.resume_id);
    }

    #[test]
    fn suspended_recall_counts_its_original_in_the_stash_budget() {
        let mut d = Draft::default();
        type_text(&mut d, "hi");
        d.remember();
        d.text.resize(PROMPT - 1, b'x');
        d.edit(Input::Byte(18));
        d.stash();
        assert_eq!(d.stash_len(), 0);
        assert_eq!(d.text, b"hi");
        d.edit(Input::Byte(20));
        assert_eq!(d.text.len(), PROMPT - 1);
    }

    #[test]
    fn suspended_recall_survives_history_eviction() {
        let mut d = Draft::default();
        type_text(&mut d, "hello");
        d.remember();
        type_text(&mut d, "pending");
        d.edit(Input::Byte(18));
        d.stash();
        d.text.resize(PROMPT, b'x');
        d.remember();
        assert_eq!(d.text, b"hello");
        d.edit(Input::Byte(20));
        assert_eq!(d.text.len(), PROMPT);
        d.edit(Input::Byte(20));
        assert_eq!(d.text, b"pending");
    }

    #[test]
    fn cursor_follows_painted_cells_across_wraps_and_hard_breaks() {
        let bytes = "abc界e\u{301}\n\n\tZ ".as_bytes();
        let line = Line::plain(bytes, 4, Label::Off).with_breaks();
        for (at, expected) in [
            (0, (0, 0)),
            (2, (0, 2)),
            (3, (1, 0)),
            (6, (1, 2)),
            (9, (1, 3)),
            (10, (2, 0)),
            (11, (3, 0)),
            (12, (4, 0)),
            (13, (4, 1)),
        ] {
            assert_eq!(Draft::cursor(&line, at, 4), expected, "offset {at}");
        }
        let line = Line::new(b"\x1b[0;1mabcd\x1b[0m ", 4, Label::Off).with_breaks();
        assert_eq!(Draft::cursor(&line, 8, 4), (0, 2));
        assert_eq!(Draft::cursor(&line, 14, 4), (1, 0));
    }
}
