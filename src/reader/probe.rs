//! Classification for a stream that cannot be rewound. Neither a short
//! read nor a producer waiting for output is evidence of a token boundary.

use std::io::{self, Read, Write};

use qat_source::stream::read;

use super::CHUNK;
use crate::lang::{self, Lang};
use crate::out::Out;
use crate::style::{Style, theme};

/// Stop at the same source offset for every partition of the first window.
/// Returning EOF finishes buffered syntax before the notice is appended.
pub(super) struct Probe<'a, R> {
    input: &'a mut R,
    remaining: usize,
    binary: bool,
    open_line: bool,
}

impl<'a, R> Probe<'a, R> {
    pub const fn new(input: &'a mut R, terminal: bool) -> Self {
        Self {
            input,
            remaining: if terminal { CHUNK } else { 0 },
            binary: false,
            open_line: false,
        }
    }

    pub fn finish(self, out: &mut Out<impl Write>, unterminated: bool) -> io::Result<bool> {
        if self.binary {
            if self.open_line || unterminated {
                out.paint(Style::PLAIN, b"\n")?;
            }
            out.paint(
                theme::NOTICE,
                b"binary data, stopped at NUL; qat -p shows it\n",
            )?;
        }
        Ok(self.binary)
    }
}

impl<R: Read> Read for Probe<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.binary {
            return Ok(0);
        }
        let n = self.input.read(buf)?;
        if self.remaining == 0 {
            return Ok(n);
        }
        let scan = n.min(self.remaining);
        self.remaining -= scan;
        let used = buf[..scan].iter().position(|&b| b == 0).map_or(n, |end| {
            self.binary = true;
            end
        });
        if used > 0 {
            self.open_line = buf[used - 1] != b'\n';
        }
        Ok(used)
    }
}

/// Publish the ambiguous first line literally. Keep only a bounded prefix
/// for detection and leave the unread body at the front of the caller's buffer.
pub(super) fn script(
    input: &mut impl Read,
    out: &mut Out<impl Write>,
    chunk: &mut [u8],
    len: &mut usize,
) -> io::Result<(&'static Lang, bool)> {
    let mut head = [0; lang::SHEBANG_LIMIT];
    let mut filled = 0;
    loop {
        let end = chunk[..*len].iter().position(|&b| b == b'\n');
        let size = end.map_or(*len, |i| i + 1);
        let keep = size.min(head.len() - filled);
        head[filled..filled + keep].copy_from_slice(&chunk[..keep]);
        filled += keep;
        out.paint(Style::PLAIN, &chunk[..size])?;
        if end.is_some() {
            chunk.copy_within(size..*len, 0);
            *len -= size;
            if *len == 0 {
                out.flush()?;
                *len = read(input, chunk)?;
            }
            return Ok((lang::detect(None, &head[..filled]), true));
        }
        out.flush()?;
        *len = read(input, chunk)?;
        if *len == 0 {
            return Ok((&lang::PLAIN, false));
        }
    }
}
