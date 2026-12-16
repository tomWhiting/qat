//! Compare complete rendered rows on the alternate screen.
//!
//! Keep two bounded images and swap their roles after a successful flush.
//! The streaming paths repaint on overflow. [`Screen::defer`] keeps all
//! output private until [`Deferred::present`] and rejects oversized frames.

use std::io::{self, Write};
use std::ops::Range;

const BYTES: usize = 16 * 1024;
const ROWS: usize = 256;
const CLEAR: &[u8] = b"\x1b[H\x1b[2J";
const ERASE: &[u8] = b"\x1b[2K";

/// Default frame cache. Two 16 KiB images with 256 row slots each.
pub type Screen = CachedScreen<BYTES>;

/// Last confirmed screen and staging buffer. Both live inline and never grow.
///
/// Budget two copies of `CAP` bytes and `H` four-byte row slots, plus metadata.
/// Choose at most 65,535 bytes per image (16-bit offsets). [`Self::begin`]
/// and [`Self::begin_region`] stream excess input as a full repaint and the
/// following frame starts fresh. [`Self::defer`] can always be abandoned.
///
/// Use over a full alternate screen with default scroll margins. Supply
/// independently styled rows in order, each starting at column one. Keep
/// untrusted control bytes out of this stream using [`crate::rows::Line::plain`].
///
/// ```compile_fail,E0080
/// let _ = qat_view::screen::CachedScreen::<65536>::default();
/// ```
#[derive(Default)]
pub struct CachedScreen<const CAP: usize, const H: usize = ROWS> {
    images: [Image<CAP, H>; 2],
    active: usize,
    height: usize,
}

impl<const CAP: usize, const H: usize> CachedScreen<CAP, H> {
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
    ) -> Frame<'a, W, CAP, H> {
        let reusable = self.height == height;
        self.invalidate();
        Frame {
            screen: self,
            output,
            height,
            reusable,
            region: None,
            len: 0,
            stream: None,
            failed: false,
        }
    }

    /// Begin a complete frame without reserving a status row. The optional
    /// scroll optimisation applies to the zero-based, half-open `region` of
    /// full-width rows. An empty range disables it. All other rows can still
    /// change independently. Omitted rows are blank.
    ///
    /// Supply one-based terminal addresses as in [`crate::rows::Line::paint`].
    /// Call [`Frame::finish`] before positioning a visible cursor. Scrolling
    /// requires insert/delete line support or, for the full screen, SU/SD.
    ///
    /// # Errors
    /// Rejects zero height, a reversed range or an end beyond the screen.
    pub fn begin_region<'a, W: Write>(
        &'a mut self,
        output: &'a mut W,
        height: usize,
        region: Range<usize>,
    ) -> io::Result<Frame<'a, W, CAP, H>> {
        if height == 0 || region.start > region.end || region.end > height {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut frame = self.begin(output, height);
        frame.region = Some(region);
        Ok(frame)
    }

    /// Stage a complete frame in the spare image. Dropping it leaves the
    /// confirmed screen intact. The scroll range follows [`Self::begin_region`].
    /// Call [`Self::invalidate`] first after a resize or a change of terminal.
    ///
    /// # Errors
    /// Rejects invalid regions and heights outside `1..=H`.
    pub fn defer(
        &mut self,
        height: usize,
        region: Range<usize>,
    ) -> io::Result<Deferred<'_, CAP, H>> {
        if height == 0 || height > H || region.start > region.end || region.end > height {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let pending = &mut self.images[self.active ^ 1];
        pending.body_bytes = 0;
        pending.spans[..height].fill((0, 0));
        Ok(Deferred {
            screen: self,
            height,
            region,
            next: 0,
            failed: false,
        })
    }

    fn publish(
        &mut self,
        out: &mut impl Write,
        height: usize,
        region: Option<Range<usize>>,
        reusable: bool,
    ) -> io::Result<()> {
        // Any partial output makes a later delta unsafe until a full repaint.
        self.invalidate();
        let image = &self.images[self.active ^ 1];
        let status = region.is_none();
        let body = height - usize::from(status);
        if reusable {
            image.update(
                out,
                &self.images[self.active],
                body,
                region.unwrap_or(0..body),
            )?;
        } else {
            image.repaint(out)?;
        }
        if status {
            image.replace(out, body)?;
        }
        out.flush()?;
        self.active ^= 1;
        self.height = height;
        Ok(())
    }
}

