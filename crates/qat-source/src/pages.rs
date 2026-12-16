//! Bounded byte access for a regular file or a rolling live source.
//!
//! Each file cache miss reads a constant-size neighbourhood. Live data uses a
//! circular buffer with a mirrored prefix so a returned slice is contiguous.

use std::fs::File;
use std::io::{self, Read};
use std::ops::Range;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::time::SystemTime;

/// Maximum bytes per delivered piece, including any line ending.
pub const LIMIT: usize = 1 << 14;
const REACH: u64 = LIMIT as u64 + 8;
const FILE_BYTES: usize = 4 * LIMIT;
const LIVE_BYTES: usize = 1 << 20;
// Reserve a seam mirror, one pending read and the byte before the retained
// range. The pending read cannot overwrite bytes before their LF count is known.
const RING: usize = LIVE_BYTES - LIMIT - 8;
const HISTORY: u64 = (RING - LIMIT - 1) as u64;

// Up to three bytes of slack for moving a cut left across a UTF-8 scalar.
const GRID: u64 = LIMIT as u64 - 4;

/// One physical line or part of a long line.
pub struct Slice<'a> {
    pub bytes: &'a [u8],
    /// True even at the retained boundary if the previous byte was not LF.
    pub continued: bool,
}

enum Source {
    Disk {
        file: File,
        modified: SystemTime,
        changed: (i64, i64),
        generation: u64,
        base: Option<u64>,
    },
    Pipe {
        eof: bool,
    },
}

/// A single source with absolute byte positions and fixed storage.
pub struct Pages {
    source: Source,
    end: u64,
    first_line: u64,
    #[expect(
        clippy::disallowed_types,
        reason = "at most one resident cache per source, capped at 1 MiB"
    )]
    buf: Vec<u8>,
}

