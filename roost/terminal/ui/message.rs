use super::*;

// Never treat incoming control bytes as display styles. Only the QAT
// renderer and this diff formatter can build styled rows.
#[expect(
    clippy::disallowed_types,
    reason = "cap cached formatting at eight times the visible body plus 2048 bytes"
)]
pub(super) struct Limited<'a>(pub(super) &'a mut Vec<u8>, pub(super) usize);
impl Write for Limited<'_> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if self.0.len() + b.len() > self.1 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        self.0.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl Message {
    pub(super) fn span(&self) -> usize {
        if self.folded { 1 } else { self.height + 2 }
    }
    pub(super) fn prepare(&mut self, cols: usize, rich: bool) {
        if self.cols == cols {
            return;
        }
        self.cols = cols;
        if self.tool() {
            return self.arrange(cols, rich);
        }
        self.styled.clear();
        if self.kind == "request" {
            if let Some(summary) = reply::Review::compact(&self.body) {
                self.styled.extend_from_slice(summary.as_bytes());
            }
        } else if rich && !self.folded && !self.body.contains('\x1b') {
            let writer = Limited(&mut self.styled, 8 * self.body.len() + 2048);
            if render(&self.body, cols, writer).is_err() {
                self.styled.clear()
            }
        }
        self.height = if self.folded { 1 } else { self.line().count() };
    }
    pub(super) fn line(&self) -> Line<'_> {
        if self.folded {
            plain(self.body.lines().next().unwrap_or(""), self.cols)
        } else if self.styled.is_empty() && !self.tool() {
            plain(&self.body, self.cols)
        } else {
            Line::new(&self.styled, self.cols, Label::Off).with_breaks()
        }
    }
    pub(super) fn toggle(&mut self) {
        if self.tool() {
            self.cols = 0;
            self.folded = !self.folded;
        }
    }
}

pub(super) fn code(
    text: &str,
    lang: &'static roost_markup::lang::Lang,
    dest: impl Write,
) -> io::Result<()> {
    use roost_markup::{highlight::Highlighter, out::Out, style::Depth};
    let mut out = Out::terminal(dest, Depth::Ansi256);
    let mut highlighter = Highlighter::new(lang);
    for line in text.split_inclusive('\n') {
        highlighter.line(line.as_bytes(), &mut out)?;
    }
    out.reset()?;
    out.flush()
}

pub(super) fn render(text: &str, cols: usize, out: impl Write) -> io::Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    if text.trim_start().starts_with(['{', '['])
        && lodestone_json::Value::parse(text.as_bytes()).is_ok()
    {
        return code(text, &roost_markup::lang::JSON, out);
    }
    if text.starts_with("#!") {
        let lang = roost_markup::lang::detect(None, text.as_bytes());
        if lang.kind == roost_markup::lang::Kind::Code {
            return code(text, lang, out);
        }
    }
    blocks::prose(text, cols, out)
}

/// Editing and search must preserve the original text even when highlighting.
#[expect(
    clippy::disallowed_types,
    reason = "one bounded lexer output per visible editor or search result"
)]
pub(super) fn editable<'a>(
    bytes: &'a [u8],
    cols: usize,
    range: std::ops::Range<usize>,
    rich: bool,
    buff: &'a mut Vec<u8>,
) -> (Line<'a>, std::ops::Range<usize>) {
    let head = bytes.trim_ascii_start();
    if rich
        && (matches!(head.first(), Some(b'{' | b'['))
            || head.starts_with(b"#!")
            || bytes.contains(&b'\x60')
            || bytes.contains(&b'~'))
    {
        buff.clear();
        if let Ok(Some(mapped)) =
            roost_markup::source(bytes, range.clone(), Limited(buff, 8 * bytes.len() + 2048))
        {
            return (Line::new(buff, cols, Label::Off).with_breaks(), mapped);
        }
    }
    (Line::plain(bytes, cols, Label::Off).with_breaks(), range)
}
