//! Text a backend keeps in a file is read from the file, by position, when
//! it is wanted. An item names a path and a half-open byte range. A long
//! range is shown as consecutive pages, and each page is read alone.
//!
//! Page ends are fixed multiples of [`PAGE`] from the start of the item, so
//! nothing has to be read to number them. A reader moves each inner end
//! forward to the next line start with [`cut`], which depends only on the
//! bytes that follow that end. Two neighbouring pages therefore agree on
//! their shared end without either knowing the other, and the pages cover
//! the item exactly once.
use std::{
    fs::File,
    io,
    ops::Range,
    os::unix::fs::FileExt,
    time::{Duration, SystemTime},
};

/// Nominal bytes in one page. A page holds at most `PAGE + LOOK` bytes.
pub const PAGE: u64 = 64 * 1024;
/// How far past a nominal end a reader looks for a line start.
pub const LOOK: u64 = 4 * 1024;
/// The longest path an item may name.
pub const PATH: usize = 1024;
/// A row whose body starts with this byte names a page and holds no text.
/// [`crate::wire::safe`] keeps the byte out of every text body.
pub const MARK: char = '\u{1}';
/// The body of a row whose item was withdrawn.
pub const GONE: &str = "\u{2}";

/// One page of an item kept in a file.
#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::disallowed_types,
    reason = "one path of at most 1024 bytes, shared by the pages of an item"
)]
pub struct Source {
    pub path: std::sync::Arc<str>,
    /// Nominal bytes of this page.
    pub page: Range<u64>,
    /// Bytes of the whole item.
    pub item: Range<u64>,
}

impl Eq for Source {}

/// What a file looked like when it was last read. A difference means every
/// layout made from the earlier bytes is stale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    pub len: u64,
    pub modified: Duration,
}

/// The text of one page, the offset of its first byte within the item and
/// the file's stamp at the time of reading.
#[expect(
    clippy::disallowed_types,
    reason = "one page of at most PAGE + LOOK bytes"
)]
pub struct Read {
    pub text: String,
    pub offset: u64,
    pub stamp: Stamp,
}

/// Whether a backend's triple can name an item.
pub fn valid(path: &str, start: u64, end: u64) -> bool {
    path.starts_with('/')
        && path.len() <= PATH
        && !path.chars().any(char::is_control)
        && start <= end
}

/// Split an item into the nominal ranges of its pages. An empty item has
/// one empty page.
pub fn pages(item: &Range<u64>) -> impl Iterator<Item = Range<u64>> + use<> {
    let (start, end) = (item.start, item.end);
    let count = (end - start).div_ceil(PAGE).max(1);
    (0..count).map(move |n| {
        let from = start.saturating_add(n.saturating_mul(PAGE)).min(end);
        from..from.saturating_add(PAGE).min(end)
    })
}

/// `O_NONBLOCK`, so opening a path that has become a pipe returns at once.
#[cfg(any(target_os = "linux", target_os = "android"))]
const NONBLOCK: i32 = 0o4000;
#[cfg(not(any(target_os = "linux", target_os = "android")))]
const NONBLOCK: i32 = 0x4;

fn regular(meta: &std::fs::Metadata) -> io::Result<()> {
    if meta.is_file() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ))
    }
}

/// Open a regular file and nothing else. The type is checked before the
/// open, which would wait on a pipe with no writer, and again on the open
/// file in case the path changed in between. That open cannot wait either.
pub(crate) fn open(path: &str) -> io::Result<(File, std::fs::Metadata)> {
    use std::os::unix::fs::OpenOptionsExt;
    regular(&std::fs::metadata(path)?)?;
    let file = File::options()
        .read(true)
        .custom_flags(NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    regular(&meta)?;
    Ok((file, meta))
}

/// Whether a path names a regular file that holds `[start, end)`, asked
/// once when a backend names it. Nothing is opened or read.
pub fn holds(path: &str, start: u64, end: u64) -> io::Result<()> {
    if !valid(path, start, end) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not an absolute path and a forward range",
        ));
    }
    let meta = std::fs::metadata(path)?;
    regular(&meta)?;
    if end > meta.len() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "the range ends past the end of the file",
        ));
    }
    Ok(())
}

