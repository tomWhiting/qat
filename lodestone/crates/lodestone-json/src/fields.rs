//! Incremental projection of top-level names and string values. No caller
//! needs to retain the whole record to search a long text field.
use super::{Error, Grammar, Observer, decode_window};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Name,
    Text,
}

/// Stream decoded UTF-8, preserving isolated surrogate escapes as in
/// `decode_prefix`. Output is provisional until `finish` succeeds.
pub struct FieldScanner {
    grammar: Grammar,
    part: Option<Field>,
    at: u64,
    tail: [u8; 12],
    held: usize,
}

impl Default for FieldScanner {
    fn default() -> Self {
        Self {
            grammar: Grammar::new(),
            part: None,
            at: 0,
            tail: [0; 12],
            held: 0,
        }
    }
}

impl FieldScanner {
    /// Each top-level object key produces a name. Only string values
    /// produce text. The last piece of each string carries `true` and can
    /// be empty. Nested members are ignored.
    ///
    /// # Errors
    /// Discard this scanner and provisional data on malformed JSON.
    pub fn feed(
        &mut self,
        bytes: &[u8],
        emit: impl FnMut(Field, &[u8], bool),
    ) -> Result<(), Error> {
        let mut parts = Parts {
            bytes,
            base: self.at,
            part: self.part,
            start: 0,
            tail: &mut self.tail,
            held: &mut self.held,
            emit,
        };
        self.grammar.feed(bytes, &mut parts)?;
        parts.send(bytes.len(), false);
        self.part = parts.part;
        self.at += bytes.len() as u64;
        Ok(())
    }

    /// # Errors
    /// Reject an incomplete or malformed record.
    pub fn finish(self) -> Result<(), Error> {
        // Only an unquoted number can finish at EOF.
        self.grammar.finish(&mut End)
    }
}

struct End;
impl Observer for End {
    fn key_start(&mut self, _: usize, _: u64) {}
    fn key_end(&mut self, _: usize, _: u64) {}
    fn begin(&mut self, _: usize, _: bool, _: u8, _: u64) {}
    fn end(&mut self, _: usize, _: u64) {}
}

struct Parts<'a, F> {
    bytes: &'a [u8],
    base: u64,
    part: Option<Field>,
    start: usize,
    tail: &'a mut [u8; 12],
    held: &'a mut usize,
    emit: F,
}

impl<F: FnMut(Field, &[u8], bool)> Parts<'_, F> {
    fn local(&self, at: u64) -> usize {
        usize::try_from(at - self.base).expect("position within this input slice")
    }
    fn send(&mut self, end: usize, last: bool) {
        let Some(part) = self.part else { return };
        let mut rest = &self.bytes[self.start..end];
        if *self.held == 0 && !rest.contains(&b'\\') && std::str::from_utf8(rest).is_ok() {
            (self.emit)(part, rest, last);
            if last {
                self.part = None;
            }
            return;
        }
        // At most eleven source bytes can straddle a cut (a UTF-16 pair).
        let mut buf = [0_u8; 4096];
        let mut decoded = [0_u8; 4096];
        while !rest.is_empty() || (last && *self.held > 0) {
            let take = rest.len().min(buf.len() - *self.held);
            let n = *self.held + take;
            buf[..*self.held].copy_from_slice(&self.tail[..*self.held]);
            buf[*self.held..n].copy_from_slice(&rest[..take]);
            rest = &rest[take..];
            let (written, used) = decode_window(&buf[..n], !rest.is_empty() || !last, &mut decoded);
            if written > 0 {
                (self.emit)(part, &decoded[..written], false);
            }
            *self.held = n - used;
            self.tail[..*self.held].copy_from_slice(&buf[used..n]);
            if rest.is_empty() {
                break;
            }
        }
        if last {
            (self.emit)(part, &[], true);
            self.part = None;
        }
    }
}

impl<F: FnMut(Field, &[u8], bool)> Observer for Parts<'_, F> {
    fn key_start(&mut self, level: usize, pos: u64) {
        if level == 1 {
            self.start = self.local(pos) + 1;
            self.part = Some(Field::Name);
        }
    }
    fn key_end(&mut self, level: usize, end: u64) {
        if level == 1 {
            self.send(self.local(end) - 1, true);
        }
    }
    fn begin(&mut self, level: usize, member: bool, b: u8, pos: u64) {
        if level == 1 && member && b == b'"' {
            self.start = self.local(pos) + 1;
            self.part = Some(Field::Text);
        }
    }
    fn end(&mut self, level: usize, end: u64) {
        if level == 1 && self.part.is_some() {
            self.send(self.local(end) - 1, true);
        }
    }
}
