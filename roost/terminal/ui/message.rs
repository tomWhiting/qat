use super::*;
use roost_core::source::{Source, Stamp};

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
/// One page of an item whose text the backend keeps in a file.
pub(super) struct Held {
    pub(super) source: Source,
    /// The file as it was when `body` or the cached height was made.
    /// `None` after a failed read, so the next look tries again.
    stamp: Option<Stamp>,
    /// Where `body` starts within the item, for naming a passage.
    pub(super) offset: u64,
    loaded: bool,
}
impl Held {
    #[expect(clippy::disallowed_types, reason = "one small record per file page")]
    pub(super) fn new(source: Source) -> Box<Self> {
        Box::new(Self {
            source,
            stamp: None,
            offset: 0,
            loaded: false,
        })
    }
    /// The size of an item of more than one page, for its one heading.
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "one short heading label"
    )]
    pub(super) fn size(&self) -> Option<String> {
        let n = self.source.len();
        (n > roost_core::source::PAGE).then(|| {
            if n >= 1 << 20 {
                format!("{:.1} MiB", n as f64 / (1 << 20) as f64)
            } else {
                format!("{:.1} KiB", n as f64 / 1024.0)
            }
        })
    }
}
#[expect(clippy::disallowed_types, reason = "one page of at most 68 KiB")]
impl Message {
    /// Bring a page kept in a file up to date before it is measured at
    /// `cols`. The file's size and time are compared on every look, so an
    /// edit shows on the next draw and no stale height or text survives.
    /// The bytes are read only when they changed or the page has to be
    /// laid out. A height already known at this width needs no read.
    pub(super) fn current(&mut self, cols: usize) {
        let Some(held) = &mut self.file else {
            return;
        };
        let now = held.source.stamp().ok();
        if now.is_some() && now == held.stamp && (held.loaded || self.cols == cols) {
            return;
        }
        let text = match held.source.read() {
            Ok(read) => {
                (held.stamp, held.offset) = (Some(read.stamp), read.offset);
                read.text
            }
            Err(error) => {
                (held.stamp, held.offset) = (None, 0);
                held.source.notice(&error)
            }
        };
        let changed = held.loaded && self.body != text;
        if changed || !held.loaded {
            // The styled copy went with the text, so lay it out again.
            self.cols = 0;
        }
        held.loaded = true;
        self.body = text;
    }
    /// Give back the text of a page that is no longer on screen. The height
    /// stays, so walking past it again reads nothing.
    pub(super) fn release(&mut self) {
        if let Some(held) = &mut self.file
            && held.loaded
        {
            held.loaded = false;
            self.body = String::new();
            self.styled = Vec::new();
        }
    }
    /// The text to lay out. A page that another follows ends with the line
    /// feed its last line owns, which would otherwise show as an empty row
    /// in the middle of the item.
    fn shown(&self) -> &str {
        match &self.file {
            Some(held) if held.source.page.end != held.source.item.end => {
                self.body.strip_suffix('\n').unwrap_or(&self.body)
            }
            _ => &self.body,
        }
    }
    pub(super) fn held(&self) -> bool {
        self.file.as_ref().is_some_and(|held| held.loaded)
    }
    /// Rows above the text: the heading. A page after the first of its
    /// item has none, so the item reads as one message.
    pub(super) fn head(&self) -> usize {
        let continued = self.file.as_ref().is_some_and(|f| f.source.continued());
        usize::from(self.folded || !continued)
    }
    /// Rows below the text: the gap before the next message. A page that
    /// another page follows has none.
    pub(super) fn tail(&self) -> usize {
        let more = self
            .file
            .as_ref()
            .is_some_and(|f| f.source.page.end != f.source.item.end);
        usize::from(!more)
    }
    pub(super) fn span(&self) -> usize {
        if self.folded {
            1
        } else {
            (self.head() + self.height + self.tail()).max(1)
        }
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
            let mut styled = std::mem::take(&mut self.styled);
            let writer = Limited(&mut styled, 8 * self.body.len() + 2048);
            if render(self.shown(), cols, writer).is_err() {
                styled.clear()
            }
            self.styled = styled;
        }
        self.height = if self.folded { 1 } else { self.line().count() };
    }
    pub(super) fn line(&self) -> Line<'_> {
        if self.folded {
            plain(self.body.lines().next().unwrap_or(""), self.cols)
        } else if self.styled.is_empty() && !self.tool() {
            plain(self.shown(), self.cols)
        } else {
            Line::new(&self.styled, self.cols, Label::Off).with_breaks()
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
