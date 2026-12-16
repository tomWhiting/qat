//! Local socket messages are length-prefixed UTF-8. A zero length is a
//! coalesced wake-up, never a partial transcript or a command reply.
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;

// Worst-case replacement of control bytes, 512 item IDs and the full roster.
pub const LIMIT: usize = 2 << 20;

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "reject frames larger than 2 MiB before allocation"
)]
pub fn read(s: &mut UnixStream) -> io::Result<String> {
    let mut len = [0; 4];
    s.read_exact(&mut len)?;
    let n = u32::from_be_bytes(len) as usize;
    if n > LIMIT {
        return Err(io::Error::other("oversize frame"));
    }
    let mut data = vec![0; n];
    s.read_exact(&mut data)?;
    String::from_utf8(data).map_err(io::Error::other)
}
pub fn write(mut s: &UnixStream, data: &str) -> io::Result<()> {
    if data.len() > LIMIT {
        return Err(io::Error::other("oversize frame"));
    }
    s.write_all(&(data.len() as u32).to_be_bytes())?;
    s.write_all(data.as_bytes())
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one outstanding request and one reply per client"
)]
pub fn request(s: &mut UnixStream, op: &str, slot: usize, arg: &str) -> io::Result<String> {
    write(s, &format!("{op}\t{slot}\t{arg}"))?;
    loop {
        let reply = read(s)?;
        if reply.is_empty() {
            continue;
        }
        if let Some(error) = reply.strip_prefix('!') {
            return Err(io::Error::other(safe(error)));
        }
        return Ok(reply);
    }
}
#[expect(
    clippy::disallowed_types,
    reason = "sanitize bounded frame text before terminal display"
)]
pub fn safe(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() && !matches!(c, '\n' | '\t') {
                '�'
            } else {
                c
            }
        })
        .collect()
}
#[expect(
    clippy::disallowed_types,
    reason = "at most 64 Unicode scalars per label"
)]
pub fn label(text: &str) -> String {
    text.chars()
        .take(64)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Identifiers have separate protocol bounds. Never shorten one into a
/// different provider ID when round-tripping a branch or a data event.
pub fn token(text: &str) -> &str {
    if text.len() <= 256 && !text.chars().any(char::is_control) {
        text
    } else {
        ""
    }
}
