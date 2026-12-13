//! Borrowed views of an immutable, fully validated record. Subsequent
//! traversal can skip subtrees by delimiters without validating again.
use super::{CHECKPOINT_BYTES, Cancelled, Error, Grammar, Observer, text::TextMatch};
use std::ops::Range;

/// A stopped validation has no usable prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    Invalid(Error),
    Cancelled,
}

// Learn both bounds during validation. Trimming the record afterwards
// would create another uninterruptible pass over long whitespace runs.
#[derive(Default)]
struct Root {
    start: usize,
    end: usize,
}

impl Observer for Root {
    fn key_start(&mut self, _: usize, _: u64) {}
    fn key_end(&mut self, _: usize, _: u64) {}
    fn begin(&mut self, level: usize, _: bool, _: u8, pos: u64) {
        if level == 0 {
            self.start = usize::try_from(pos).expect("root in one slice");
        }
    }
    fn end(&mut self, level: usize, pos: u64) {
        if level == 0 {
            self.end = usize::try_from(pos).expect("root in one slice");
        }
    }
}

/// One complete token or container, excluding surrounding whitespace.
#[derive(Clone, Copy, Debug)]
pub struct Value<'a> {
    raw: &'a [u8],
    offset: u64,
}

impl<'a> Value<'a> {
    /// Validate exactly one JSON value before returning a view.
    ///
    /// # Errors
    /// Reject invalid, incomplete or over-depth input, including trailing bytes.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        match Self::parse_with(bytes, || false) {
            Ok(value) => Ok(value),
            Err(ParseError::Invalid(error)) => Err(error),
            Err(ParseError::Cancelled) => unreachable!("unconditional parse"),
        }
    }

    /// Validate in source order with a check before each [`CHECKPOINT_BYTES`]
    /// block and before publishing the result. No provisional value escapes.
    ///
    /// # Errors
    /// Return the first observed cancellation or validation error.
    pub fn parse_with(
        bytes: &'a [u8],
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Self, ParseError> {
        let mut grammar = Grammar::new();
        let mut root = Root::default();
        for part in bytes.chunks(CHECKPOINT_BYTES) {
            if cancelled() {
                return Err(ParseError::Cancelled);
            }
            grammar.feed(part, &mut root).map_err(ParseError::Invalid)?;
        }
        if cancelled() {
            return Err(ParseError::Cancelled);
        }
        grammar.finish(&mut root).map_err(ParseError::Invalid)?;
        Ok(Self {
            raw: &bytes[root.start..root.end],
            offset: root.start as u64,
        })
    }

    #[must_use]
    pub const fn raw(self) -> &'a [u8] {
        self.raw
    }

    /// Byte range in the original input to [`Self::parse`].
    #[must_use]
    pub const fn span(self) -> Range<u64> {
        self.offset..self.offset + self.raw.len() as u64
    }

    /// Exact decoded string equality. No normalisation or replacement.
    #[must_use]
    pub fn equals_str(self, expected: &str) -> bool {
        match self.equals_str_with(expected, || false) {
            Ok(equal) => equal,
            Err(Cancelled) => unreachable!("unconditional equality"),
        }
    }

    /// Compare a validated token to decoded text with bounded scan intervals.
    ///
    /// # Errors
    /// Return [Cancelled] when the caller interrupts comparison.
    pub fn equals_str_with(
        self,
        expected: &str,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<bool, Cancelled> {
        if cancelled() {
            return Err(Cancelled);
        }
        if self.raw[0] != b'"' {
            return Ok(false);
        }
        let interior = &self.raw[1..self.raw.len() - 1];
        if interior.len() <= CHECKPOINT_BYTES && !interior.contains(&b'\\') {
            return Ok(interior == expected.as_bytes());
        }
        let mut matcher = TextMatch::new(expected);
        for (index, part) in interior.chunks(CHECKPOINT_BYTES).enumerate() {
            if index != 0 && cancelled() {
                return Err(Cancelled);
            }
            if !part.iter().all(|&b| matcher.push(b)) {
                return Ok(false);
            }
        }
        Ok(matcher.complete())
    }

    /// Immediate children, preserving object order and duplicate names.
    /// Scalar values have no children.
    #[must_use]
    pub const fn children(self) -> Children<'a> {
        Children {
            parent: self,
            cursor: 1,
        }
    }

    fn part(self, range: Range<usize>) -> Self {
        Self {
            offset: self.offset + range.start as u64,
            raw: &self.raw[range],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Child<'a> {
    /// The quoted key in an object, absent in an array.
    pub key: Option<Value<'a>>,
    pub value: Value<'a>,
}

pub struct Children<'a> {
    parent: Value<'a>,
    cursor: usize,
}

