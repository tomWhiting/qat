//! Compare complete rendered rows on the alternate screen.
//!
//! Keep two bounded images and swap their roles after a successful flush.
//! Larger frames bypass the cache and stream a complete repaint instead.

use std::io::{self, Write};

const BYTES: usize = 16 * 1024;
const ROWS: usize = 256;
const CLEAR: &[u8] = b"\x1b[H\x1b[2J";
const ERASE: &[u8] = b"\x1b[2K";

/// Last confirmed screen and staging buffer. No storage grows with input.
#[derive(Default)]
pub struct Screen {
    images: [Image; 2],
    active: usize,
    height: usize,
}

impl Screen {
    /// Force a complete repaint after a resize, resume or external change.
    pub const fn invalidate(&mut self) {
        self.height = 0;
    }

    /// Collect one ordered frame ending with the status row at `height`.
    ///
    /// Use [`Frame::finish`] to publish it. Dropping it without finishing
    /// invalidates the old image, including after a partial write.
    pub const fn begin<'a, W: Write>(
        &'a mut self,
        output: &'a mut W,
        height: usize,
    ) -> Frame<'a, W> {
        let reusable = self.height == height;
        self.invalidate();
        Frame {
            screen: self,
            output,
            height,
            reusable,
            len: 0,
            stream: None,
            failed: false,
        }
    }
}

/// A write transaction for [`Screen`]. Supply the trusted row-addressed
/// output of [`crate::rows::Line::paint`] followed by the status line.
pub struct Frame<'a, W> {
    screen: &'a mut Screen,
    output: &'a mut W,
    height: usize,
    reusable: bool,
    len: usize,
    stream: Option<Stream>,
    failed: bool,
}

impl<W: Write> Frame<'_, W> {
    /// Publish changes, always writing the entire status row last.
    ///
    /// # Errors
    /// Propagates device failures. Rejects a missing status row, attempts
    /// to commit after an earlier write error, and out-of-order addresses
    /// in buffered frames. Streaming fallback trusts renderer ordering.
    pub fn finish(self) -> io::Result<()> {
        if self.failed || self.height == 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if let Some(stream) = self.stream {
            if !stream.sent {
                return Err(io::ErrorKind::InvalidData.into());
            }
            return self.output.flush();
        }

        if self.len == 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let next = self.screen.active ^ 1;
        self.screen.images[next].index(self.len, self.height)?;
        let image = &self.screen.images[next];
        let body = self.height - 1;
        if self.reusable {
            image.update(self.output, &self.screen.images[self.screen.active], body)?;
        } else {
            self.output.write_all(CLEAR)?;
            self.output.write_all(&image.data[..image.status])?;
        }
        image.replace(self.output, body)?;
        self.output.flush()?;
        self.screen.active = next;
        self.screen.height = self.height;
        Ok(())
    }

    fn append(&mut self, bytes: &[u8], flush: bool) -> io::Result<()> {
        if self.failed || self.height == 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let data = &mut self.screen.images[self.screen.active ^ 1].data;
        if self.stream.is_none() {
            if !flush && self.height <= ROWS && bytes.len() <= BYTES - self.len {
                data[self.len..self.len + bytes.len()].copy_from_slice(bytes);
                self.len += bytes.len();
                return Ok(());
            }
            let mut stream = Stream::new(self.height)?;
            self.output.write_all(CLEAR)?;
            stream.send(self.output, &data[..self.len])?;
            self.stream = Some(stream);
        }
        if let Some(stream) = &mut self.stream {
            stream.send(self.output, bytes)?;
        }
        if flush {
            self.output.flush()?;
        }
        Ok(())
    }
}

impl<W: Write> Write for Frame<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let result = self.append(bytes, false);
        self.failed = result.is_err();
        result.map(|()| bytes.len())
    }

    // An explicit mid-frame flush publishes the prefix immediately. This
    // forfeits reuse for this frame because its final contents are unknown.
    fn flush(&mut self) -> io::Result<()> {
        let result = self.append(&[], true);
        self.failed = result.is_err();
        result
    }
}

struct Image {
    data: [u8; BYTES],
    spans: [(u16, u16); ROWS],
    status: usize,
}

impl Default for Image {
    fn default() -> Self {
        Self {
            data: [0; BYTES],
            spans: [(0, 0); ROWS],
            status: 0,
        }
    }
}

