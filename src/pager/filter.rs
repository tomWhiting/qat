//! A filter draft is separate from the active projection. Only Enter can
//! change membership. Discarding a draft requires no source replay.
use super::Pager;
use lodestone_jq::{CompileError, MAX_QUERY_BYTES, Query};
use qat_session::Keys;
use qat_view::rows::suffix;
use std::io::{self, Write};

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "only the open draft, capped by the reader and compiler"
)]
pub(super) struct Prompt {
    bytes: Vec<u8>,
    rejected: bool,
    error: Option<CompileError>,
}

impl Prompt {
    pub fn draw(&self, cols: usize, out: &mut impl Write) -> io::Result<()> {
        let mut buf = [0; 80];
        let mut label = &mut buf[..];
        label.write_all(b"filter jq ")?;
        let text = str::from_utf8(&self.bytes);
        match self.error {
            Some(CompileError::Syntax(at)) => write!(label, "syntax at {at}  ")?,
            Some(CompileError::Operations(at)) => write!(label, "operation limit at {at}  ")?,
            Some(CompileError::QueryBytes) => label.write_all(b"too long  ")?,
            None if self.rejected => label.write_all(b"too long (Ctrl-U clears)  ")?,
            None if text.is_err() => label.write_all(b"invalid UTF-8  ")?,
            None if self.bytes.is_empty() => label.write_all(b"Enter clears  Esc cancels")?,
            None => (),
        }
        let n = (80 - label.len()).min(cols);
        out.write_all(&buf[..n])?;
        out.write_all(suffix(text.unwrap_or_default(), cols - n).as_bytes())
    }
}

impl Pager {
    pub(super) fn edit_filter(&mut self, byte: u8, keys: &mut Keys) -> io::Result<()> {
        let prompt = self.filter_prompt.as_mut().expect("active draft");
        let limit = self.search.limit.min(MAX_QUERY_BYTES);
        prompt.error = None;
        match byte {
            27 => {
                keys.feed(byte);
                self.filter_prompt = None;
            }
            b'\r' | b'\n' => {
                let Ok(text) = str::from_utf8(&prompt.bytes) else {
                    return Ok(());
                };
                if prompt.rejected {
                    return Ok(());
                }
                if !text.is_empty()
                    && let Err(e) = Query::compile(text)
                {
                    prompt.error = Some(e);
                    return Ok(());
                }
                self.search.cancel();
                self.scratch.hit = None;
                let prompt = self.filter_prompt.take().expect("draft");
                if self.records() {
                    let view = self.records.as_mut().expect("active");
                    view.replace(
                        prompt.bytes,
                        self.top.byte,
                        &mut self.inputs.docs[self.top.file].pages,
                    )?;
                } else if !prompt.bytes.is_empty() {
                    self.open_records()?;
                    self.records
                        .as_mut()
                        .expect("opened")
                        .activate(prompt.bytes);
                }
            }
            21 => {
                prompt.bytes.clear();
                prompt.rejected = false;
            }
            8 | 127 => {
                if !prompt.rejected {
                    while prompt.bytes.pop().is_some_and(|b| b & 0xc0 == 0x80) {}
                }
                prompt.rejected = false;
            }
            0..=31 => (),
            _ if prompt.bytes.len() == limit => prompt.rejected = true,
            _ if !prompt.rejected => {
                if prompt.bytes.capacity() == 0 {
                    prompt
                        .bytes
                        .try_reserve_exact(limit)
                        .map_err(io::Error::other)?;
                }
                prompt.bytes.push(byte);
            }
            _ => (),
        }
        Ok(())
    }
}