/// An unpublished frame. Submit zero-based rows once each in ascending order.
///
/// Gaps are blank. Each payload is trusted text with optional self-contained
/// SGR styling, confined to one line. The caller owns clipping and sanitisation.
/// The byte budget includes each generated cursor address. No payload is parsed.
/// A staging error invalidates only this candidate.
pub struct Deferred<'a, const CAP: usize = BYTES, const H: usize = ROWS> {
    screen: &'a mut CachedScreen<CAP, H>,
    height: usize,
    region: Range<usize>,
    next: usize,
    failed: bool,
}

impl<const CAP: usize, const H: usize> Deferred<'_, CAP, H> {
    /// Stage a single row.
    ///
    /// # Errors
    /// Same ordering and capacity errors as [`Self::writer`].
    pub fn row(&mut self, index: usize, bytes: &[u8]) -> io::Result<()> {
        self.writer(index)?.write_all(bytes)
    }

    /// Start a row for incremental writes, including `write!`. Flushing this
    /// writer has no effect on the terminal.
    ///
    /// # Errors
    /// Out-of-order and out-of-bounds rows fail with `InvalidInput`.
    /// Exceeding `CAP` here or during a write returns `WriteZero`.
    /// Further attempts after either error return `InvalidData`.
    pub fn writer(&mut self, index: usize) -> io::Result<impl Write + '_> {
        if self.failed {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if index < self.next || index >= self.height {
            self.failed = true;
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.next = index + 1;
        let mut row = Row {
            image: &mut self.screen.images[self.screen.active ^ 1],
            index,
            failed: &mut self.failed,
        };
        write!(row, "\x1b[{};1H", self.next)?;
        let span = &mut row.image.spans[index];
        span.0 = span.1;
        Ok(row)
    }

    /// Write the delta against the last confirmed screen or a full repaint.
    ///
    /// # Errors
    /// A failed stage returns `InvalidData` before touching the writer.
    /// Device errors propagate and force a fresh repaint next time.
    pub fn present(self, out: &mut impl Write) -> io::Result<()> {
        if self.failed {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let reusable = self.height == self.screen.height;
        self.screen
            .publish(out, self.height, Some(self.region), reusable)
    }
}

impl<const CAP: usize, const H: usize> crate::rows::RowSink for Deferred<'_, CAP, H> {
    fn writer(&mut self, index: usize) -> io::Result<impl Write + '_> {
        Self::writer(self, index)
    }
}

struct Row<'a, const CAP: usize, const H: usize> {
    image: &'a mut Image<CAP, H>,
    index: usize,
    failed: &'a mut bool,
}

impl<const CAP: usize, const H: usize> Write for Row<'_, CAP, H> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.flush()?;
        let from = self.image.body_bytes;
        if bytes.len() > CAP - from {
            *self.failed = true;
            return Err(io::ErrorKind::WriteZero.into());
        }
        let end = from + bytes.len();
        self.image.data[from..end].copy_from_slice(bytes);
        self.image.body_bytes = end;
        self.image.spans[self.index].1 = u16::try_from(end).expect("CAP fits in u16");
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if *self.failed {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
}

/// A write transaction for [`Screen`]. Supply the trusted row-addressed
/// output of [`crate::rows::Line::paint`]. Only [`Screen::begin`] requires
/// a final status row.
pub struct Frame<'a, W, const CAP: usize = BYTES, const H: usize = ROWS> {
    screen: &'a mut CachedScreen<CAP, H>,
    region: Option<Range<usize>>,
    output: &'a mut W,
    height: usize,
    reusable: bool,
    len: usize,
    stream: Option<Stream>,
    failed: bool,
}

/// Ordered rows with the streaming fallback of [`Frame`]. Each row's
/// boundaries are known at paint time, so no address parser is needed.
pub struct Ordered<'a, W, const CAP: usize, const H: usize> {
    frame: Frame<'a, W, CAP, H>,
    next: usize,
}