impl Image {
    // The renderer emits only CUP and SGR. CUP always uses column one.
    // Absolute addresses are excluded from comparison so moved rows match.
    fn index(&mut self, len: usize, height: usize) -> io::Result<()> {
        let data = &self.data[..len];
        self.spans[..height].fill((0, 0));
        let mut last = 0;
        let mut at = 0;
        while at < len {
            let rest = data[at..]
                .strip_prefix(b"\x1b[")
                .ok_or(io::ErrorKind::InvalidData)?;
            let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
            let row = std::str::from_utf8(&rest[..digits])
                .ok()
                .and_then(|n| n.parse::<usize>().ok())
                .ok_or(io::ErrorKind::InvalidData)?;
            if row <= last || row > height || !rest[digits..].starts_with(b";1H") {
                return Err(io::ErrorKind::InvalidData.into());
            }
            if row == height {
                self.status = at;
            }
            let from = at + digits + 5;
            at = from;
            loop {
                let Some(n) = data[at..].iter().position(|&b| b == 0x1b) else {
                    at = len;
                    break;
                };
                at += n;
                let params = data[at..]
                    .strip_prefix(b"\x1b[")
                    .ok_or(io::ErrorKind::InvalidData)?;
                let end = params
                    .iter()
                    .position(|b| !matches!(b, b'0'..=b'9' | b';'))
                    .ok_or(io::ErrorKind::InvalidData)?;
                if params[end] != b'm' {
                    break;
                }
                at += end + 3;
            }
            self.spans[row - 1] = (
                u16::try_from(from).map_err(|_| io::ErrorKind::InvalidData)?,
                u16::try_from(at).map_err(|_| io::ErrorKind::InvalidData)?,
            );
            last = row;
        }
        if last != height {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }

    fn row(&self, i: usize) -> &[u8] {
        let (from, to) = self.spans[i];
        &self.data[usize::from(from)..usize::from(to)]
    }

    fn replace(&self, out: &mut impl Write, i: usize) -> io::Result<()> {
        write!(out, "\x1b[{};1H", i + 1)?;
        out.write_all(ERASE)?;
        out.write_all(self.row(i))
    }

    fn update(&self, out: &mut impl Write, old: &Self, body: usize) -> io::Result<()> {
        // Shift the full alternate screen only if the entire overlap is
        // identical and reusing it saves bytes. Both directions overwrite
        // the exposed body row and the status, even for an empty last row.
        let mut dirty = 0;
        let mut up = body >= 2;
        let mut down = up;
        for i in 0..body {
            let row = self.row(i);
            if row != old.row(i) {
                let address = 6 + usize::from(i >= 9) + usize::from(i >= 99);
                dirty += address + ERASE.len() + row.len();
            }
            if up && i + 1 < body {
                up = row == old.row(i + 1);
            }
            if down && i != 0 {
                down = row == old.row(i - 1);
            }
        }
        if dirty == 0 {
            return Ok(());
        }
        if up && dirty > 14 + self.row(body - 1).len() {
            out.write_all(b"\x1b[1S")?;
            return self.replace(out, body - 1);
        }
        if down && dirty > 14 + self.row(0).len() {
            out.write_all(b"\x1b[1T")?;
            return self.replace(out, 0);
        }
        // Avoid an erase and a formatted address per row when an
        // unrelated page can be published in one contiguous write.
        if dirty > CLEAR.len() + self.status {
            out.write_all(CLEAR)?;
            return out.write_all(&self.data[..self.status]);
        }
        for i in 0..body {
            if self.row(i) != old.row(i) {
                self.replace(out, i)?;
            }
        }
        Ok(())
    }
}

// Preserve immediate output after overflow, including when the status
// address is split between arbitrary Write calls. The address contains a
// single ESC, so a mismatch can only restart the match at another ESC.
struct Stream {
    address: [u8; 25],
    len: usize,
    matched: usize,
    sent: bool,
}

impl Stream {
    fn new(height: usize) -> io::Result<Self> {
        let mut address = [0; 25];
        let mut rest = &mut address[..];
        write!(rest, "\x1b[{height};1H")?;
        let len = 25 - rest.len();
        Ok(Self {
            address,
            len,
            matched: 0,
            sent: false,
        })
    }

