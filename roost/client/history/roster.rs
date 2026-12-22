//! Every view includes the roster. Ask for changes beyond all item
//! revisions so a background listener never needs a page of messages.
use super::{quote, wait_for_update, wire};
use std::{
    io::{self, Write},
    os::unix::net::UnixStream,
};

#[expect(
    clippy::disallowed_types,
    reason = "one bounded slot summary for comparison with the next"
)]
pub fn roster(mut conn: UnixStream, slot: usize, mut out: impl Write) -> io::Result<()> {
    let mut previous = String::new();
    loop {
        let frame = wire::request(&mut conn, "view", slot, "18446744073709551615/2")?;
        let (next, offline) = summary(&frame)?;
        if next != previous {
            writeln!(out, "{next}")?;
            out.flush()?;
            previous = next;
        }
        if offline || !wait_for_update(&mut conn)? {
            return Ok(());
        }
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "at most one directory page, bounded per-label and per-slot"
)]
fn summary(view: &str) -> io::Result<(String, bool)> {
    use std::fmt::Write;
    let mut records = view.split('\0');
    let offline = records
        .next()
        .and_then(|x| x.split('\t').nth(4))
        .ok_or_else(|| io::Error::other("missing view header"))?;
    let mut result = String::from(r#"{"slots":["#);
    for (i, row) in records.take_while(|r| !r.is_empty()).enumerate() {
        if i >= roost_core::model::SLOTS {
            return Err(io::Error::other("too many slots"));
        }
        let mut fields = row.split('\t');
        let state = fields.next().unwrap_or("");
        let thread = fields.next().unwrap_or("");
        let title = fields
            .nth(1)
            .ok_or_else(|| io::Error::other("missing slot label"))?;
        // A fast completion can come between two ready states. Suppress
        // individual deltas while work is still in progress.
        let revision = if state == "ready" {
            fields
                .nth(2)
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
        } else {
            0
        };
        if i != 0 {
            result.push(',');
        }
        let _ = write!(
            result,
            r#"{{"slot":{},"state":{},"thread":{},"title":{},"revision":{revision}}}"#,
            i + 1,
            quote(wire::token(state)),
            quote(wire::token(thread)),
            quote(&wire::label(title))
        );
    }
    let _ = write!(result, r#"],"offline":{}}}"#, !offline.is_empty());
    Ok((result, !offline.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[expect(
        clippy::disallowed_macros,
        reason = "synthetic views contain at most one row beyond the slot limit"
    )]
    fn summaries_isolate_messages_and_coalesce_deltas() {
        let row = "working\tid\tmodel\tReview \"a\"\tusage\tagent\t13";
        let view = format!("1\t0\tfalse\t0\t\t2\0{row}\0\0private body\0");
        let (data, offline) = summary(&view).unwrap();
        assert!(!offline);
        assert_eq!(
            data,
            r#"{"slots":[{"slot":1,"state":"working","thread":"id","title":"Review \"a\"","revision":0}],"offline":false}"#
        );
        assert_eq!(data, summary(&view.replace("13", "14")).unwrap().0);
        let ready = view.replace("working", "ready");
        assert_ne!(
            summary(&ready).unwrap().0,
            summary(&ready.replace("13", "14")).unwrap().0
        );
        assert!(summary("invalid").is_err());
        assert!(
            summary(&format!(
                "1\t0\tfalse\t0\t\t2\0{}",
                format!("{row}\0").repeat(roost_core::model::SLOTS + 1)
            ))
            .is_err()
        );
    }
}