impl Pages {
    fn new(source: Source, end: u64, size: usize) -> io::Result<Self> {
        #[expect(
            clippy::disallowed_types,
            reason = "reserve the fixed cache once without a large stack temporary"
        )]
        let buf = Vec::new();
        let mut pages = Self {
            source,
            end,
            first_line: 1,
            buf,
        };
        pages.allocate(size)?;
        Ok(pages)
    }

    fn allocate(&mut self, size: usize) -> io::Result<()> {
        self.buf
            .try_reserve_exact(size)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        self.buf.resize(size, 0);
        Ok(())
    }

    /// Drop a regular file's page cache, retaining its open file and extent.
    /// Returns bytes of buffer capacity released. Live history, even at EOF,
    /// cannot be reconstructed and stays resident. Repeated calls return zero.
    ///
    /// The next fill checks the file and may fail to allocate. Call
    /// [`Self::verify_replay`] before reusing any derived positions. Parking
    /// discards old comparison bytes and cannot preserve a file snapshot.
    pub fn park(&mut self) -> usize {
        let Source::Disk { base, .. } = &mut self.source else {
            return 0;
        };
        *base = None;
        std::mem::take(&mut self.buf).capacity()
    }

    /// Move this file's allocation to a parked file without copying bytes.
    /// On success discard positions derived from the old cache, as for
    /// [`Self::park`]. Neither file has readable cached bytes after the move.
    /// Leave both unchanged for pipes, an empty donor or a resident recipient.
    pub fn recycle_into(&mut self, next: &mut Self) -> bool {
        let (Source::Disk { base, .. }, Source::Disk { base: None, .. }) =
            (&mut self.source, &next.source)
        else {
            return false;
        };
        if self.buf.is_empty() || !next.buf.is_empty() {
            return false;
        }
        *base = None;
        next.buf = std::mem::take(&mut self.buf);
        true
    }

    /// Open a positioned cache. No data reads occur before the first lookup.
    ///
    /// # Errors
    /// Fails on non-regular inputs, metadata errors or allocation failure.
    pub fn file(file: File) -> io::Result<Self> {
        let mut pages = Self::parked_file(file)?;
        pages.allocate(FILE_BYTES)?;
        Ok(pages)
    }

    /// Open a regular file without allocating its page cache until the
    /// first read. Equivalent to [`Self::file`] followed by [`Self::park`].
    ///
    /// # Errors
    /// Fails on non-regular inputs or metadata errors. A later read can
    /// fail to reserve the buffer.
    pub fn parked_file(file: File) -> io::Result<Self> {
        let stat = file.metadata()?;
        if !stat.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let source = Source::Disk {
            file,
            modified: stat.modified()?,
            changed: (stat.ctime(), stat.ctime_nsec()),
            generation: 0,
            base: None,
        };
        Self::new(source, stat.len(), 0)
    }

    /// Create an empty rolling history.
    ///
    /// # Errors
    /// Fails if the fixed storage cannot be reserved.
    pub fn live() -> io::Result<Self> {
        Self::new(Source::Pipe { eof: false }, 0, LIVE_BYTES)
    }

    /// Absolute offset of the earliest available byte.
    #[must_use]
    pub const fn start(&self) -> u64 {
        match self.source {
            Source::Disk { .. } => 0,
            Source::Pipe { .. } => self.end.saturating_sub(HISTORY),
        }
    }

    /// One-based physical line containing the retained start, even when
    /// eviction splits the line. A CR on its own never advances the rank.
    #[must_use]
    pub const fn first_line(&self) -> u64 {
        self.first_line
    }

    /// Exclusive extent. Live inputs can grow.
    #[must_use]
    pub const fn end(&self) -> u64 {
        self.end
    }

    /// True until the input reports EOF.
    #[must_use]
    pub const fn is_live(&self) -> bool {
        matches!(self.source, Source::Pipe { eof: false })
    }

    /// Reading another byte would evict the protected position.
    #[must_use]
    pub const fn paused(&self, protect: u64) -> bool {
        self.is_live() && self.end.saturating_sub(protect) >= HISTORY
    }

    /// Perform one ready read. Returns false without reading if paused.
    ///
    /// # Errors
    /// Reports read failures, invalid positions, closed inputs and overflow.
    pub fn ingest(&mut self, reader: &mut impl Read, protect: u64) -> io::Result<bool> {
        if !self.is_live() || protect < self.start() || protect > self.end {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if self.paused(protect) {
            return Ok(false);
        }
        let room = HISTORY - (self.end - protect);
        let index = ring_index(self.end);
        let take = (RING - index).min(LIMIT).min(small(room));
        let n = reader.read(&mut self.buf[index..index + take])?;
        if n > take {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if n == 0 {
            self.source = Source::Pipe { eof: true };
        } else {
            let before = self.start();
            self.end = self
                .end
                .checked_add(n as u64)
                .ok_or(io::ErrorKind::InvalidData)?;
            let discarded = self.span(before..self.start());
            self.first_line += discarded.iter().fold(0, |n, &b| n + u64::from(b == b'\n'));
            let mirror = (LIVE_BYTES - RING).saturating_sub(index).min(n);
            if mirror > 0 {
                self.buf.copy_within(index..index + mirror, RING + index);
            }
        }
        Ok(true)
    }

    /// Check the open file before reusing cached positions across frames.
    /// Equal length and timestamp cannot guarantee a consistent snapshot.
    ///
    /// # Errors
    /// Reports detected changes or failures reading file metadata.
    pub fn verify(&self) -> io::Result<()> {
        self.checked_stamp().map(drop)
    }

    fn checked_stamp(&self) -> io::Result<Option<(i64, i64)>> {
        if let Source::Disk { file, modified, .. } = &self.source {
            let stat = file.metadata()?;
            if stat.len() != self.end || stat.modified()? != *modified {
                return Err(io::Error::other("file changed while reading"));
            }
            return Ok(Some((stat.ctime(), stat.ctime_nsec())));
        }
        Ok(None)
    }

    /// Most recently observed replay generation, without checking the file.
    #[must_use]
    pub const fn replay_generation(&self) -> u64 {
        match self.source {
            Source::Disk { generation, .. } => generation,
            Source::Pipe { .. } => 0,
        }
    }

    /// Check as in [`Self::verify`] and forget cached bytes on a change
    /// of inode metadata, including an overwrite with restored mtime.
    /// Returns the number of observed changes since opening, zero for
    /// pipes. Rebuild dependent cursors when this value changes. Equal
    /// timestamps can hide writes. This cannot identify a snapshot.
    ///
    /// # Errors
    /// Reports length or modification time changes and metadata failures.
    pub fn verify_replay(&mut self) -> io::Result<u64> {
        let Some(stamp) = self.checked_stamp()? else {
            return Ok(0);
        };
        let Source::Disk {
            changed,
            generation,
            base,
            ..
        } = &mut self.source
        else {
            unreachable!("only files have a stamp")
        };
        if stamp != *changed {
            *changed = stamp;
            *base = None;
            *generation += 1;
        }
        Ok(*generation)
    }

    fn prepare(&mut self, offset: u64, raw: bool) -> io::Result<()> {
        if !(self.start()..=self.end).contains(&offset) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let Source::Disk { base, .. } = self.source else {
            return Ok(());
        };
        // Only piece lookups need context on both sides. A raw walk can
        // use the entire cache in its current direction, even at a seam.
        let (first, wanted, lo) = if raw {
            let end = offset.saturating_add(LIMIT as u64).min(self.end);
            let lo = if base.is_some_and(|b| offset < b) {
                end.saturating_sub(FILE_BYTES as u64)
            } else {
                offset
            };
            (offset, end, lo)
        } else {
            (
                offset.saturating_sub(REACH),
                offset.saturating_add(REACH).min(self.end),
                offset.saturating_sub(FILE_BYTES as u64 / 2),
            )
        };
        if base.is_some_and(|b| b <= first && wanted - b <= FILE_BYTES as u64) {
            return Ok(());
        }
        self.fill(lo)
    }

    fn fill(&mut self, lo: u64) -> io::Result<()> {
        self.verify()?;
        if self.buf.is_empty() {
            self.allocate(FILE_BYTES)?;
        }
        let Source::Disk { file, base, .. } = &mut self.source else {
            return Ok(());
        };
        *base = None;
        let size = small((self.end - lo).min(FILE_BYTES as u64));
        file.read_exact_at(&mut self.buf[..size], lo)?;
        *base = Some(lo);
        self.verify()
    }

    // Calls are within the prepared neighbourhood. Ring reads are no longer
    // than the mirrored prefix, even when including one byte of lookbehind.
    fn span(&self, range: Range<u64>) -> &[u8] {
        let index = match self.source {
            Source::Disk { base, .. } => small(range.start - base.unwrap_or_default()),
            Source::Pipe { .. } => ring_index(range.start),
        };
        &self.buf[index..index + small(range.end - range.start)]
    }

    fn continued(&self, offset: u64) -> bool {
        offset > 0 && self.span(offset - 1..offset) != b"\n"
    }

    // A short line must have its head within one window of the target.
    // Missing history cannot establish that a retained suffix is a whole line.
    fn nearby_head(&self, offset: u64) -> Option<u64> {
        let lo = offset.saturating_sub(LIMIT as u64).max(self.start());
        self.span(lo..offset)
            .iter()
            .rposition(|&b| b == b'\n')
            .map(|i| lo + i as u64 + 1)
            .or_else(|| (lo == self.start() && !self.continued(lo)).then_some(lo))
    }

    // Both directions use the same absolute grid, independent of read cuts.
    fn cut(&self, raw: u64) -> u64 {
        if raw <= self.start() || raw >= self.end {
            return raw;
        }
        if self.span(raw - 1..raw + 1) == b"\r\n" {
            return raw - 1;
        }
        for back in 1..=3 {
            if raw - self.start() < back {
                break;
            }
            let pos = raw - back;
            let len = match self.span(pos..pos + 1)[0] {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => continue,
            };
            if len > back
                && len <= self.end - pos
                && std::str::from_utf8(self.span(pos..pos + len)).is_ok()
            {
                return pos;
            }
            break;
        }
        raw
    }

    /// Borrow up to [`LIMIT`] consecutive source bytes without interpreting
    /// line endings or grid boundaries. The exclusive end yields an empty window.
    ///
    /// # Errors
    /// Reports expired or out-of-range positions, reads and file changes.
    pub fn window(&mut self, offset: u64) -> io::Result<&[u8]> {
        self.prepare(offset, true)?;
        Ok(self.span(offset..offset.saturating_add(LIMIT as u64).min(self.end)))
    }

    /// Extent of the cached page when it starts a regular file, else zero.
    /// These bytes can outlive an in-place write that leaves the length
    /// and every timestamp equal.
    #[must_use]
    pub fn resident_head(&self) -> u64 {
        match self.source {
            Source::Disk { base: Some(0), .. } => self.end.min(FILE_BYTES as u64),
            _ => 0,
        }
    }

    /// As [`Self::window`], first comparing an already cached window with
    /// the open file. Differing bytes are replaced. The first difference
    /// seen through `changed` advances the replay generation, so one flag
    /// covers one scan and equal bytes change nothing. An uncached window
    /// is read as usual and compared with nothing. Costs one positioned
    /// read of the window into fixed scratch. Only a parked file needs to
    /// reallocate its page cache.
    ///
    /// # Errors
    /// As for [`Self::window`].
    pub fn window_compared(&mut self, offset: u64, changed: &mut bool) -> io::Result<&[u8]> {
        let end = offset.saturating_add(LIMIT as u64).min(self.end);
        let cached = matches!(
            self.source,
            Source::Disk { base: Some(at), .. }
                if at <= offset && end.saturating_sub(at) <= FILE_BYTES as u64
        );
        self.prepare(offset, true)?;
        if cached && offset < end {
            self.verify()?;
            let Source::Disk {
                file,
                base,
                generation,
                ..
            } = &mut self.source
            else {
                unreachable!("only a file keeps a cached page")
            };
            let index = small(offset - base.unwrap_or_default());
            let old = &mut self.buf[index..index + small(end - offset)];
            let mut scratch = [0; LIMIT];
            let new = &mut scratch[..old.len()];
            file.read_exact_at(new, offset)?;
            if old != new {
                old.copy_from_slice(new);
                *generation += u64::from(!*changed);
                *changed = true;
            }
            self.verify()?;
        }
        Ok(self.span(offset..end))
    }

    /// Borrow up to [`LIMIT`] retained bytes immediately before `end`.
    /// Consume a short cached suffix before asking for earlier bytes.
    /// Only the retained start returns an empty slice.
    ///
    /// # Errors
    /// Reports expired or out-of-range positions, reads and file changes.
    pub fn window_before(&mut self, end: u64) -> io::Result<&[u8]> {
        let start = self.start();
        if !(start..=self.end).contains(&end) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if end == start {
            return Ok(&[]);
        }
        let mut low = start.max(end.saturating_sub(LIMIT as u64));
        if let Source::Disk { base, .. } = self.source {
            if let Some(at) = base.filter(|&b| b < end && end - b <= FILE_BYTES as u64) {
                low = low.max(at);
            } else {
                // A caller may read the discovered row forwards. Leave
                // one window above the cut for its first request.
                self.fill(end.saturating_sub((FILE_BYTES - LIMIT) as u64))?;
            }
        }
        Ok(self.span(low..end))
    }

    /// A lexer may need one earlier window to restart inside the first
    /// retained piece. The pending read area still contains these bytes
    /// between reads. Never use them as searchable or navigable history.
    ///
    /// # Errors
    /// As for [`Self::window`], allowing at most one window of lookbehind
    /// on a pipe. A failed read invalidates the session.
    pub fn context_window(&mut self, offset: u64) -> io::Result<&[u8]> {
        if offset < self.start() && self.start() - offset <= LIMIT as u64 {
            return Ok(self.span(offset..offset + LIMIT as u64));
        }
        self.window(offset)
    }

    /// Look up a line from an available offset. Short lines cross grid cuts
    /// intact. Only oversized lines and continuations require subdivision.
    ///
    /// # Errors
    /// Reports expired or out-of-range positions, reads and file changes.
    pub fn at(&mut self, offset: u64) -> io::Result<Option<Slice<'_>>> {
        self.prepare(offset, false)?;
        if offset == self.end {
            return Ok(None);
        }
        let continued = self.continued(offset);
        let available = (self.end - offset).min(LIMIT as u64);
        let data = self.span(offset..offset + available);
        let lf = data.iter().position(|&b| b == b'\n');
        let mut n = lf.map_or(data.len(), |i| i + 1);
        let end = offset + n as u64;
        if (lf.is_none() && end < self.end)
            || (continued
                && self
                    .nearby_head(offset)
                    .is_none_or(|head| end - head > LIMIT as u64))
        {
            let grid = offset - offset % GRID;
            let mut cut = self.cut(grid.saturating_add(GRID));
            if cut <= offset {
                cut = self.cut(grid.saturating_add(2 * GRID));
            }
            n = n.min(small(cut - offset));
        }
        Ok(Some(Slice {
            bytes: &data[..n],
            continued,
        }))
    }

    /// Locate the piece that a forward walk would use for this byte.
    ///
    /// Delimiters belong to the preceding line. The exclusive end maps to
    /// itself. The lookup examines at most one window on each side of the
    /// target plus a few bytes of lookahead at a grid cut.
    ///
    /// # Errors
    /// Reports expired or out-of-range positions, reads and file changes.
    pub fn containing(&mut self, offset: u64) -> io::Result<u64> {
        self.prepare(offset, false)?;
        if offset == self.end {
            return Ok(offset);
        }
        let head = self.nearby_head(offset);
        if let Some(line) = head
            && offset - line < LIMIT as u64
            && (self.end - line <= LIMIT as u64
                || self.span(offset..line + LIMIT as u64).contains(&b'\n'))
        {
            return Ok(line);
        }
        // A grid boundary as far as three bytes ahead can move left to
        // the target when it would otherwise divide a UTF-8 scalar.
        let top = offset.saturating_add(3);
        let raw = top - top % GRID;
        let mut cut = self.cut(raw);
        if cut > offset {
            cut = self.cut(raw.saturating_sub(GRID));
        }
        Ok(head.unwrap_or_else(|| self.start()).max(cut))
    }

    /// Walk back one line or piece, clamping at the retained boundary.
    ///
    /// # Errors
    /// Reports expired or out-of-range positions, reads and file changes.
    pub fn previous(&mut self, offset: u64) -> io::Result<u64> {
        if offset == self.start() {
            return Ok(offset);
        }
        if offset < self.start() || offset > self.end {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.containing(offset - 1)
    }
}

const fn ring_index(offset: u64) -> usize {
    small(offset % RING as u64)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "only cache-relative lengths and offsets strictly below 1 MiB"
)]
const fn small(value: u64) -> usize {
    value as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn raw_windows(pages: &mut Pages, source: &[u8]) {
        let start = usize::try_from(pages.start()).expect("test offset");
        let end = usize::try_from(pages.end()).expect("test offset");
        let offsets =
            (start..end)
                .step_by(LIMIT - 1)
                .chain([start, end.saturating_sub(1).max(start), end]);
        for i in offsets {
            assert_eq!(
                pages.window(i as u64).expect("raw window"),
                &source[i..(i + LIMIT).min(end)]
            );
        }
        assert_eq!(pages.containing(pages.end()).expect("end"), pages.end());
        assert!(pages.window(pages.end() + 1).is_err());
        assert!(pages.containing(pages.end() + 1).is_err());
        if start != 0 {
            assert!(pages.window(pages.start() - 1).is_err());
            assert!(pages.containing(pages.start() - 1).is_err());
        }
    }

    fn walk(pages: &mut Pages, source: &[u8]) {
        let mut starts = Vec::new();
        let mut pos = pages.start();
        while let Some(piece) = pages.at(pos).expect("lookup") {
            starts.push(pos);
            let i = usize::try_from(pos).expect("test offset");
            let n = piece.bytes.len();
            assert!((1..=LIMIT).contains(&n));
            assert_eq!(piece.bytes, &source[i..i + n]);
            assert_eq!(piece.continued, i != 0 && source[i - 1] != b'\n');
            assert!(!piece.bytes[..n - 1].contains(&b'\n'));
            assert!(std::str::from_utf8(piece.bytes).is_ok());
            assert!(!(piece.bytes.ends_with(b"\r") && source.get(i + n) == Some(&b'\n')));
            if n >= 8 || i.is_multiple_of(1024) {
                for delta in [0, n / 2, n - 1] {
                    let byte = pos + delta as u64;
                    assert_eq!(pages.containing(byte).expect("locate match"), pos);
                }
            }
            pos += n as u64;
        }
        assert_eq!(pos, pages.end());
        for expected in starts.into_iter().rev() {
            pos = pages.previous(pos).expect("previous");
            assert_eq!(pos, expected);
        }
        assert_eq!(pages.previous(pos).expect("at retained start"), pos);
    }

    #[test]
    fn match_positions_on_delimiters_and_shifted_cuts() {
        let mut pages = Pages::live().expect("history");
        raw_windows(&mut pages, &[]);
        let mut data = vec![b'x'; small(3 * GRID + 3)];
        data[..5].copy_from_slice(b"\n\0\r\n\n");
        let scalar = small(GRID) - 3;
        data[scalar..scalar + 4].copy_from_slice("🌏".as_bytes());
        let cr = small(2 * GRID) - 1;
        data[cr..cr + 2].copy_from_slice(b"\r\n");
        let mut input = data.as_slice();
        while !input.is_empty() {
            pages.ingest(&mut input, 0).expect("ingest");
        }
        raw_windows(&mut pages, &data);
        for (range, head) in [
            (0..1, 0),
            (1..4, 1),
            (4..5, 4),
            (5..9, 5),
            (scalar - 2..scalar, 5),
            (scalar..scalar + 4, scalar),
            (cr - 2..cr, scalar),
            (cr..cr + 2, cr),
            (cr + 2..cr + 5, cr + 2),
            // The final line fits, even though it crosses a grid.
            (data.len() - 6..data.len(), cr + 2),
        ] {
            for i in range {
                assert_eq!(
                    pages.containing(i as u64).expect("hit"),
                    head as u64,
                    "at {i}"
                );
            }
        }
    }

    #[test]
    fn lexer_lookbehind_survives_short_reads_and_ring_reuse() {
        let mut pages = Pages::live().expect("history");
        let data: Vec<_> = (0..=250_u8).cycle().take(3 * RING).collect();
        let mut input = data.as_slice();
        for size in [LIMIT, 7, 361, LIMIT - 13].into_iter().cycle() {
            if input.is_empty() {
                break;
            }
            let n = input.len().min(size);
            let mut chunk = &input[..n];
            pages.ingest(&mut chunk, pages.end()).expect("read");
            input = &input[n - chunk.len()..];
            let start = pages.start();
            if start <= LIMIT as u64 {
                continue;
            }
            let floor = start - LIMIT as u64;
            assert!(pages.window(start - 1).is_err());
            assert!(pages.context_window(floor - 1).is_err());
            for at in [floor, floor + 1, start - 1, start] {
                let i = usize::try_from(at).expect("test offset");
                assert_eq!(
                    pages.context_window(at).expect("context"),
                    &data[i..i + LIMIT]
                );
            }
        }
    }

    #[test]
    fn raw_window_crosses_mirrored_seam_after_eviction() {
        let mut pages = Pages::live().expect("history");
        let data: Vec<_> = (0..=255_u8).cycle().take(RING + LIMIT).collect();
        let mut input = data.as_slice();
        while pages.is_live() {
            pages.ingest(&mut input, pages.end()).expect("ingest");
        }
        raw_windows(&mut pages, &data);
        for index in RING - 2..=RING + 2 {
            let window = pages.window(index as u64).expect("seam");
            assert_eq!(window, &data[index..(index + LIMIT).min(data.len())]);
            let expected = data[..index]
                .iter()
                .rposition(|&b| b == b'\n')
                .expect("earlier LF")
                + 1;
            assert_eq!(
                pages.containing(index as u64).expect("seam hit"),
                expected as u64
            );
        }
    }

    #[test]
    fn a_live_suffix_crosses_an_interior_grid_in_one_piece() {
        let mut pages = Pages::live().expect("history");
        let grid = small(GRID);
        let mut data = vec![b'x'; grid - 1];
        data[grid - 4] = b'\n';
        pages.ingest(&mut data.as_slice(), 0).expect("prefix");
        let frontier = pages.end();
        pages.ingest(&mut b"tail\n".as_slice(), 0).expect("suffix");
        let suffix = pages.at(frontier).expect("lookup").expect("suffix");
        assert!(suffix.continued);
        assert_eq!(suffix.bytes, b"tail\n");
    }

    #[test]
    fn previous_from_a_split_live_line_ignores_an_interior_grid() {
        let mut pages = Pages::live().expect("history");
        let grid = small(GRID);
        let mut data = vec![b'x'; grid + 2];
        data[grid - 4] = b'\n';
        let mut input = data.as_slice();
        pages.ingest(&mut input, 0).expect("prefix");
        let frontier = pages.end();
        pages.ingest(&mut b"tail\n".as_slice(), 0).expect("suffix");
        assert_eq!(pages.previous(frontier).expect("inside line"), GRID - 3);
    }

    #[test]
    fn retained_history_pauses_without_reading_and_resumes_across_the_seam() {
        let source = b"abc\r\n\nx\n".repeat(3 * LIVE_BYTES / 8);
        let mut input = source.as_slice();
        let mut pages = Pages::live().expect("history");
        while pages.ingest(&mut input, 0).expect("ingest") {}
        assert_eq!(pages.end(), HISTORY);
        assert_eq!(pages.start(), 0);
        assert_eq!(pages.first_line(), 1);
        let left = input.len();
        assert!(!pages.ingest(&mut input, 0).expect("paused"));
        assert_eq!(input.len(), left);
        assert!(pages.is_live());
        while pages.is_live() {
            assert!(pages.ingest(&mut input, pages.end()).expect("advance"));
        }
        assert_eq!(pages.end(), source.len() as u64);
        assert_eq!(pages.start(), pages.end() - HISTORY);
        let dropped = &source[..usize::try_from(pages.start()).expect("test offset")];
        assert_eq!(
            pages.first_line(),
            dropped.split(|&b| b == b'\n').count() as u64
        );
        assert!(pages.at(pages.start() - 1).is_err());
        assert!(pages.previous(pages.end() + 1).is_err());
        assert!(pages.ingest(&mut input, pages.end()).is_err());
        walk(&mut pages, &source);
    }

    #[test]
    fn grid_cuts_are_reversible_across_crlf_and_multibyte_scalars() {
        let mut pages = Pages::live().expect("history");
        let mut source = vec![b'a'; 6 * LIMIT + 37];
        let stride = small(GRID);
        source[stride - 1..=stride].copy_from_slice(b"\r\n");
        for i in 1..=3 {
            let begin = (i + 1) * stride - i;
            source[begin..begin + 4].copy_from_slice("🌏".as_bytes());
        }
        source[5 * stride - 1..=5 * stride].copy_from_slice(b"\r\n");
        let mut input = source.as_slice();
        while pages.is_live() {
            assert!(pages.ingest(&mut input, 0).expect("ingest"));
        }
        walk(&mut pages, &source);
    }

    #[test]
    fn file_cache_crosses_windows_and_reports_truncation() {
        let path = std::env::temp_dir().join(format!("qat-pages-{}", std::process::id()));
        let mut file = File::create_new(&path).expect("private input");
        std::fs::remove_file(&path).expect("unlink owned test input");
        let mut bytes = vec![b'a'; LIMIT * 19 + 1];
        for i in (0..bytes.len()).step_by(LIMIT + 1) {
            bytes[i] = b'\n';
        }
        file.write_all(&bytes).expect("populate input");
        let mut pages = Pages::file(file.try_clone().expect("shared handle")).expect("cache");
        // A raw sequential pass consumes every window from each cache fill.
        for i in 0..16 {
            let at = i * LIMIT;
            assert_eq!(
                pages.window(at as u64).expect("read"),
                &bytes[at..at + LIMIT]
            );
            let Source::Disk { base, .. } = pages.source else {
                unreachable!()
            };
            assert_eq!(base, Some((at / FILE_BYTES * FILE_BYTES) as u64));
        }
        raw_windows(&mut pages, &bytes);
        walk(&mut pages, &bytes);
        assert!(!pages.is_live());
        file.set_len(0).expect("truncate test input");
        assert!(pages.verify().is_err());
        assert!(pages.at(pages.end() - 1).is_err());
    }

    fn regular(name: &str, bytes: &[u8]) -> Pages {
        let path = std::env::temp_dir().join(format!("qat-pages-{name}-{}", std::process::id()));
        let mut file = File::create_new(&path).expect("private input");
        std::fs::remove_file(&path).expect("unlink owned test input");
        file.write_all(bytes).expect("populate input");
        Pages::file(file).expect("cache")
    }

    #[test]
    fn transfer_moves_storage_but_no_cached_range() -> io::Result<()> {
        let mut a = regular("donor", b"first source");
        let mut b = regular("recipient", b"two");
        let storage = a.buf.as_ptr();
        assert_eq!(a.window(0)?, b"first source");
        assert_eq!(b.window(0)?, b"two");
        assert!(!a.recycle_into(&mut b));
        assert_eq!(b.park(), FILE_BYTES);
        assert!(a.recycle_into(&mut b));
        assert_eq!(a.buf.capacity(), 0);
        assert_eq!((a.resident_head(), b.resident_head()), (0, 0));
        assert_eq!(b.window_before(3)?, b"two");
        assert_eq!(b.buf.as_ptr(), storage);
        assert!(b.recycle_into(&mut a));
        assert_eq!(a.window(0)?, b"first source");
        assert_eq!(a.buf.as_ptr(), storage);

        let mut pipe = Pages::live()?;
        assert!(pipe.ingest(&mut &b"kept"[..], 0)?);
        assert!(!pipe.recycle_into(&mut b));
        assert!(pipe.ingest(&mut io::empty(), 0)?);
        assert!(!pipe.recycle_into(&mut b));
        assert!(!a.recycle_into(&mut pipe));
        assert_eq!(pipe.window(0)?, b"kept");
        assert!(a.recycle_into(&mut b));
        let Source::Disk { file, .. } = &b.source else {
            unreachable!()
        };
        file.set_len(1)?;
        assert!(b.window(0).is_err());
        assert_eq!(b.resident_head(), 0);
        Ok(())
    }

    #[test]
    fn only_replayable_storage_can_be_parked() -> io::Result<()> {
        let text = b"one\ntwo\nthree";
        let mut pages = regular("park", text);
        assert_eq!(pages.window(0)?, text);
        let previous = pages.buf.capacity();
        assert!(previous >= FILE_BYTES);
        assert_eq!(pages.park(), previous);
        assert_eq!(pages.park(), 0);
        assert_eq!(pages.resident_head(), 0);
        assert_eq!(pages.verify_replay()?, 0);
        assert_eq!(pages.end(), text.len() as u64);
        assert_eq!(pages.buf.capacity(), 0);
        assert_eq!(pages.window_before(7)?, &text[..7]);
        assert_eq!(pages.park(), previous);
        assert_eq!(pages.at(4)?.expect("second line").bytes, b"two\n");
        assert_eq!(pages.park(), previous);
        let Source::Disk { file, .. } = &pages.source else {
            unreachable!()
        };
        file.set_len(1)?;
        assert!(pages.window(0).is_err());
        assert_eq!(pages.buf.capacity(), 0);

        let mut live = Pages::live()?;
        assert!(live.ingest(&mut &text[..], 0)?);
        assert_eq!(live.park(), 0);
        assert_eq!(live.window(0)?, text);
        assert!(live.ingest(&mut io::empty(), 0)?);
        assert!(!live.is_live());
        assert_eq!(live.park(), 0);
        assert_eq!(live.window(0)?, text);
        Ok(())
    }

    fn base(pages: &Pages) -> Option<u64> {
        let Source::Disk { base, .. } = pages.source else {
            unreachable!()
        };
        base
    }

    #[test]
    fn a_compared_window_replaces_cached_bytes_and_counts_one_change() {
        let path = std::env::temp_dir().join(format!("qat-pages-head-{}", std::process::id()));
        let mut file = File::create_new(&path).expect("private input");
        std::fs::remove_file(&path).expect("unlink owned test input");
        let mut bytes = vec![b'a'; 2 * LIMIT + 5];
        file.write_all(&bytes).expect("populate input");
        let modified = file.metadata().and_then(|m| m.modified()).expect("stamp");
        let mut pages = Pages::file(file.try_clone().expect("shared handle")).expect("cache");
        let end = bytes.len() as u64;

        // Nothing is cached yet. The window is read and compared with nothing.
        let mut changed = false;
        assert_eq!(pages.resident_head(), 0);
        let first = pages.window_compared(0, &mut changed).expect("read");
        assert_eq!(first, &bytes[..LIMIT]);
        assert_eq!(pages.resident_head(), end);
        // Equal bytes change nothing, at every window and at the end.
        for at in [0, LIMIT, 2 * LIMIT, bytes.len()] {
            let window = pages
                .window_compared(at as u64, &mut changed)
                .expect("read");
            assert_eq!(window, &bytes[at..(at + LIMIT).min(bytes.len())]);
        }
        assert_eq!((changed, pages.replay_generation()), (false, 0));

        // Overwrite one byte in each of two windows. Keep length and mtime.
        file.write_all_at(b"x", 3).expect("rewrite");
        file.write_all_at(b"y", LIMIT as u64 + 7).expect("rewrite");
        file.set_modified(modified).expect("restore stamp");
        assert_eq!(
            pages.window(0).expect("cached")[3],
            b'a',
            "the page survives"
        );
        bytes[3] = b'x';
        bytes[LIMIT + 7] = b'y';
        for at in [0, LIMIT] {
            let window = pages
                .window_compared(at as u64, &mut changed)
                .expect("read");
            assert_eq!(window, &bytes[at..at + LIMIT]);
            // One scan reports one change, however many windows differ.
            assert_eq!((changed, pages.replay_generation()), (true, 1));
        }
        assert_eq!(
            pages.window(0).expect("cached")[3],
            b'x',
            "the page was replaced"
        );
        let mut again = false;
        pages.window_compared(0, &mut again).expect("read");
        assert_eq!((again, pages.replay_generation()), (false, 1));

        // A visible change is still refused, and a pipe has no head.
        file.set_len(end - 1).expect("truncate test input");
        assert!(pages.window_compared(0, &mut again).is_err());
        assert_eq!(pages.replay_generation(), 1);
        assert_eq!(Pages::live().expect("ring").resident_head(), 0);
    }

    #[test]
    fn replay_forgets_bytes_once_per_observed_change() {
        let mut pages = regular("replay", b"abc");
        assert_eq!(pages.verify_replay().expect("open file"), 0);
        for generation in 1..=2 {
            pages.window(0).expect("warm");
            // Model an earlier observation without waiting for the
            // filesystem clock. The public tests do actual rewrites.
            let Source::Disk { changed, .. } = &mut pages.source else {
                unreachable!()
            };
            changed.1 = -1;
            assert_eq!(pages.verify_replay().expect("new stamp"), generation);
            assert_eq!(base(&pages), None);
            pages.window(0).expect("refill");
            assert_eq!(pages.verify_replay().expect("same stamp"), generation);
            assert_eq!(base(&pages), Some(0));
        }
    }

    #[test]
    fn a_window_before_an_end_holds_a_contiguous_suffix() {
        // A period of 251 distinguishes every window from its neighbours.
        let data: Vec<_> = (0..=250_u8).cycle().take(8 * LIMIT).collect();
        let mut pages = regular("before", &data);
        let len = data.len();
        let ends = [
            len,
            len - 1,
            FILE_BYTES + 1,
            FILE_BYTES,
            FILE_BYTES - 1,
            LIMIT + 1,
            LIMIT,
            LIMIT - 1,
            1,
            0,
            len,
        ];
        for end in ends {
            let window = pages.window_before(end as u64).expect("valid end");
            assert_eq!(window.is_empty(), end == 0);
            assert!(
                window.len() <= LIMIT && data[..end].ends_with(window),
                "end {end}"
            );
        }
        assert!(pages.window_before(len as u64 + 1).is_err());
        assert!(pages.window_before(u64::MAX).is_err());
    }

    #[test]
    fn a_descending_walk_that_reads_each_row_end_keeps_its_cache() {
        let data: Vec<_> = (0..=250_u8).cycle().take(8 * LIMIT).collect();
        let mut pages = regular("descent", &data);
        let (mut end, mut rows, mut loads, mut seen) = (data.len(), 0_usize, 0_usize, None);
        let mut note = |pages: &Pages| {
            let now = base(pages);
            loads += usize::from(now != seen);
            seen = now;
        };
        // Rows of 1 to 41 bytes. The walk looks below each end. A reader
        // then starts at the row's last byte and may take a whole window.
        while end != 0 {
            let window = pages.window_before(end as u64).expect("below");
            assert!((1..=LIMIT).contains(&window.len()) && data[..end].ends_with(window));
            note(&pages);
            let window = pages.window(end as u64 - 1).expect("last byte");
            assert_eq!(
                window,
                &data[end - 1..(end - 1 + LIMIT).min(data.len())],
                "end {end}"
            );
            note(&pages);
            end = end.saturating_sub(rows * 37 % 41 + 1);
            rows += 1;
        }
        // Two caches cover the file. A cache that follows only one of
        // the two requests is replaced for almost every row.
        assert!((2..=12).contains(&loads), "{loads} loads for {rows} rows");
    }

    #[test]
    fn a_window_before_stops_at_the_retained_start_and_crosses_the_seam() {
        let mut pages = Pages::live().expect("history");
        pages
            .ingest(&mut b"abcdef".as_slice(), 0)
            .expect("first read");
        assert_eq!(pages.window_before(4).expect("open pipe"), b"abcd");
        assert_eq!(pages.window_before(0).expect("retained start"), b"");
        assert!(pages.window_before(7).is_err());

        let mut pages = Pages::live().expect("history");
        let data: Vec<_> = (0..=250_u8).cycle().take(RING + LIMIT).collect();
        let mut input = data.as_slice();
        while pages.is_live() {
            pages.ingest(&mut input, pages.end()).expect("ingest");
        }
        let (start, end) = (small(pages.start()), small(pages.end()));
        assert!(start > LIMIT && end == data.len());
        let ends = [
            start,
            start + 1,
            start + LIMIT - 1,
            start + LIMIT,
            start + LIMIT + 1,
            RING - 1,
            RING,
            RING + 1,
            RING + LIMIT / 2,
            end - 1,
            end,
        ];
        for at in ends {
            let window = pages.window_before(at as u64).expect("retained end");
            let low = start.max(at.saturating_sub(LIMIT));
            assert_eq!(window, &data[low..at], "end {at}");
        }
        // Expired and unwritten positions are refused.
        assert!(pages.window_before(start as u64 - 1).is_err());
        assert!(pages.window_before(end as u64 + 1).is_err());
    }
}
