//! Ctrl-G temporarily borrows the composer. Its bytes never become a prompt.
use super::*;
mod review;
pub(super) use review::Review;

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one request ID and a bounded temporary editor per pane"
)]
pub(super) struct Reply {
    pub token: String,
    pub editor: Draft,
    pub review: Option<Review>,
}

impl View {
    #[expect(
        clippy::disallowed_macros,
        reason = "bounded request and recipient labels"
    )]
    pub(super) fn draw_review(
        &mut self,
        rows: &mut impl RowSink,
        w: usize,
        h: usize,
        focus: bool,
    ) -> io::Result<bool> {
        let Some(r) = &mut self.reply else {
            return Ok(false);
        };
        if self.closed || self.question == "0" || self.question != r.token || r.editor.unsent() {
            return Ok(false);
        }
        if r.review.is_none() {
            r.review = Review::current(&self.messages, &r.token, &self.endpoint.cwd);
        }
        let Some(review) = &mut r.review else {
            return Ok(false);
        };
        let agent = self.meta[self.slot - 1].recipient(&self.default_agent);
        let provider = self.provider.split_whitespace().next().unwrap_or("");
        field(
            rows,
            0,
            w,
            GOLD,
            &format!(
                " #{0} {agent} · {provider} · Request {1} waiting",
                self.slot, r.token
            ),
        )?;
        review.paint(rows, w, h - 3)?;
        field(
            rows,
            h - 2,
            w,
            GOLD,
            if self.notice.is_empty() {
                review.prompt()
            } else {
                &self.notice
            },
        )?;
        self.pointer.bar = if focus {
            review.bar(w)
        } else {
            "  F7 focus   F6 layout"
        };
        field(rows, h - 1, w, TEAL, self.pointer.bar)?;
        Ok(true)
    }

    pub(super) fn review_mouse(
        &self,
        row: usize,
        col: usize,
        wheel: isize,
        left: bool,
    ) -> Option<Input> {
        let review = self.reply.as_ref()?.review.as_ref()?;
        if wheel != 0 {
            return Some(Input::Key(
                if wheel > 0 { Key::Down } else { Key::Up },
                Mods::NONE,
            ));
        }
        if left && row == self.pointer.h && self.pointer.bar.starts_with("A Allow") {
            return review.point(col, self.pointer.bar);
        }
        None
    }

    #[expect(
        clippy::disallowed_macros,
        reason = "one trusted decision and its original request number"
    )]
    pub(super) fn reply_key(&mut self, input: Input) -> bool {
        let current = self.reply.as_mut().unwrap();
        let d = &mut current.editor;
        if let Some(review) = &mut current.review
            && !d.unsent()
            && !d.pasted
            && !self.closed
            && current.token == self.question
        {
            if matches!(input, Input::Byte(10 | 13)) {
                if let Some(op) = review.take() {
                    let arg = format!("{op} {}", current.token);
                    if self.command("answer", &arg) {
                        self.reply = None;
                    }
                }
                return true;
            }
            if review.key(input) {
                return true;
            }
            if input == Input::Byte(25) {
                self.start_job(Task::Copy, "");
                return true;
            }
        }
        match input {
            Input::Key(Key::Escape, _) => self.reply = None,
            Input::Byte(7) if !d.unsent() => {
                self.reply = None;
                return false;
            }
            Input::Byte(10 | 13) => self.submit_reply(),
            Input::Key(Key::PageUp | Key::PageDown, _) => return false,
            Input::Key(Key::End, _) => {
                d.anchor = None;
                d.caret = d.text.len();
            }
            _ => d.edit(input),
        }
        true
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "one bounded reply across the host request"
    )]
    fn submit_reply(&mut self) {
        let current = self.reply.as_ref().unwrap();
        let d = &current.editor;
        if self.closed || current.token != self.question || self.question == "0" {
            self.notice = "Request closed · No reply sent · Esc back".into();
            return;
        }
        if d.overflow || d.pasted {
            self.notice = "Type the reply directly · Ctrl-U to clear".into();
            return;
        }
        let Ok(text) = std::str::from_utf8(&d.text) else {
            self.notice = "Invalid UTF-8 in reply".into();
            return;
        };
        let Some(arg) = text.strip_prefix('/') else {
            self.notice = "Use /allow, /deny or /answer with the request number".into();
            return;
        };
        if arg.split_whitespace().nth(1) != Some(&current.token) {
            self.notice = "Use the displayed request number".into();
            return;
        }
        let arg = arg.to_owned();
        if self.command("answer", &arg) {
            self.reply = None;
        }
    }
}
