//! Buffer streamed text into whole sentences. A port of the existing
//! `sentence-buffer.py`: complete lines first, then a split after `.`, `!`
//! or `?` followed by whitespace. The tail waits for more text.

#[derive(Default)]
pub struct SentenceBuffer {
    buf: String,
}

impl SentenceBuffer {
    pub fn feed(&mut self, text: &str, out: &mut Vec<String>) {
        self.buf.push_str(text);
        while let Some(n) = self.buf.find('\n') {
            let line: String = self.buf.drain(..=n).collect();
            emit(&line, out);
        }
        loop {
            let mut cut = None;
            let mut previous = '\0';
            for (i, c) in self.buf.char_indices() {
                if c.is_whitespace() && matches!(previous, '.' | '!' | '?') {
                    cut = Some((i, c.len_utf8()));
                    break;
                }
                previous = c;
            }
            let Some((at, len)) = cut else { break };
            let head: String = self.buf.drain(..at + len).collect();
            emit(&head, out);
        }
    }

    pub(crate) fn pending(&self) -> &str {
        &self.buf
    }

    /// End of a block or of the reply: the tail is a sentence.
    pub fn flush(&mut self, out: &mut Vec<String>) {
        let tail = std::mem::take(&mut self.buf);
        emit(&tail, out);
    }
}

fn emit(text: &str, out: &mut Vec<String>) {
    let text = text.trim();
    if !text.is_empty() {
        out.push(text.into());
    }
}

#[cfg(test)]
mod tests {
    use super::SentenceBuffer;

    #[test]
    fn waits_for_whitespace_after_terminator() {
        let mut b = SentenceBuffer::default();
        let mut out = Vec::new();
        b.feed("Keep this page open.", &mut out);
        assert!(out.is_empty());
        b.feed(" I", &mut out);
        assert_eq!(out, ["Keep this page open."]);
        b.feed("’ll explain v1.2 why", &mut out);
        assert_eq!(out.len(), 1);
        b.flush(&mut out);
        assert_eq!(out[1], "I’ll explain v1.2 why");
        b.feed("a. b.\nc", &mut out);
        assert_eq!(out[2], "a. b.");
        b.flush(&mut out);
        assert_eq!(out[3], "c");
    }
}
