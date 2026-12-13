//! Retain one decoder snapshot per interval instead of one origin per byte.
//! The host caps the whole record before constructing a map.
use lodestone_json::{Decoder, TextError, Value};

pub struct Text<'a> {
    pub bytes: Vec<u8>,
    next: Option<Decoder<'a>>,
    blocks: Vec<(usize, Decoder<'a>)>,
    end: u64,
}

impl<'a> Text<'a> {
    pub fn new(token: Value<'a>) -> Result<Self, TextError> {
        let decoder = token.decoder()?;
        Ok(Self {
            bytes: Vec::with_capacity(token.raw().len() - 2),
            next: Some(decoder),
            blocks: Vec::new(),
            end: token.span().end - 1,
        })
    }

    /// Finish validation before the matcher can publish any prefix.
    pub fn prepare(&mut self) -> Result<bool, TextError> {
        let Some(cursor) = &mut self.next else {
            return Ok(true);
        };
        self.blocks.push((self.bytes.len(), cursor.clone()));
        if cursor.advance(|_, part| self.bytes.extend_from_slice(part))? {
            self.next = None;
        }
        Ok(false)
    }

    /// A decoded boundary inside a multi-byte escape has no source spelling.
    pub fn boundary(&self, at: usize) -> Result<u64, TextError> {
        if at == self.bytes.len() {
            return Ok(self.end);
        }
        let after = self.blocks.partition_point(|(start, _)| *start <= at);
        let (mut pos, mut cursor) = self.blocks[..after]
            .last()
            .ok_or(TextError::OutOfBounds)?
            .clone();
        let mut found = Err(TextError::OutOfBounds);
        cursor.advance(|source, part| {
            if (pos..pos + part.len()).contains(&at) {
                found = if at == pos || source.end - source.start == part.len() as u64 {
                    Ok(source.start + (at - pos) as u64)
                } else {
                    Err(TextError::SplitEscape(at))
                };
            }
            pos += part.len();
        })?;
        found
    }
}
