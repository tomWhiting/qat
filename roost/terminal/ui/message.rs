use super::*;
use carry::Carry;
use roost_core::source::{PAGE, Source, Stamp, pages};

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
/// How many pages of one item hand what they leave open to the next: 64 MiB
/// of text. Reaching a page first reads the pages before it once, a page
/// at a time, so this bounds that read. Later pages each start afresh.
const CARRIED: usize = 1024;

/// What each page of one item starts with, as far as it has been worked
/// out: `starts[n]` for page `n`, from the first page on.
#[expect(
    clippy::disallowed_types,
    reason = "one path and 56 bytes for each of at most 1,025 pages of one item"
)]
struct Trail {
    path: std::sync::Arc<str>,
    item: std::ops::Range<u64>,
    stamp: Stamp,
    starts: Vec<Carry>,
}
const _: () = assert!(size_of::<Carry>() <= 56);
thread_local! {
    /// The item last laid out. A second long item takes its place.
    static TRAIL: std::cell::RefCell<Option<Trail>> = const { std::cell::RefCell::new(None) };
    /// Pages read to find what an earlier page left open.
    #[cfg(test)]
    static SCANNED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
    /// What the pages before this one leave open at its first line, given
    /// this page's own text. `None` for an item of one page, which is laid
    /// out as text is, and for a page that could not be read.
    ///
    /// The answer depends only on the file, so every way of reaching a
    /// page agrees. Reading down an item costs nothing more, because each
    /// page leaves its end for the next. Reaching a page first reads the
    /// pages before it once, each alone, and keeps only their states.
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "the trail of one item, bounded where it is declared"
    )]
    fn enter(&self, body: &str) -> Option<Carry> {
        let (source, stamp) = (&self.source, self.stamp?);
        if source.len() <= PAGE {
            return None;
        }
        let n = ((source.page.start - source.item.start) / PAGE) as usize;
        if n > CARRIED {
            return Some(Carry::Prose);
        }
        TRAIL.with_borrow_mut(|slot| {
            let known = slot.as_ref().is_some_and(|trail| {
                *trail.path == *source.path && trail.item == source.item && trail.stamp == stamp
            });
            if !known {
                *slot = Some(Trail {
                    path: source.path.clone(),
                    item: source.item.clone(),
                    stamp,
                    starts: vec![Carry::Start],
                });
            }
            let starts = &mut slot.as_mut()?.starts;
            while starts.len() <= n {
                let before = starts.len() - 1;
                let page = Source {
                    page: pages(&source.item).nth(before)?,
                    ..source.clone()
                };
                #[cfg(test)]
                SCANNED.set(SCANNED.get() + 1);
                match page.read() {
                    Ok(read) if read.stamp == stamp => {
                        starts.push(starts[before].after(&read.text))
                    }
                    // The file changed under the walk. The next look at
                    // this page finds the new stamp and lays it out again.
                    _ => {
                        *slot = None;
                        return Some(Carry::Prose);
                    }
                }
            }
            if starts.len() == n + 1 && n < CARRIED {
                starts.push(starts[n].after(body));
            }
            Some(starts[n])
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
        // What an earlier page leaves open can change with the file while
        // this page's own bytes stay as they were.
        let mut moved = false;
        let text = match held.source.read() {
            Ok(read) => {
                moved = held.source.continued() && held.stamp != Some(read.stamp);
                (held.stamp, held.offset) = (Some(read.stamp), read.offset);
                read.text
            }
            Err(error) => {
                (held.stamp, held.offset) = (None, 0);
                held.source.notice(&error)
            }
        };
        let changed = held.loaded && (moved || self.body != text);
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
            let enter = self.file.as_ref().and_then(|held| held.enter(&self.body));
            let more = self.tail() == 0;
            let drawn = match enter {
                // A page of a longer item starts where the last one stopped.
                Some(enter) => carry::page(&self.body, more, cols, enter, writer),
                None => render(self.shown(), cols, writer),
            };
            if drawn.is_err() {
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
    lexed(text, roost_markup::highlight::Highlighter::new(lang), dest)
}

/// Highlight code from wherever the lexer already is.
pub(super) fn lexed(
    text: &str,
    mut highlighter: roost_markup::highlight::Highlighter,
    dest: impl Write,
) -> io::Result<()> {
    use roost_markup::{out::Out, style::Depth};
    let mut out = Out::terminal(dest, Depth::Ansi256);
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

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one item of four pages and the rows it is drawn as"
)]
mod tests {
    use super::*;
    use roost_core::source::{PAGE, pages};

    struct Rows(Vec<Vec<u8>>);
    impl RowSink for Rows {
        fn writer(&mut self, _: usize) -> io::Result<impl Write + '_> {
            self.0.push(Vec::new());
            Ok(self.0.last_mut().unwrap())
        }
    }
    /// Rows are drawn as text and style changes, both UTF-8.
    fn text(rows: Rows) -> Vec<String> {
        let rows = rows.0.into_iter();
        rows.map(|row| String::from_utf8(row).unwrap()).collect()
    }
    fn rows(line: &Line<'_>) -> Vec<String> {
        let mut rows = Rows(Vec::new());
        line.paint_rows(&mut rows, 0, 0, usize::MAX).unwrap();
        text(rows)
    }

    /// Fill with prose up to `len` bytes, so what follows crosses a page end.
    fn fill(text: &mut String, len: usize) {
        while text.len() < len {
            text.push_str(&format!(
                "prose line at byte {:07} of a long answer\n",
                text.len()
            ));
        }
    }

    /// Fences open across the first two page ends, a block comment open
    /// across the first, and a fence the item never closes across the last.
    fn long() -> String {
        let mut text = String::from("# A long answer\n\nSome **bold** prose first.\n");
        fill(&mut text, PAGE as usize - 600);
        text.push_str(
            "Before the code.\n\n\x60\x60\x60rust\nfn first() -> u8 { 1 }\n/* a comment\n",
        );
        while text.len() < PAGE as usize + 600 {
            text.push_str(&format!(
                "   that runs on, **not bold**, at byte {:07}\n",
                text.len()
            ));
        }
        text.push_str(
            "   and ends here */\nfn second() -> &'static str { \"two\" }\n\n# not a heading\n",
        );
        text.push_str("\x60\x60\x60\n\n## After the code\n\nProse with a | pipe and `ticks`.\n");
        fill(&mut text, 2 * PAGE as usize - 300);
        text.push_str("~~~~text\n\x60\x60\x60\nstill inside\n~~~\n");
        while text.len() < 2 * PAGE as usize + 300 {
            text.push_str(&format!("| plain | text | at byte {:07} |\n", text.len()));
        }
        text.push_str("~~~~\n\nBetween the fences.\n");
        fill(&mut text, 3 * PAGE as usize - 200);
        text.push_str("\x60\x60\x60python\ndef third():\n    \"\"\"A docstring\n");
        while text.len() < 3 * PAGE as usize + 400 {
            text.push_str(&format!(
                "    that runs to the end, at byte {:07}\n",
                text.len()
            ));
        }
        text.push_str("    and is never closed\n");
        text
    }

    fn item(name: &str, text: &str) -> (String, Vec<Message>) {
        let dir = std::env::temp_dir().join(format!("roost-carry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name).into_os_string().into_string().unwrap();
        // Bytes outside the range are never part of the item.
        std::fs::write(&path, format!("\x60\x60\x60\n{text}\n\x60\x60\x60\n")).unwrap();
        let range = 4..4 + text.len() as u64;
        let messages = pages(&range)
            .map(|page| {
                let mut message = Message::said(
                    0,
                    "agent".into(),
                    "answer".into(),
                    "run".into(),
                    String::new(),
                );
                message.file = Some(Held::new(Source {
                    path: path.as_str().into(),
                    page,
                    item: range.clone(),
                }));
                message
            })
            .collect();
        (path, messages)
    }

    /// What a frame does on reaching a page, and the rows it then paints.
    fn look(message: &mut Message, cols: usize) -> Vec<String> {
        message.current(cols);
        if message.cols != cols {
            message.prepare(cols, true);
        }
        rows(&message.line())
    }

    /// Every line of a long item is drawn as it is in one piece, whichever
    /// page is reached first and whatever is open where a page ends.
    #[test]
    fn a_fence_open_at_a_page_end_is_drawn_the_same_however_the_page_is_reached() {
        let cols = 72;
        let text = long();
        // All of the item in one piece. The fence it never closes is left
        // off, since a short message draws that one differently.
        let closed = &text[..text.rfind("\x60\x60\x60python").unwrap()];
        let mut whole = Vec::new();
        render(closed, cols, &mut whole).unwrap();
        let whole = rows(&Line::new(&whole, cols, Label::Off).with_breaks());

        let (_, mut forward) = item("forward", &text);
        assert_eq!(forward.len(), 4);
        let paged: Vec<Vec<String>> = forward.iter_mut().map(|m| look(m, cols)).collect();
        let joined = paged.concat();
        // The one empty row that ends `closed` is where the last fence begins.
        let same = whole.len() - 1;
        for (n, (one, many)) in whole[..same].iter().zip(&joined).enumerate() {
            assert_eq!(one, many, "row {n} of the item");
        }
        assert!(joined[same].contains("╭─ python"), "{:?}", joined[same]);
        // The fence left open is a box to the end of the item, which ends
        // with a line feed and so with one empty row.
        let (empty, code) = joined[same + 1..].split_last().unwrap();
        assert!(empty.is_empty() && code.iter().all(|row| row.starts_with("│ ")));
        assert!(code.last().unwrap().contains("and is never closed"));

        // Straight to the end, into the middle, and backwards from the end.
        for (name, order) in [("end", &[3][..]), ("middle", &[2]), ("back", &[3, 2, 1, 0])] {
            let (_, mut fresh) = item(name, &text);
            for &n in order {
                assert_eq!(
                    look(&mut fresh[n], cols),
                    paged[n],
                    "page {n} reached by {name}"
                );
            }
        }
        // Text given back and read again is drawn as before, at any width.
        forward[1].release();
        forward[1].cols = 0;
        assert_eq!(look(&mut forward[1], cols), paged[1]);
        let narrow = look(&mut forward[1], 40);
        assert!(narrow.len() > paged[1].len() && narrow[0].starts_with("│ "));
    }

    fn held(path: &str, page: std::ops::Range<u64>, item: std::ops::Range<u64>) -> Message {
        let mut message = Message::said(
            0,
            "agent".into(),
            "answer".into(),
            "run".into(),
            String::new(),
        );
        message.file = Some(Held::new(Source {
            path: path.into(),
            page,
            item,
        }));
        message
    }

    /// Reaching a page first reads the pages before it once and no page
    /// again. An edit that moves what they leave open is seen on the next
    /// look, though the page's own bytes are as they were.
    #[test]
    fn earlier_pages_are_read_once_and_an_edit_to_them_is_noticed() {
        let cols = 72;
        let text = long();
        let (_, mut down) = item("down", &text);
        SCANNED.set(0);
        for message in &mut down {
            look(message, cols);
        }
        assert_eq!(SCANNED.get(), 0, "reading down an item read a page twice");

        let (path, mut pages) = item("count", &text);
        let last = look(&mut pages[3], cols);
        assert_eq!(SCANNED.get(), 3);
        for n in [2, 1, 0, 1, 2, 3] {
            look(&mut pages[n], cols);
            pages[n].release();
            look(&mut pages[n], 50);
        }
        assert_eq!(SCANNED.get(), 3);
        assert_eq!(look(&mut pages[3], cols), last);

        // The line that opened the first fence is edited between two draws.
        let before = look(&mut pages[1], cols);
        assert!(before[0].starts_with("│ "), "{:?}", before[0]);
        let edited = std::fs::read_to_string(&path).unwrap();
        let edited = edited.replacen("\x60\x60\x60rust", "xxxrust", 1);
        std::fs::write(&path, edited).unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(later).unwrap();
        let after = look(&mut pages[1], cols);
        assert!(
            after[0].starts_with("   that runs on, \u{1b}["),
            "{:?}",
            after[0]
        );
        assert_eq!(SCANNED.get(), 4);
        // The file is cut short between two draws: a notice, in every page.
        std::fs::write(&path, "short").unwrap();
        assert!(look(&mut pages[3], cols)[0].starts_with("[Cannot read bytes"));
    }

    /// State is carried through the first 1,024 pages of an item. A page
    /// past them starts afresh, as it did before, and reads nothing else.
    #[test]
    fn a_page_past_the_carried_length_starts_afresh_without_reading_back() {
        let dir = std::env::temp_dir().join(format!("roost-carry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vast").into_os_string().into_string().unwrap();
        let edge = CARRIED as u64 * PAGE;
        let mut code = String::from("\n\x60\x60\x60rust\n");
        while code.len() < PAGE as usize + 400 {
            code.push_str("let a = 1;\n");
        }
        // A sparse file: the pages before the fence are holes.
        let file = std::fs::File::create(&path).unwrap();
        std::os::unix::fs::FileExt::write_all_at(&file, code.as_bytes(), edge - 100).unwrap();
        let item = 0..edge - 100 + code.len() as u64;
        let (carried, past) = (edge..edge + PAGE, edge + PAGE..item.end);
        SCANNED.set(0);
        let rows = look(&mut held(&path, past, item.clone()), 40);
        assert!(
            rows[0].contains("let") && !rows[0].starts_with("│ "),
            "{:?}",
            rows[0]
        );
        assert_eq!(SCANNED.get(), 0);
        // The last carried page costs one bounded walk over those before it.
        let rows = look(&mut held(&path, carried, item), 40);
        assert!(
            rows[0].starts_with("│ ") && rows[0].contains("let"),
            "{:?}",
            rows[0]
        );
        assert_eq!(SCANNED.get(), CARRIED);
        std::fs::remove_file(path).unwrap();
    }
}
