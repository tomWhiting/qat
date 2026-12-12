//! Present stable windows to readers that need lookahead. Scan each input
//! byte once for LF, even when a producer supplies just one byte per read.

use std::io::{self, Read};

use crate::lines::{End, Fragment, Lines};

/// Read into the available space, retrying interrupted system calls.
///
/// # Errors
/// Returns the first non-interrupt input error.
pub fn read(input: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    loop {
        match input.read(buf) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            result => return result,
        }
    }
}

/// Render the initial read, then at most one new read per call. Callers
/// can publish output before waiting for another batch.
pub struct Windows<'a> {
    buf: &'a mut [u8],
    initial: Option<usize>,
    retained: usize,
    starts_line: bool,
    lines: Lines,
}

impl<'a> Windows<'a> {
    /// The first `filled` bytes have already been read for detection.
    ///
    /// # Errors
    /// Rejects an empty buffer or an invalid first read length.
    pub fn new(buf: &'a mut [u8], filled: usize) -> io::Result<Self> {
        if buf.is_empty() || filled > buf.len() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            buf,
            initial: Some(filled),
            retained: 0,
            starts_line: true,
            lines: Lines::default(),
        })
    }

    /// Present complete lines or full windows. Stop on `false` (EOF).
    ///
    /// Only an open window permits partial consumption. Its unused suffix
    /// reappears at the beginning of the next window.
    ///
    /// # Errors
    /// Propagates input and consumer errors. Rejects invalid consumption
    /// counts and stalled consumers. Discard the stream after an error.
    pub fn visit(
        &mut self,
        input: &mut impl Read,
        mut emit: impl FnMut(&Fragment<'_>) -> io::Result<usize>,
    ) -> io::Result<bool> {
        let buf = &mut *self.buf;
        let retained = self.retained;
        let n = match self.initial.take() {
            Some(first) => first,
            None => read(input, &mut buf[retained..])?,
        };
        if n == 0 {
            if let Some(marker) = std::mem::take(&mut self.lines).finish() {
                let last = Fragment {
                    bytes: &buf[..retained],
                    starts_line: self.starts_line,
                    end: marker.end,
                };
                if emit(&last)? != retained {
                    return Err(io::ErrorKind::InvalidData.into());
                }
            }
            return Ok(false);
        }
        let filled = retained + n;
        let mut start = 0;
        let mut end = retained;
        for fragment in self.lines.feed(&buf[retained..filled]) {
            end += fragment.bytes.len();
            let open = fragment.end == End::Open;
            if open && end - start < buf.len() {
                break;
            }
            let part = Fragment {
                bytes: &buf[start..end],
                starts_line: self.starts_line,
                end: fragment.end,
            };
            let used = emit(&part)?;
            if used == 0 || used > part.bytes.len() || (!open && used < part.bytes.len()) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.starts_line = !open;
            start += used;
        }
        let retained = filled - start;
        if let Some(range) = relocation(start, filled) {
            buf.copy_within(range, 0);
        }
        self.retained = retained;
        Ok(true)
    }
}

/// No work when the retained suffix is empty or already at the front.
/// A self-copy on every short read can request quadratic work per window.
const fn relocation(start: usize, filled: usize) -> Option<std::ops::Range<usize>> {
    if start != 0 && start != filled {
        Some(start..filled)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::relocation;

    #[test]
    fn only_displaced_nonempty_suffixes_move() {
        assert_eq!(relocation(0, 0), None);
        assert_eq!(relocation(0, 256), None);
        assert_eq!(relocation(256, 256), None);
        assert_eq!(relocation(3, 256), Some(3..256));
    }
}
