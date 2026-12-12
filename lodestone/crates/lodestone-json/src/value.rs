//! Borrowed views of an immutable, fully validated record. Subsequent
//! traversal can skip subtrees by delimiters without validating again.
use super::{Error, Scanner, unit};
use std::ops::Range;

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
        let mut scanner = Scanner::new();
        scanner.feed(bytes, |_| {})?;
        scanner.finish(|_| {})?;
        let rest = bytes.trim_ascii_start();
        Ok(Self {
            offset: (bytes.len() - rest.len()) as u64,
            raw: rest.trim_ascii_end(),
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
        if self.raw[0] != b'"' {
            return false;
        }
        let interior = &self.raw[1..self.raw.len() - 1];
        if !interior.contains(&b'\\') {
            return interior == expected.as_bytes();
        }
        str::from_utf8(interior).is_ok_and(|s| {
            let mut units = s.encode_utf16();
            std::iter::from_fn(|| unit(&mut units)).eq(expected.encode_utf16())
        })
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
        let bytes = self.parent.raw;
        if !matches!(bytes[0], b'[' | b'{') {
            return None;
        }
        let mut start = skip(bytes, self.cursor);
        if start == bytes.len() - 1 {
            return None;
        }
        let key = if bytes[0] == b'{' {
            let end = string_end(bytes, start);
            let name = self.parent.part(start..end);
            start = skip(bytes, skip(bytes, end) + 1);
            Some(name)
        } else {
            None
        };
        let end = value_end(bytes, start);
        self.cursor = skip(bytes, end);
        if bytes[self.cursor] == b',' {
            self.cursor += 1;
        }
        Some(Child {
            key,
            value: self.parent.part(start..end),
        })
    }
}

const fn skip(bytes: &[u8], mut i: usize) -> usize {
    while bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

const fn string_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    loop {
        match bytes[i] {
            b'"' => return i + 1,
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
}

// Only called on a validated child. Its parent supplies a delimiter
// even for the last number. Quoted brackets cannot affect the depth.
const fn value_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    let mut depth = 0usize;
    loop {
        match bytes[i] {
            b'"' => {
                i = string_end(bytes, i);
                if depth == 0 {
                    return i;
                }
                continue;
            }
            b'[' | b'{' => depth += 1,
            b',' | b']' | b'}' | b' ' | b'\r' | b'\n' | b'\t' if depth == 0 => return i,
            b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => (),
        }
        i += 1;
    }
}
