//! Opt-in tags on the ordered byte machine. Captures never affect future
//! transitions, so the first visit still wins at each merge.
use super::{Cursor, Error, ErrorKind, Order, Regex, Stream, compile, parse};
use std::ops::RangeInclusive;

/// Maximum number of capturing pairs in a pattern. Group zero (the
/// entire match) is always available in addition to these groups.
pub const GROUP_LIMIT: usize = 8;

/// A resumable search on a complete byte domain with capture registers.
pub type CaptureCursor<'a> = Cursor<'a, GROUP_LIMIT>;
/// A resumable capture search over contiguous reads.
pub type CaptureStream = Stream<GROUP_LIMIT>;

#[derive(Debug, Clone, Default)]
pub struct Groups {
    #[expect(
        clippy::disallowed_types,
        reason = "each distinct ASCII name is stored once, together bounded by pattern length"
    )]
    names: [Option<Box<str>>; GROUP_LIMIT],
    len: usize,
}

impl Groups {
    fn index(&self, name: &str) -> Option<usize> {
        self.names[..self.len]
            .iter()
            .position(|entry| entry.as_deref() == Some(name))
    }

    pub(super) fn add(&mut self, name: Option<&str>) -> Result<usize, ErrorKind> {
        if name.is_some_and(|s| self.index(s).is_some()) {
            return Err(ErrorKind::Syntax);
        }
        let slot = self.len;
        let entry = self.names.get_mut(slot).ok_or(ErrorKind::Limit)?;
        *entry = name.map(Into::into);
        self.len += 1;
        Ok(slot)
    }
}

/// An immutable program for extracting numbered and named byte spans.
/// `(...)` and `(?<name>...)` capture in opening order. `(?:...)` only
/// groups. The most recent participation on the winning path survives.
///
/// ```
/// use lodestone_regex::{CaptureRegex, Order, Progress};
/// let re = CaptureRegex::new(br"id=(?<number>\d+)(;)?").expect("valid pattern");
/// let mut cursor = re.scan(b"user id=9021", Order::Forward).with_budget(512);
/// assert_eq!(cursor.resume(512), Progress::Hit(5..12));
/// let number = re.group_index("number").expect("named group");
/// assert_eq!(cursor.get(number), Some(8..12));
/// assert_eq!(cursor.get(2), None);
/// ```
#[derive(Debug, Clone)]
pub struct CaptureRegex {
    program: Regex,
    groups: Groups,
}

impl CaptureRegex {
    /// Compile with at most [`GROUP_LIMIT`] captures. Names are unique,
    /// case sensitive and match `[A-Za-z_][A-Za-z0-9_]*`.
    ///
    /// # Errors
    /// Reports the same failures as [`Regex::new`], plus illegal names,
    /// duplicate names, too many groups or a capture inside lookaround.
    /// Each emitted pair of tags costs two instructions.
    pub fn new(pattern: &[u8]) -> Result<Self, Error> {
        let mut groups = Groups::default();
        let expr = parse::with_groups(pattern, Some(&mut groups))?;
        let program = compile::program(&expr, pattern.len())?;
        Ok(Self { program, groups })
    }

    /// Number of groups excluding the entire match.
    #[must_use]
    pub const fn group_count(&self) -> usize {
        self.groups.len
    }

    /// One-based index of a named group.
    #[must_use]
    pub fn group_index(&self, name: &str) -> Option<usize> {
        self.groups.index(name).map(|index| index + 1)
    }

    /// Search the original byte domain. Call [`CaptureCursor::get`] after a hit.
    #[must_use]
    pub fn scan<'a>(&'a self, input: &'a [u8], order: Order) -> CaptureCursor<'a> {
        Cursor::new(&self.program, input, order)
    }

    /// Restrict eligible starts while retaining absolute assertion context.
    /// The stream keeps capture offsets only. The caller retains matched bytes.
    #[must_use]
    pub fn stream(&self, order: Order, starts: RangeInclusive<usize>) -> CaptureStream {
        Stream::new(&self.program, order, &starts)
    }
}
