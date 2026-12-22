//! Private replies from `roost --pin … touchstone SLOT -`.
use std::{
    io::{self, Read},
    thread::JoinHandle,
};

// One provider control line (providers/transport.rs::MAX_LINE), including
// its newline. JSON decoding cannot grow it, but wire::safe can turn one
// DEL byte into three UTF-8 bytes. The CLI adds one newline in place of
// the discarded framing. Neither the draft nor device page limit applies.
const MAX_REPLY: u64 = 3 * (16 << 20);

#[expect(
    clippy::disallowed_types,
    reason = "one provider reply after terminal sanitization"
)]
pub(super) fn read(output: impl Read, written: JoinHandle<io::Result<()>>) -> io::Result<String> {
    let mut text = String::new();
    let n = output.take(MAX_REPLY + 1).read_to_string(&mut text)?;
    if n as u64 > MAX_REPLY {
        return Err(io::Error::other("Touchstone reply too large"));
    }
    // A clipped receipt can still look like a complete revision ID.
    // Check the CLI's writeln! and the request pipe before reporting success.
    // Join only on this worker, after draining stdout, never in Job::check.
    if !text.ends_with('\n') || !matches!(written.join(), Ok(Ok(()))) {
        return Err(io::Error::other(
            "Touchstone unconfirmed · check history before retrying",
        ));
    }
    Ok(text)
}

// The composer retires a submitted draft on this prefix. Require the
// binding, Markdown revision and path, not just a plausible first line.
pub(super) fn clipped_comment(reply: &str) -> bool {
    let Some(receipt) = reply.strip_prefix("Comment saved ") else {
        return false;
    };
    let id = |s: &str| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let mut fields = receipt.splitn(3, '\n');
    !fields.next().is_some_and(id)
        || !fields
            .next()
            .and_then(|s| s.strip_prefix("Markdown "))
            .is_some_and(id)
        || fields.next().is_none_or(|path| path.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    const ID: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn success_needs_both_pipes() {
        let saved = b"Saved 0123456789abcdef0123456789abcdef01234567\n";
        let broken = thread::spawn(|| Err(io::ErrorKind::BrokenPipe.into()));
        assert!(read(&saved[..], broken).is_err());
        for clipped in [
            &saved[..saved.len() - 1],
            &b"Touchstones \xc2\xb7 Comment search\npartial"[..],
            &b"\xff\n"[..],
        ] {
            assert!(read(clipped, thread::spawn(|| Ok(()))).is_err());
        }
        let reply = read(&saved[..], thread::spawn(|| Ok(()))).unwrap();
        assert_eq!(reply.as_bytes(), saved);
    }

    #[test]
    #[expect(clippy::disallowed_macros, reason = "two bounded helper fixtures")]
    fn escaped_full_note_and_large_lookup_arrive_intact() {
        let text = r"\u0061".repeat(crate::model::PROMPT);
        let note = format!("{{\"revision\":\"{ID}\",\"text\":\"{text}\"}}\n");
        let rows = format!("{ID}  pinned  Comment\n").repeat(40_000);
        let lookup = format!("Touchstones · Comments on selection\n{rows}\n");
        for reply in [note, lookup] {
            assert_eq!(
                read(reply.as_bytes(), thread::spawn(|| Ok(()))).unwrap(),
                reply
            );
        }
    }

    #[test]
    fn oversized_output_stops_at_one_extra_byte_and_never_returns_a_prefix() {
        let mut output = io::repeat(b'\n').take(MAX_REPLY + 9);
        assert!(read(&mut output, thread::spawn(|| Ok(()))).is_err());
        assert_eq!(output.limit(), 8);
    }

    #[test]
    #[expect(clippy::disallowed_macros, reason = "one small comment receipt")]
    fn a_comment_heading_alone_cannot_retire_a_draft() {
        let header = format!("Comment saved {ID}\nMarkdown {ID}\n");
        for end in "Comment saved ".len()..=header.len() {
            assert!(clipped_comment(&format!("{}\n", &header[..end])));
        }
        assert!(!clipped_comment(&format!("{header}/notes/a b.md\n")));
        assert!(!clipped_comment("Touchstones · Comment search\n"));
    }
}