    fn send(&mut self, out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
        if !self.sent {
            for (i, &b) in bytes.iter().enumerate() {
                if self.address[self.matched] == b {
                    self.matched += 1;
                } else {
                    self.matched = usize::from(b == 0x1b);
                }
                if self.matched == self.len {
                    out.write_all(&bytes[..=i])?;
                    out.write_all(ERASE)?;
                    self.sent = true;
                    return out.write_all(&bytes[i + 1..]);
                }
            }
        }
        out.write_all(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Encode the full reference independently of the delta implementation.
    fn draw(screen: &mut Screen, body: &[&str], status: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let mut frame = screen.begin(&mut out, body.len() + 1);
        for (i, text) in body.iter().chain([&status]).enumerate() {
            if !text.is_empty() || i == body.len() {
                write!(frame, "\x1b[{};1H{text}", i + 1).expect("write frame");
            }
        }
        frame.finish().expect("present");
        out
    }

    #[test]
    fn clear_once_then_repaint_only_changes_and_status() {
        let mut screen = Screen::default();
        let lines = ["x", "long", "z"];
        let first = draw(&mut screen, &lines, "status");
        assert_eq!(
            first,
            b"\x1b[H\x1b[2J\x1b[1;1Hx\x1b[2;1Hlong\x1b[3;1Hz\x1b[4;1H\x1b[2Kstatus"
        );
        assert_eq!(draw(&mut screen, &lines, "s"), b"\x1b[4;1H\x1b[2Ks");
        assert_eq!(
            draw(&mut screen, &["x", "l", ""], "s"),
            b"\x1b[2;1H\x1b[2Kl\x1b[3;1H\x1b[2K\x1b[4;1H\x1b[2Ks"
        );
        screen.invalidate();
        assert_eq!(draw(&mut screen, &lines, "status"), first);
        assert!(draw(&mut screen, &[], "x").starts_with(CLEAR));
        assert_eq!(draw(&mut screen, &[], ""), b"\x1b[1;1H\x1b[2K");
    }

    #[test]
    fn unrelated_pages_use_the_cheaper_complete_image() {
        let mut screen = Screen::default();
        draw(&mut screen, &["a", "b", "c", "d"], "first");
        let delta = draw(&mut screen, &["e", "f", "g", "h"], "second");
        let fresh = draw(&mut Screen::default(), &["e", "f", "g", "h"], "second");
        assert_eq!(delta, fresh);
    }

    #[test]
    fn style_only_changes_are_visible() {
        let mut screen = Screen::default();
        draw(&mut screen, &["\x1b[0;31mred\x1b[0m"], "a");
        let delta = draw(&mut screen, &["\x1b[0;32mred\x1b[0m"], "a");
        assert_eq!(
            delta,
            b"\x1b[1;1H\x1b[2K\x1b[0;32mred\x1b[0m\x1b[2;1H\x1b[2Ka"
        );
    }

    #[test]
    fn inverse_selection_is_part_of_row_identity() {
        let mut screen = Screen::default();
        draw(&mut screen, &["match"], "s");
        let delta = draw(&mut screen, &["\x1b[7mmatch\x1b[27m"], "s");
        assert_eq!(
            delta,
            b"\x1b[1;1H\x1b[2K\x1b[7mmatch\x1b[27m\x1b[2;1H\x1b[2Ks"
        );
    }

    #[test]
    fn scroll_both_directions_including_blank_exposed_row() {
        let mut screen = Screen::default();
        draw(&mut screen, &["first", "second", "third"], "1");
        assert_eq!(
            draw(&mut screen, &["second", "third", ""], "2"),
            b"\x1b[1S\x1b[3;1H\x1b[2K\x1b[4;1H\x1b[2K2"
        );
        assert_eq!(
            draw(&mut screen, &["first", "second", "third"], "1"),
            b"\x1b[1T\x1b[1;1H\x1b[2Kfirst\x1b[4;1H\x1b[2K1"
        );
    }

    // ASCII terminal model. Printing a shorter row leaves its tail present
    // until erased. A whole-screen scroll shifts the status along with text.
    fn apply<const N: usize>(rows: &mut [Vec<u8>; N], mut data: &[u8]) {
        let mut row = 0;
        while let Some((_, rest)) = data.split_at_checked(1) {
            if data[0] != 0x1b {
                let len = data.iter().position(|&b| b == 0x1b).unwrap_or(data.len());
                let n = len.max(rows[row].len());
                rows[row].resize(n, b' ');
                rows[row][..len].copy_from_slice(&data[..len]);
                data = &data[len..];
                continue;
            }
            let params = rest.strip_prefix(b"[").expect("CSI");
            let end = params
                .iter()
                .position(u8::is_ascii_alphabetic)
                .expect("opcode");
            let args = &params[..end];
            match (args, params[end]) {
                (b"", b'H') => row = 0,
                (b"2", b'J') => rows.iter_mut().for_each(Vec::clear),
                (b"2", b'K') => rows[row].clear(),
                (b"1", b'S') => {
                    rows.rotate_left(1);
                    rows[N - 1].clear();
                }
                (b"1", b'T') => {
                    rows.rotate_right(1);
                    rows[0].clear();
                }
                (_, b'H') => {
                    let address = args.strip_suffix(b";1").expect("column one");
                    row = std::str::from_utf8(address)
                        .expect("ASCII")
                        .parse::<usize>()
                        .expect("row")
                        - 1;
                }
                _ => panic!("unknown command"),
            }
            data = &params[end + 1..];
        }
    }

    #[test]
    fn differential_paint_matches_full_repaint() {
        let mut rows = [const { Vec::new() }; 4];
        let mut screen = Screen::default();
        let words = ["", "a", "bb", "abb"];
        let states: [[&str; 3]; 64] =
            std::array::from_fn(|i| [words[i % 4], words[(i / 4) % 4], words[i / 16]]);
        for a in &states {
            for b in &states {
                apply(&mut rows, &draw(&mut screen, a, "long"));
                apply(&mut rows, &draw(&mut screen, b, "s"));
                let expected = [b[0].as_bytes(), b[1].as_bytes(), b[2].as_bytes(), b"s"];
                assert_eq!(rows, expected, "from {a:?} to {b:?}");
            }
        }
        apply(&mut rows, b"\x1b[1;1Hlong\x1b[1;1Hx");
        assert_eq!(rows[0], b"xong", "negative control for stale tails");
    }

    #[test]
    fn oversized_frames_stream_even_when_address_splits() {
        let mut screen = Screen::default();
        let large = "a".repeat(BYTES);
        for height in [2, ROWS + 1, usize::MAX] {
            let mut out = Vec::new();
            let mut frame = screen.begin(&mut out, height);
            write!(frame, "\x1b[1;1H{large}").expect("large row");
            for b in format!("\x1b[{height};1Hstatus").bytes() {
                frame.write_all(&[b]).expect("split status");
            }
            frame.finish().expect("finish");
            assert_eq!(
                out,
                format!("\x1b[H\x1b[2J\x1b[1;1H{large}\x1b[{height};1H\x1b[2Kstatus").as_bytes()
            );
            assert!(draw(&mut screen, &["a"], "status").starts_with(CLEAR));
        }
    }

    #[test]
    fn exact_cache_limit_and_split_status_across_overflow() {
        let mut screen = Screen::default();
        let mut full = vec![b'x'; BYTES];
        full[..6].copy_from_slice(b"\x1b[1;1H");
        full[BYTES - 7..].copy_from_slice(b"\x1b[2;1Hs");
        let mut first = Vec::new();
        let mut frame = screen.begin(&mut first, 2);
        frame.write_all(&full).expect("fill");
        frame.finish().expect("finish");
        let mut again = Vec::new();
        let mut frame = screen.begin(&mut again, 2);
        frame.write_all(&full).expect("fill");
        frame.finish().expect("finish");
        assert_eq!(again, b"\x1b[2;1H\x1b[2Ks");

        // The second write overflows with only two bytes of the status
        // address already staged. Repaint the body once, including its tail.
        let mut large = Vec::new();
        let mut frame = screen.begin(&mut large, 2);
        frame.write_all(&full[..BYTES - 5]).expect("fill");
        frame.write_all(b"2;1Hlonger").expect("overflow");
        frame.finish().expect("finish");
        first.truncate(first.len() - 1);
        first.extend_from_slice(b"longer");
        assert_eq!(large, first);
    }

    #[test]
    fn early_flush_preserves_prefix_but_forfeits_reuse() {
        let mut screen = Screen::default();
        let mut out = Vec::new();
        let mut frame = screen.begin(&mut out, 2);
        frame.write_all(b"\x1b[1;1Hbody\x1b[2").expect("stage");
        frame.flush().expect("publish");
        frame.write_all(b";1Hstatus").expect("append");
        frame.finish().expect("complete");
        assert_eq!(out, draw(&mut screen, &["body"], "status"));
    }

    #[test]
    fn incomplete_or_malformed_frames_invalidate_reuse() {
        let mut screen = Screen::default();
        for (height, data) in [
            (0, b"".as_slice()),
            (ROWS + 1, b""),
            (2, b"\x1b[1;1Hmissing"),
            (2, b"\x1b[3;1H"),
            (2, b"\x1b[1;1Hbad\x1b[1;1H"),
        ] {
            let first = draw(&mut screen, &["a"], "s");
            let mut sink = io::sink();
            let mut frame = screen.begin(&mut sink, height);
            if frame.write_all(data).is_ok() {
                assert!(frame.finish().is_err());
            }
            let next = draw(&mut screen, &["a"], "s");
            assert!(next.starts_with(CLEAR), "old screen reused after {first:?}");
        }
    }

    #[test]
    fn failed_write_or_flush_forces_clear() {
        struct FlushFails;
        impl Write for FlushFails {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }
        let mut screen = Screen::default();
        let original = draw(&mut screen, &["a"], "s");
        let mut broken = FlushFails;
        let mut frame = screen.begin(&mut broken, 2);
        frame.write_all(b"\x1b[1;1Hb\x1b[2;1Hs").expect("stage");
        assert!(frame.finish().is_err());
        assert_eq!(draw(&mut screen, &["a"], "s"), original);
        let mut tiny = io::Cursor::new([0; 2]);
        let mut frame = screen.begin(&mut tiny, 2);
        assert!(frame.write_all(&vec![b'x'; BYTES + 1]).is_err());
        assert!(frame.finish().is_err());
        assert_eq!(draw(&mut screen, &["a"], "s"), original);
    }
}