impl<'a> Iterator for Children<'a> {
    type Item = Child<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let Ok(child) = self.step(&mut Free);
        child
    }
}

impl<'a> Children<'a> {
    /// The next child, as [`Iterator::next`] would return it, with a check
    /// before the scan and again before the cursor passes each further
    /// [`CHECKPOINT_BYTES`] of padding, key and nested contents. The count
    /// restarts on every call. A finished walk scans nothing and returns
    /// `Ok(None)` without a check.
    ///
    /// # Errors
    /// Return [`Cancelled`] on the first true check and finish the walk.
    /// Neither entry point produces a later child.
    pub fn next_with(
        &mut self,
        cancelled: impl FnMut() -> bool,
    ) -> Result<Option<Child<'a>>, Cancelled> {
        self.checked(cancelled, Self::step)
    }

    fn checked<F: FnMut() -> bool, T>(
        &mut self,
        mut cancelled: F,
        scan: impl FnOnce(&mut Self, &mut Polled<F>) -> Result<Option<T>, Cancelled>,
    ) -> Result<Option<T>, Cancelled> {
        let bytes = self.parent.raw;
        let last = bytes.len() - 1;
        if !matches!(bytes[0], b'[' | b'{') || self.cursor == last {
            return Ok(None);
        }
        let result = if cancelled() {
            Err(Cancelled)
        } else {
            scan(
                self,
                &mut Polled {
                    left: CHECKPOINT_BYTES,
                    cancelled,
                },
            )
        };
        if result.is_err() {
            self.cursor = last;
        }
        result
    }

    // The single traversal for both entry points. Read the delimiter under
    // the cursor freely. Account for every byte the cursor moves past.
    fn step<P: Pace>(&mut self, pace: &mut P) -> Result<Option<Child<'a>>, P::Stop> {
        let bytes = self.parent.raw;
        if !matches!(bytes[0], b'[' | b'{') {
            return Ok(None);
        }
        let start = skip(bytes, self.cursor, pace)?;
        if start == bytes.len() - 1 {
            // Remember padding before the end instead of rescanning it.
            self.cursor = start;
            return Ok(None);
        }
        let (key, start) = if bytes[0] == b'{' {
            let (name, value) = member(self.parent, start, pace)?;
            (Some(name), value)
        } else {
            (None, start)
        };
        let end = value_end(bytes, start, pace)?;
        self.cursor = after(bytes, end, pace)?;
        Ok(Some(Child {
            key,
            value: self.parent.part(start..end),
        }))
    }
}

/// Two independent field lookups on the same object. Missing fields
/// remain distinct from explicit nulls. Spans refer to the original input.
#[derive(Clone, Copy, Debug)]
pub struct Pair<'a> {
    pub object: Value<'a>,
    pub fields: [Option<Value<'a>>; 2],
    left: usize,
}

impl Pair<'_> {
    /// Compare the first field while still in the same scan interval.
    /// Missing fields and non-strings never match. If the comparison
    /// cannot fit, start a new checked interval before looking at it.
    ///
    /// # Errors
    /// Return [Cancelled] if a required check interrupts comparison.
    pub fn first_equals_with(
        self,
        expected: &str,
        cancelled: impl FnMut() -> bool,
    ) -> Result<bool, Cancelled> {
        let Some(value) = self.fields[0] else {
            return Ok(false);
        };
        if value.raw.len() <= self.left {
            Ok(value.equals_str(expected))
        } else {
            value.equals_str_with(expected, cancelled)
        }
    }
}