fn stamp(meta: &std::fs::Metadata) -> io::Result<Stamp> {
    regular(meta)?;
    Ok(Stamp {
        len: meta.len(),
        modified: meta
            .modified()?
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default(),
    })
}

/// Move an inner page end forward to the byte after the next line feed. With
/// none in reach, move it to the next character start. The ends of the item
/// stay where the backend put them.
fn cut(file: &File, at: u64, item: &Range<u64>) -> io::Result<u64> {
    if at <= item.start || at >= item.end {
        return Ok(at.clamp(item.start, item.end));
    }
    let mut ahead = [0; LOOK as usize];
    let want = (item.end - at).min(LOOK) as usize;
    file.read_exact_at(&mut ahead[..want], at)?;
    let ahead = &ahead[..want];
    if let Some(line) = ahead.iter().position(|b| *b == b'\n') {
        return Ok(at + line as u64 + 1);
    }
    let inside = ahead.iter().take(3).take_while(|b| **b & 0xc0 == 0x80);
    Ok(at + inside.count() as u64)
}

/// A character [`crate::wire::safe`] replaces.
fn unfit(c: char) -> bool {
    c.is_control() && !matches!(c, '\n' | '\t')
}

impl Source {
    /// How many pages the item has. An empty item has one empty page.
    pub fn count(&self) -> u64 {
        self.len().div_ceil(PAGE).max(1)
    }
    /// Page `n` of the item, counted from zero. Nothing is read.
    pub fn nth(&self, n: u64) -> Self {
        let from = self
            .item
            .start
            .saturating_add(n.saturating_mul(PAGE))
            .min(self.item.end);
        Self {
            path: self.path.clone(),
            page: from..from.saturating_add(PAGE).min(self.item.end),
            item: self.item.clone(),
        }
    }
    /// Which page of its item this is.
    pub fn index(&self) -> u64 {
        (self.page.start - self.item.start) / PAGE
    }
    /// The last `take` bytes of the item as one stretch, from a line start.
    pub fn tail(&self, take: u64) -> Self {
        Self {
            path: self.path.clone(),
            page: self.item.end.saturating_sub(take).max(self.item.start)..self.item.end,
            item: self.item.clone(),
        }
    }
    /// A page other than the first of its item.
    pub fn continued(&self) -> bool {
        self.page.start != self.item.start
    }
    pub fn len(&self) -> u64 {
        self.item.end - self.item.start
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The row body that stands for this page on the local socket.
    #[expect(clippy::disallowed_types, reason = "append to one view frame")]
    pub fn encode(&self, out: &mut String) {
        use std::fmt::Write as _;
        let _ = write!(
            out,
            "{MARK}{}\t{}\t{}\t{}\t{}",
            self.page.start, self.page.end, self.item.start, self.item.end, self.path
        );
    }

    /// Read a row body written by [`Source::encode`]. Text never starts
    /// with [`MARK`], so `None` means the body is text.
    pub fn decode(body: &str) -> Option<Self> {
        let mut fields = body.strip_prefix(MARK)?.splitn(5, '\t');
        let mut number = || fields.next()?.parse::<u64>().ok();
        let (a, b, start, end) = (number()?, number()?, number()?, number()?);
        let path = fields.next()?;
        (valid(path, start, end) && start <= a && a <= b && b <= end).then(|| Self {
            path: path.into(),
            page: a..b,
            item: start..end,
        })
    }

    /// What the file looks like now, without opening or reading it.
    pub fn stamp(&self) -> io::Result<Stamp> {
        stamp(&std::fs::metadata(&*self.path)?)
    }

    /// Read this page. A file that no longer holds the whole item is an
    /// error, never a shorter text.
    pub fn read(&self) -> io::Result<Read> {
        self.read_within(PAGE + LOOK)
    }

    /// Read at most `limit` bytes from the start of this page.
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "one buffer of at most `limit` bytes"
    )]
    pub fn read_within(&self, limit: u64) -> io::Result<Read> {
        let (file, stamp, at) = self.span()?;
        let mut bytes = vec![0; (at.end - at.start).min(limit) as usize];
        file.read_exact_at(&mut bytes, at.start)?;
        // Text that is already fit to show is the buffer it was read into.
        let text = String::from_utf8(bytes)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned());
        Ok(Read {
            text: if text.contains(unfit) {
                crate::wire::safe(&text)
            } else {
                text
            },
            offset: at.start - self.item.start,
            stamp,
        })
    }

    /// Read this page into `buffer` and return the text [`Self::read`]
    /// gives when the buffer holds `PAGE + LOOK` bytes. Text that is fit
    /// to show as it stands is the buffer and nothing else is held.
    #[expect(
        clippy::disallowed_types,
        reason = "a copy of one page only when its bytes are not text fit to show"
    )]
    pub fn read_into<'a>(&self, buffer: &'a mut [u8]) -> io::Result<std::borrow::Cow<'a, str>> {
        let (file, _, at) = self.span()?;
        let n = (at.end - at.start).min(buffer.len() as u64) as usize;
        let bytes = &mut buffer[..n];
        file.read_exact_at(bytes, at.start)?;
        let text = String::from_utf8_lossy(bytes);
        Ok(if text.contains(unfit) {
            crate::wire::safe(&text).into()
        } else {
            text
        })
    }

    /// The open file, its stamp and the bytes of this page, with each
    /// inner end moved to a line start.
    fn span(&self) -> io::Result<(File, Stamp, Range<u64>)> {
        let (file, meta) = open(&self.path)?;
        let stamp = stamp(&meta)?;
        if self.item.end > stamp.len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the file no longer holds this range",
            ));
        }
        let from = cut(&file, self.page.start, &self.item)?;
        let to = cut(&file, self.page.end, &self.item)?.max(from);
        Ok((file, stamp, from..to))
    }

    /// One line for a page that cannot be read.
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "one short notice"
    )]
    pub fn notice(&self, error: &io::Error) -> String {
        format!(
            "[Cannot read bytes {}..{} of {}: {error}]",
            self.item.start, self.item.end, self.path
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::OpenOptionsExt;

    /// A path that becomes a pipe with no writer must not hold the reader.
    /// Opening it to look would wait for a writer that never comes.
    #[test]
    fn a_pipe_in_place_of_the_file_is_refused_without_waiting() {
        let path = fixture("pipe", b"twelve bytes");
        let source = Source {
            path: path.as_str().into(),
            page: 0..12,
            item: 0..12,
        };
        assert_eq!(source.read().unwrap().text, "twelve bytes");
        std::fs::remove_file(&path).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.unwrap().success());
        let (tx, rx) = std::sync::mpsc::channel();
        let reader = source.clone();
        std::thread::spawn(move || {
            let looked = (reader.stamp().is_err(), reader.read().is_err());
            let _ = tx.send((looked, holds(&reader.path, 0, 12).is_err()));
        });
        let answer = rx.recv_timeout(Duration::from_secs(5));
        // Let a reader that did wait go, so the test ends either way.
        let _ = File::options()
            .write(true)
            .custom_flags(NONBLOCK)
            .open(&path);
        assert_eq!(
            answer,
            Ok(((true, true), true)),
            "the reader waited on the pipe"
        );
        let error = source.read().err().unwrap();
        assert!(source.notice(&error).contains("not a regular file"));
        std::fs::remove_file(&path).unwrap();
    }

    /// Command output is raw bytes. Bytes that are not UTF-8 are shown as
    /// replacement characters and the rest of the page is kept.
    #[test]
    fn bytes_that_are_not_text_are_replaced_and_the_page_is_kept() {
        let path = fixture("raw", b"before \xff\xfe\x80 after\n\xe2\x82");
        let source = Source {
            path: path.as_str().into(),
            page: 0..17,
            item: 0..17,
        };
        let text = source.read().unwrap().text;
        assert!(text.starts_with("before \u{fffd}") && text.contains(" after\n"));
        // A page read into a caller's buffer is the same text, and so is
        // one whose control characters are replaced.
        let mut buffer = [0; (PAGE + LOOK) as usize];
        assert_eq!(source.read_into(&mut buffer).unwrap(), text);
        let bytes = b"bell \x07 nul \0 tab\tline\nesc \x1b[1m";
        let path = fixture("control", bytes);
        let source = Source {
            path: path.as_str().into(),
            page: 0..bytes.len() as u64,
            item: 0..bytes.len() as u64,
        };
        let text = source.read().unwrap().text;
        assert_eq!(
            text,
            "bell \u{fffd} nul \u{fffd} tab\tline\nesc \u{fffd}[1m"
        );
        assert_eq!(source.read_into(&mut buffer).unwrap(), text);
    }

    fn fixture(name: &str, bytes: &[u8]) -> String {
        let dir = std::env::temp_dir().join(format!("roost-source-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path.into_os_string().into_string().unwrap()
    }

    /// Lines, one line longer than a page and multi-byte text with no line
    /// feed in reach of a nominal end.
    #[test]
    fn pages_cover_an_item_exactly_once() {
        let mut text = String::from("header outside the item\n");
        let start = text.len() as u64;
        for n in 0..2000 {
            text.push_str(&format!("line {n} of the item\n"));
        }
        text.push_str(&"é".repeat(3 * PAGE as usize / 2));
        text.push('\n');
        text.push_str(&"x".repeat(PAGE as usize + 17));
        let end = text.len() as u64;
        text.push_str("\ntrailer outside the item");
        let path = fixture("cover", text.as_bytes());
        let item = start..end;
        let mut joined = String::new();
        let mut count = 0;
        for page in pages(&item) {
            let source = Source {
                path: path.as_str().into(),
                page,
                item: item.clone(),
            };
            let read = source.read().unwrap();
            assert_eq!(read.offset as usize, joined.len());
            assert!(read.text.len() as u64 <= PAGE + LOOK);
            let mut buffer = [0; (PAGE + LOOK) as usize];
            assert_eq!(source.read_into(&mut buffer).unwrap(), read.text);
            assert!(!read.text.contains('\u{fffd}'), "a page split a character");
            joined.push_str(&read.text);
            count += 1;
        }
        assert!(count > 4);
        assert_eq!(joined, text[start as usize..end as usize]);
    }

    #[test]
    fn a_short_file_is_an_error_and_a_row_round_trips() {
        let path = fixture("short", b"twelve bytes");
        let whole = Source {
            path: path.as_str().into(),
            page: 0..12,
            item: 0..12,
        };
        assert_eq!(whole.read().unwrap().text, "twelve bytes");
        let mut row = String::new();
        whole.encode(&mut row);
        assert_eq!(Source::decode(&row), Some(whole.clone()));
        assert_eq!(Source::decode("plain text"), None);
        assert_eq!(Source::decode("\u{1}0\t9\t0\t5\t/x"), None);
        let before = whole.stamp().unwrap();
        std::fs::write(&path, b"shorter").unwrap();
        assert_ne!(whole.stamp().unwrap(), before);
        assert!(whole.read().is_err());
        assert!(!valid("relative", 0, 1) && !valid("/a", 2, 1) && valid("/a", 1, 1));
        assert!(holds(&path, 0, 7).is_ok() && holds(&path, 0, 8).is_err());
        assert!(holds("/nowhere/at-all", 0, 0).is_err());
        // Arithmetic at the top of the range saturates.
        let top: Vec<_> = pages(&(u64::MAX - 1..u64::MAX)).collect();
        assert_eq!((top.len(), top[0].clone()), (1, u64::MAX - 1..u64::MAX));
        let empty: Vec<_> = pages(&(5..5)).collect();
        assert_eq!((empty.len(), empty[0].clone()), (1, 5..5));
    }
}
