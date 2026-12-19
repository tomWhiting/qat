//! Incremental `text/event-stream` decoding.
//!
//! Bytes go in through [`SseDecoder::feed`] in any chunking and events come
//! out; the same bytes give the same events however they are split.
//!
//! Parsing follows the WHATWG event-stream rules for lines (CRLF, LF or CR),
//! the leading byte order mark, comments and fields, with three deliberate
//! differences that match what SDK decoders expose to callers:
//!
//! - A blank line dispatches an event when any `data`, `event`, `id` or
//!   `retry` field was seen since the last dispatch. WHATWG drops an event
//!   with no `data` line; here it is delivered with empty `data`.
//! - [`SseDecoder::finish`] delivers an event that the stream ended without
//!   terminating. WHATWG discards it; SDK decoders flush at end of stream.
//! - `id` and `retry` are reported on the event that carried them and are not
//!   remembered for later events.
//!
//! Memory is bounded: the unterminated line plus the fields collected for the
//! pending event may not exceed the limit, or decoding fails with
//! [`SseError::TooLarge`]. A failure is final for the decoder.

use std::fmt;

const DEFAULT_LIMIT: usize = 16 * 1024 * 1024;

/// One dispatched event. `data` holds the `data` lines joined with `\n`.
#[derive(Debug, Clone, PartialEq)]
pub struct SseEvent {
    pub event: Option<String>,
    pub data: String,
    pub id: Option<String>,
    pub retry: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SseError {
    /// The pending line and event exceeded the decoder's limit.
    TooLarge,
    /// A line was not valid UTF-8.
    Utf8,
}

impl fmt::Display for SseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SseError::TooLarge => "event stream: pending event exceeds the size limit",
            SseError::Utf8 => "event stream: line is not valid UTF-8",
        })
    }
}

impl std::error::Error for SseError {}

pub struct SseDecoder {
    limit: usize,
    line: Vec<u8>,
    /// The previous byte was a CR that ended a line; a following LF belongs to it.
    after_cr: bool,
    first_line: bool,
    event: Option<String>,
    data: String,
    data_lines: usize,
    id: Option<String>,
    retry: Option<u64>,
    pending: bool,
    failed: Option<SseError>,
}

impl Default for SseDecoder {
    fn default() -> Self {
        SseDecoder::new()
    }
}

impl SseDecoder {
    pub fn new() -> SseDecoder {
        SseDecoder::with_limit(DEFAULT_LIMIT)
    }

    /// A decoder that holds at most `max_event_bytes` for one event: the bytes
    /// of the unterminated line plus the `data`, `event` and `id` text already
    /// collected for the pending event.
    pub fn with_limit(max_event_bytes: usize) -> SseDecoder {
        SseDecoder {
            limit: max_event_bytes,
            line: Vec::new(),
            after_cr: false,
            first_line: true,
            event: None,
            data: String::new(),
            data_lines: 0,
            id: None,
            retry: None,
            pending: false,
            failed: None,
        }
    }

    fn held(&self) -> usize {
        self.data.len()
            + self.event.as_ref().map_or(0, String::len)
            + self.id.as_ref().map_or(0, String::len)
    }

    fn fail(&mut self, error: SseError) -> Result<(), SseError> {
        self.failed = Some(error);
        Err(error)
    }

    /// Consumes a chunk, appending each completed event to `out`.
    pub fn feed(&mut self, bytes: &[u8], out: &mut Vec<SseEvent>) -> Result<(), SseError> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        for byte in bytes.iter().copied() {
            let after_cr = std::mem::replace(&mut self.after_cr, false);
            match byte {
                b'\n' if after_cr => {}
                b'\n' => self.end_line(out)?,
                b'\r' => {
                    self.after_cr = true;
                    self.end_line(out)?;
                }
                byte => {
                    if self.line.len() + self.held() >= self.limit {
                        return self.fail(SseError::TooLarge);
                    }
                    self.line.push(byte);
                }
            }
        }
        Ok(())
    }

    /// Ends the stream: an unterminated line is taken as complete and a
    /// pending event is delivered. The decoder is then ready for a new stream.
    pub fn finish(&mut self, out: &mut Vec<SseEvent>) -> Result<(), SseError> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        if !self.line.is_empty() {
            self.end_line(out)?;
        }
        self.dispatch(out);
        self.after_cr = false;
        self.first_line = true;
        Ok(())
    }

    fn dispatch(&mut self, out: &mut Vec<SseEvent>) {
        let event = SseEvent {
            event: self.event.take(),
            data: std::mem::take(&mut self.data),
            id: self.id.take(),
            retry: self.retry.take(),
        };
        self.data_lines = 0;
        if std::mem::replace(&mut self.pending, false) {
            out.push(event);
        }
    }

    fn end_line(&mut self, out: &mut Vec<SseEvent>) -> Result<(), SseError> {
        let bytes = std::mem::take(&mut self.line);
        let mut line = bytes.as_slice();
        if std::mem::replace(&mut self.first_line, false) {
            line = line.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(line);
        }
        let Ok(line) = std::str::from_utf8(line) else {
            return self.fail(SseError::Utf8);
        };
        if line.is_empty() {
            self.dispatch(out);
            return Ok(());
        }
        let (name, value) = match line.split_once(':') {
            Some(("", _)) => return Ok(()),
            Some((name, value)) => (name, value.strip_prefix(' ').unwrap_or(value)),
            None => (line, ""),
        };
        match name {
            "data" => {
                if self.data_lines > 0 {
                    self.data.push('\n');
                }
                self.data.push_str(value);
                self.data_lines += 1;
                self.pending = true;
            }
            "event" => {
                self.event = Some(value.to_owned());
                self.pending = true;
            }
            "id" => {
                if !value.contains('\0') {
                    self.id = Some(value.to_owned());
                    self.pending = true;
                }
            }
            "retry" => {
                // Digits only; a value too large for `u64` is ignored like any other invalid one.
                if !value.is_empty()
                    && value.bytes().all(|b| b.is_ascii_digit())
                    && let Ok(retry) = value.parse()
                {
                    self.retry = Some(retry);
                    self.pending = true;
                }
            }
            _ => {}
        }
        if self.held() > self.limit {
            return self.fail(SseError::TooLarge);
        }
        Ok(())
    }
}