impl<'a> Children<'a> {
    /// Take the next array element if it is an object. Resolve both
    /// decoded names in one pass, keeping the last occurrence of each.
    /// On a non-object or end, return Ok(None) without moving the cursor.
    ///
    /// # Errors
    /// As with [`Self::next_with`], cancellation finishes the walk.
    pub fn try_pair_with(
        &mut self,
        names: [&str; 2],
        cancelled: impl FnMut() -> bool,
    ) -> Result<Option<Pair<'a>>, Cancelled> {
        if self.parent.raw[0] != b'[' {
            return Ok(None);
        }
        self.checked(cancelled, |walk, pace| walk.pair(names, pace))
    }

    fn pair(
        &mut self,
        names: [&str; 2],
        pace: &mut Polled<impl FnMut() -> bool>,
    ) -> Result<Option<Pair<'a>>, Cancelled> {
        let bytes = self.parent.raw;
        let start = skip(bytes, self.cursor, pace)?;
        if bytes[start] != b'{' {
            return Ok(None);
        }
        pace.spend(1)?;
        let mut pos = skip(bytes, start + 1, pace)?;
        let mut fields = [None, None];
        while bytes[pos] != b'}' {
            let (name, at) = member(self.parent, pos, pace)?;
            let end = value_end(bytes, at, pace)?;
            for (slot, key) in fields.iter_mut().zip(names) {
                let matches = if name.raw.len() <= CHECKPOINT_BYTES {
                    name.equals_str(key)
                } else {
                    name.equals_str_with(key, &mut pace.cancelled)?
                };
                if matches {
                    *slot = Some(self.parent.part(at..end));
                }
            }
            pos = after(bytes, end, pace)?;
            pos = skip(bytes, pos, pace)?;
        }
        pace.spend(1)?;
        self.cursor = after(bytes, pos + 1, pace)?;
        Ok(Some(Pair {
            object: self.parent.part(start..pos + 1),
            fields,
            left: pace.left,
        }))
    }
}

// Both callers start at a validated member's opening quote.
fn member<'a, P: Pace>(
    parent: Value<'a>,
    start: usize,
    pace: &mut P,
) -> Result<(Value<'a>, usize), P::Stop> {
    let end = string_end(parent.raw, start, pace)?;
    let colon = skip(parent.raw, end, pace)?;
    pace.spend(1)?;
    Ok((parent.part(start..end), skip(parent.raw, colon + 1, pace)?))
}

fn after<P: Pace>(bytes: &[u8], end: usize, pace: &mut P) -> Result<usize, P::Stop> {
    let mut pos = skip(bytes, end, pace)?;
    if bytes[pos] == b',' {
        pace.spend(1)?;
        pos += 1;
    }
    Ok(pos)
}

/// Called before the cursor moves past `bytes` more source bytes.
trait Pace {
    type Stop;
    fn spend(&mut self, bytes: usize) -> Result<(), Self::Stop>;
}

/// [`Iterator::next`] keeps no account and has no way to stop.
struct Free;

impl Pace for Free {
    type Stop = std::convert::Infallible;

    #[inline]
    fn spend(&mut self, _: usize) -> Result<(), Self::Stop> {
        Ok(())
    }
}

/// Check again once the next unit no longer fits in the interval. A unit
/// is one byte or an escape pair, so a check never falls inside an escape.
struct Polled<F> {
    left: usize,
    cancelled: F,
}

impl<F: FnMut() -> bool> Pace for Polled<F> {
    type Stop = Cancelled;

    #[inline]
    fn spend(&mut self, bytes: usize) -> Result<(), Cancelled> {
        if bytes > self.left {
            if (self.cancelled)() {
                return Err(Cancelled);
            }
            self.left = CHECKPOINT_BYTES;
        }
        self.left -= bytes;
        Ok(())
    }
}

fn skip<P: Pace>(bytes: &[u8], mut i: usize, pace: &mut P) -> Result<usize, P::Stop> {
    while bytes[i].is_ascii_whitespace() {
        pace.spend(1)?;
        i += 1;
    }
    Ok(i)
}

fn string_end<P: Pace>(bytes: &[u8], start: usize, pace: &mut P) -> Result<usize, P::Stop> {
    pace.spend(1)?;
    let mut i = start + 1;
    loop {
        let unit = match bytes[i] {
            b'"' => {
                pace.spend(1)?;
                return Ok(i + 1);
            }
            b'\\' => 2,
            _ => 1,
        };
        pace.spend(unit)?;
        i += unit;
    }
}

// Only called on a validated child. Its parent supplies a delimiter
// even for the last number. Quoted brackets cannot affect the depth.
fn value_end<P: Pace>(bytes: &[u8], start: usize, pace: &mut P) -> Result<usize, P::Stop> {
    let mut i = start;
    let mut depth = 0usize;
    loop {
        match bytes[i] {
            b'"' => {
                i = string_end(bytes, i, pace)?;
                if depth == 0 {
                    return Ok(i);
                }
                continue;
            }
            b'[' | b'{' => depth += 1,
            b',' | b']' | b'}' | b' ' | b'\r' | b'\n' | b'\t' if depth == 0 => return Ok(i),
            b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    pace.spend(1)?;
                    return Ok(i + 1);
                }
            }
            _ => (),
        }
        pace.spend(1)?;
        i += 1;
    }
}