impl<W: Write, const CAP: usize, const H: usize> Ordered<'_, W, CAP, H> {
    fn end_row(&mut self) {
        let frame = &mut self.frame;
        if self.next > 0 && frame.stream.is_none() && !frame.failed {
            let image = &mut frame.screen.images[frame.screen.active ^ 1];
            image.spans[self.next - 1].1 = u16::try_from(frame.len).expect("bounded image");
        }
    }

    /// Publish the collected rows. Omitted rows clear.
    ///
    /// # Errors
    /// Rejects a missing required status row and propagates output failures.
    pub fn finish(mut self) -> io::Result<()> {
        self.end_row();
        let frame = self.frame;
        if frame.failed || (frame.region.is_none() && self.next != frame.height) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if frame.stream.is_some() || frame.height > H {
            return frame.finish();
        }
        if frame.region.is_some() {
            frame.screen.images[frame.screen.active ^ 1].body_bytes = frame.len;
        }
        frame
            .screen
            .publish(frame.output, frame.height, frame.region, frame.reusable)
    }
}

impl<W: Write, const CAP: usize, const H: usize> crate::rows::RowSink for Ordered<'_, W, CAP, H> {
    fn writer(&mut self, index: usize) -> io::Result<impl Write + '_> {
        self.end_row();
        let frame = &mut self.frame;
        if index < self.next || index >= frame.height {
            frame.failed = true;
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.next = index + 1;
        let before = frame.len;
        write!(frame, "\x1b[{};1H", self.next)?;
        if frame.stream.is_none() {
            let image = &mut frame.screen.images[frame.screen.active ^ 1];
            image.spans[index].0 = u16::try_from(frame.len).expect("bounded image");
            if frame.region.is_none() && self.next == frame.height {
                image.body_bytes = before;
            }
        }
        Ok(frame)
    }
}

