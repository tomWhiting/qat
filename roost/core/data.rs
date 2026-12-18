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
    let _ = writeln!(
        out,
        r#"{{"thread":{},"turn":{},"id":{},"kind":{},"text":{}}}"#,
        quote(thread),
        quote(turn),
        quote(id),
        quote(kind),
        quote(text)
    );
}
pub mod activity;
pub mod catalog;

pub mod sessions;
