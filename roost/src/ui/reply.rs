//! Ctrl-G temporarily borrows the composer. Its bytes never become a prompt.
use super::*;

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one request ID and a bounded temporary editor per pane"
)]
pub(super) struct Reply {
    pub token: String,
    pub editor: Draft,
}

impl View {
    pub(super) fn reply_key(&mut self, input: Input) -> bool {
        let current = self.reply.as_mut().unwrap();
        let d = &mut current.editor;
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
        if current.token != self.question || self.question == "0" {
            self.notice = "Request closed · Esc back".into();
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
        let arg = arg.to_owned();
        if self.command("answer", &arg) {
            self.reply = None;
        }
    }
}
