//! Bounded records passed between provider adapters and the host.
use crate::{
    json::{Json, quote},
    wire,
};
use std::{fmt::Write as _, sync::mpsc::SyncSender};
#[expect(clippy::disallowed_types, reason = "hold one decoded provider page")]
pub struct Page {
    pub rows: String,
    pub next: String,
    /// The text of the page's last row is this page of a file. `rows` ends
    /// with that row opened by [`open`]. Whoever writes the page reads the
    /// text then, so it is never held.
    pub last: Option<crate::source::Source>,
}

impl Page {
    /// Write the rows. Text kept in a file passes through one buffer on
    /// the stack, a page of it at a time.
    pub fn write(&self, out: &mut impl std::io::Write) -> std::io::Result<()> {
        out.write_all(self.rows.as_bytes())?;
        let Some(source) = &self.last else {
            return Ok(());
        };
        let mut buffer = [0; (crate::source::PAGE + crate::source::LOOK) as usize];
        match source.read_into(&mut buffer) {
            Ok(text) => crate::json::quote_to(out, &text)?,
            Err(error) => crate::json::quote_to(out, &source.notice(&error))?,
        }
        out.write_all(b"}\n")
    }
}
#[expect(
    clippy::disallowed_types,
    reason = "one page or error per outstanding request"
)]
pub type PageSender = SyncSender<Result<Page, String>>;

#[expect(
    clippy::disallowed_types,
    reason = "append one item to its provider page"
)]
pub fn row(out: &mut String, thread: &str, turn: &str, id: &str, kind: &str, text: &str) {
    open(out, thread, turn, id, kind);
    crate::json::quote_into(out, text);
    out.push_str("}\n");
}

/// Begin a row and leave its text to follow.
#[expect(
    clippy::disallowed_types,
    reason = "append one item to its provider page"
)]
pub fn open(out: &mut String, thread: &str, turn: &str, id: &str, kind: &str) {
    let _ = write!(
        out,
        r#"{{"thread":{},"turn":{},"id":{},"kind":{},"text":"#,
        quote(thread),
        quote(turn),
        quote(id),
        quote(kind),
    );
}
pub mod activity;
pub mod catalog;

pub mod sessions;