impl<'a, W: Write, const CAP: usize, const H: usize> Frame<'a, W, CAP, H> {
    /// Supply trusted row payloads through [`crate::rows::RowSink`] instead
    /// of writing addresses. Overflow still streams immediately.
    ///
    /// # Errors
    /// Only a fresh frame of nonzero height can switch to row input.
    pub fn into_rows(self) -> io::Result<Ordered<'a, W, CAP, H>> {
        if self.height == 0 || self.len != 0 || self.failed || self.stream.is_some() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if self.height <= H {
            self.screen.images[self.screen.active ^ 1].spans[..self.height].fill((0, 0));
        }
        Ok(Ordered {
            frame: self,
            next: 0,
        })
    }

    /// Publish changes, writing a reserved status row last.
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

        let status = self.region.is_none();
        if self.height > H {
            // A completely blank frame can finish without a write.
            if status {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.output.write_all(CLEAR)?;
            return self.output.flush();
        }
        let next = self.screen.active ^ 1;
        self.screen.images[next].index(self.len, self.height, status)?;
        self.screen
            .publish(self.output, self.height, self.region, self.reusable)
    }

    fn append(&mut self, bytes: &[u8], flush: bool) -> io::Result<()> {
        if self.failed || self.height == 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let data = &mut self.screen.images[self.screen.active ^ 1].data;
        if self.stream.is_none() {
            if !flush && self.height <= H && bytes.len() <= CAP - self.len {
                data[self.len..self.len + bytes.len()].copy_from_slice(bytes);
                self.len += bytes.len();
                return Ok(());
            }
            let mut stream = Stream::new(self.height, self.region.is_none())?;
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

impl<W: Write, const CAP: usize, const H: usize> Write for Frame<'_, W, CAP, H> {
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

struct Image<const CAP: usize, const H: usize> {
    data: [u8; CAP],
    spans: [(u16, u16); H],
    body_bytes: usize,
}

impl<const CAP: usize, const H: usize> Default for Image<CAP, H> {
    fn default() -> Self {
        const { assert!(CAP <= u16::MAX as usize, "row spans use 16-bit offsets") }
        Self {
            data: [0; CAP],
            spans: [(0, 0); H],
            body_bytes: 0,
        }
    }
}

impl<const CAP: usize, const H: usize> Image<CAP, H> {
    // The renderer emits only CUP and SGR. CUP always uses column one.
    // Absolute addresses are excluded from comparison so moved rows match.
    fn index(&mut self, len: usize, height: usize, status: bool) -> io::Result<()> {
        self.body_bytes = len;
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
            if status && row == height {
                self.body_bytes = at;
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
        if status && last != height {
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

    fn repaint(&self, out: &mut impl Write) -> io::Result<()> {
        out.write_all(CLEAR)?;
        out.write_all(&self.data[..self.body_bytes])
    }

    fn update(
        &self,
        out: &mut impl Write,
        old: &Self,
        body: usize,
        region: Range<usize>,
    ) -> io::Result<()> {
        let address = |i: usize| 6 + (i + 1).ilog10() as usize;
        let cost = |i| address(i) + ERASE.len() + self.row(i).len();
        let changed = |&i: &usize| self.row(i) != old.row(i);
        let fixed = (0..region.start).chain(region.end..body).filter(changed);
        let outside = fixed.clone().map(cost).sum::<usize>();
        let mut dirty = outside;
        let mut up = region.len() >= 2;
        let mut down = up;
        for i in region.clone() {
            let row = self.row(i);
            if row != old.row(i) {
                dirty += cost(i);
            }
            if up && i + 1 < region.end {
                up = row == old.row(i + 1);
            }
            if down && i != region.start {
                down = row == old.row(i - 1);
            }
        }
        if dirty == 0 {
            return Ok(());
        }
        let repaint = CLEAR.len() + self.body_bytes;
        if up || down {
            let first = region.start;
            let last = region.end - 1;
            let rise = up && (!down || self.row(last).len() <= self.row(first).len());
            let (remove, expose) = if rise { (first, last) } else { (last, first) };
            let limit = dirty.min(repaint);
            if first == 0 && region.end == body {
                if 4 + cost(expose) < limit {
                    out.write_all(if rise { b"\x1b[1S" } else { b"\x1b[1T" })?;
                    return self.replace(out, expose);
                }
            } else if outside + address(remove) + address(expose) + 6 + self.row(expose).len()
                < limit
            {
                // DL shifts the suffix up, then IL moves the fixed footer
                // back down and leaves a blank line at the exposed edge.
                // No persistent scroll margins to restore after an I/O error.
                write!(
                    out,
                    "\x1b[{};1H\x1b[M\x1b[{};1H\x1b[L",
                    remove + 1,
                    expose + 1
                )?;
                out.write_all(self.row(expose))?;
                for i in fixed {
                    self.replace(out, i)?;
                }
                return Ok(());
            }
        }
        if dirty > repaint {
            return self.repaint(out);
        }
        for i in (0..body).filter(changed) {
            self.replace(out, i)?;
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
    fn new(height: usize, status: bool) -> io::Result<Self> {
        let mut address = [0; 25];
        let mut rest = &mut address[..];
        if status {
            write!(rest, "\x1b[{height};1H")?;
        }
        let len = 25 - rest.len();
        Ok(Self {
            address,
            len,
            matched: 0,
            sent: !status,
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
#[path = "screen/regions.rs"]
mod regions;

#[cfg(test)]
mod tests {
    use super::*;

    // Encode the full reference independently of the delta implementation.
    pub fn draw(screen: &mut Screen, body: &[&str], status: &str) -> Vec<u8> {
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
    pub fn apply<const N: usize>(rows: &mut [Vec<u8>; N], mut data: &[u8]) {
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
                (b"", b'M') => {
                    rows[row..].rotate_left(1);
                    rows[N - 1].clear();
                }
                (b"", b'L') => {
                    rows[row..].rotate_right(1);
                    rows[row].clear();
                }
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
        let mut pending = screen.defer(2, 0..2).expect("defer");
        pending.row(0, b"new").expect("row");
        assert!(pending.present(&mut broken).is_err());
        assert_eq!(draw(&mut screen, &["a"], "s"), original);

        let mut tiny = io::Cursor::new([0; 2]);
        let mut frame = screen.begin(&mut tiny, 2);
        assert!(frame.write_all(&vec![b'x'; BYTES + 1]).is_err());
        assert!(frame.finish().is_err());
        assert_eq!(draw(&mut screen, &["a"], "s"), original);
    }
}
