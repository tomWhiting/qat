use super::*;
use carry::Carry;
use roost_core::source::{PAGE, Source, Stamp};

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
    /// The rows were made from what the pages before leave open.
    entered: bool,
    /// The rows wait for that: plain ones, or ones made before the file
    /// changed. They are made again once a look can have it.
    pending: bool,
}
impl Held {
    #[expect(clippy::disallowed_types, reason = "one small record per file page")]
    pub(super) fn new(source: Source) -> Box<Self> {
        Box::new(Self {
            source,
            stamp: None,
            offset: 0,
            loaded: false,
            entered: false,
            pending: false,
        })
    }
    /// What the pages before this one leave open at its first byte. `None`
    /// for an item of one page, which is laid out as text is, and for a
    /// page that could not be read. `Some(None)` while it is not yet known.
    fn enter(&self, body: &str) -> Option<Option<Carry>> {
        let stamp = self.stamp?;
        (self.source.len() > PAGE).then(|| carry::enter(&self.source, stamp, body))
    }
    /// Whether rows that wait for their state can now be made.
    fn settle(&self) -> bool {
        let waiting = self.stamp.filter(|_| self.pending);
        waiting.is_some_and(|stamp| carry::ready(&self.source, stamp))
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
        let same = now.is_some() && now == held.stamp;
        if same && !held.settle() && (held.loaded || self.cols == cols) {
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
        let changed = held.loaded && self.body != text;
        // Rows made from an earlier state of the file stay until the state
        // in this one is known. They are not made again from a guess.
        held.pending |= moved && held.entered;
        if changed || held.settle() || !held.loaded {
            // The styled copy went with the text, so lay it out again.
            self.cols = 0;
        }
        held.loaded = true;
        self.body = text;
    }
    /// Called for each page a frame shows. One whose rows still wait for
    /// their state asks the walk for it. A page that is only measured, or
    /// that has left the screen, does not, so nothing is walked for it.
    pub(super) fn wanted(&self) {
        if let Some(held) = self.file.as_ref().filter(|held| held.pending)
            && let Some(stamp) = held.stamp
        {
            carry::want(&held.source, stamp);
        }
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
        if let Some(held) = &mut self.file {
            (held.entered, held.pending) = (false, false);
        }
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
                Some(Some(enter)) => carry::page(&self.body, more, cols, enter, writer),
                // Where that is has still to be walked to. Plain until then.
                Some(None) => Ok(()),
                None => render(self.shown(), cols, writer),
            };
            if let (Some(held), Some(known)) = (&mut self.file, enter) {
                (held.entered, held.pending) = (known.is_some(), known.is_none());
            }
            if drawn.is_err() {
                styled.clear()
            }
            self.styled = styled;
        }
        self.height = if self.folded { 1 } else { self.line().count() };
    }
    pub(super) fn line(&self) -> Line<'_> {
        if self.folded {
            return plain(self.body.lines().next().unwrap_or(""), self.cols);
        }
        let line = if self.styled.is_empty() && !self.tool() {
            plain(self.shown(), self.cols)
        } else {
            Line::new(&self.styled, self.cols, Label::Off).with_breaks()
        };
        if self.tool() || matches!(self.kind.as_str(), "agent" | "you") {
            line.with_word_wrap()
        } else {
            line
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
    use carry::SCANNED;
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

    /// A sparse file whose item starts with `before` bytes of holes.
    fn sparse(name: &str, before: u64, text: &str) -> (String, std::ops::Range<u64>) {
        let dir = std::env::temp_dir().join(format!("roost-carry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name).into_os_string().into_string().unwrap();
        let file = std::fs::File::create(&path).unwrap();
        std::os::unix::fs::FileExt::write_all_at(&file, text.as_bytes(), before).unwrap();
        (path, 0..before + text.len() as u64)
    }
    fn nth(path: &str, item: &std::ops::Range<u64>, n: u64) -> Message {
        let from = n * PAGE;
        held(path, from..(from + PAGE).min(item.end), item.clone())
    }

    /// Do what the event loop does while a walk is pending, and return the
    /// most pages any one step read.
    fn settle() -> usize {
        let mut most = 0;
        while carry::walking() {
            let before = SCANNED.get();
            carry::step();
            most = most.max(SCANNED.get() - before);
        }
        most
    }

    /// A page reached cold, far into an item, is shown plain until the
    /// pages before it have been walked a bounded step at a time. It is
    /// never drawn from a guess, and nothing runs once the walk is done.
    #[test]
    fn a_cold_jump_far_into_an_item_is_plain_until_its_state_is_known() {
        let edge = 1024 * PAGE;
        let mut code = String::from("\n\x60\x60\x60rust\n");
        while code.len() < PAGE as usize + 400 {
            code.push_str("let a = 1;\n");
        }
        let (path, item) = sparse("cold", edge - 100, &code);
        let mut past = nth(&path, &item, 1025);
        SCANNED.set(0);
        repaint(&mut [], &mut [&mut past], 40);
        let plain = rows(&past.line());
        assert_eq!(plain[0], "let a = 1;");
        assert!(SCANNED.get() <= 32, "the look read {} pages", SCANNED.get());
        let most = settle();
        assert!(most <= 32, "one step read {most} pages");
        assert_eq!(SCANNED.get(), 1025);
        let rows = look(&mut past, 40);
        assert!(
            rows[0].starts_with("│ ") && rows[0].contains("let"),
            "{:?}",
            rows[0]
        );
        // Nothing is left to do, and the page before is known from here.
        assert_eq!((settle(), SCANNED.get()), (0, 1025));
        assert!(look(&mut nth(&path, &item, 1024), 40)[0].starts_with("│ "));
        assert_eq!(SCANNED.get(), 1025);
        std::fs::remove_file(path).unwrap();
    }

    /// What one repaint does. It may measure pages it does not show, and
    /// only the pages it shows ask the walk for what they still wait for.
    fn repaint(crossed: &mut [&mut Message], shown: &mut [&mut Message], cols: usize) {
        carry::forget();
        for message in crossed {
            look(message, cols);
        }
        for message in shown {
            look(message, cols);
            message.wanted();
        }
    }

    /// A walk goes on only for pages a repaint still looks at. Once the
    /// page it was for has left the screen nothing more is read, the loop
    /// has no reason to come straight back, and what was reached is kept.
    #[test]
    fn a_walk_stops_when_the_page_it_was_for_leaves_the_screen() {
        let mut code = String::from("\n\x60\x60\x60rust\n");
        while code.len() < PAGE as usize + 400 {
            code.push_str("let a = 1;\n");
        }
        let (path, item) = sparse("left", 1024 * PAGE - 100, &code);
        let (mut far, mut first) = (nth(&path, &item, 1025), nth(&path, &item, 0));
        SCANNED.set(0);
        repaint(&mut [], &mut [&mut far], 40);
        assert!(carry::walking());
        for _ in 0..4 {
            carry::step();
        }
        assert_eq!(SCANNED.get(), 4 * 32);
        // The view goes back to the start of the item. The frame that
        // takes it there measures from the page it is leaving.
        repaint(&mut [&mut far], &mut [&mut first], 40);
        assert!(!carry::walking(), "a walk went on for a page off screen");
        assert!(!carry::step() && SCANNED.get() == 4 * 32);
        // Coming back takes the walk up where it stopped.
        repaint(&mut [], &mut [&mut far], 40);
        assert!(carry::walking());
        settle();
        assert_eq!(SCANNED.get(), 1025);
        assert!(look(&mut far, 40)[0].starts_with("│ "));
        std::fs::remove_file(path).unwrap();
    }

    /// A fence that opens just past 64 MiB is one fence to a reader going
    /// down through it, and back up through the pages already seen.
    #[test]
    fn a_fence_far_into_an_item_reads_down_and_back_up_as_one_fence() {
        let edge = 1024 * PAGE;
        let mut text = String::from("\nProse before.\n\x60\x60\x60rust\n");
        while text.len() < 2 * PAGE as usize + 400 {
            text.push_str("let a = 1;\n");
        }
        text.push_str("\x60\x60\x60\n\nAfter the code, **bold**.\n");
        fill(&mut text, 3 * PAGE as usize + 400);
        let (path, item) = sparse("deep", edge + 300, &text);
        let mut pages: Vec<Message> = (1024..1028).map(|n| nth(&path, &item, n)).collect();
        repaint(&mut [], &mut [&mut pages[0]], 40);
        settle();
        let down: Vec<Vec<String>> = pages.iter_mut().map(|m| look(m, 40)).collect();
        assert!(down[0].iter().any(|row| row.contains("╭─ rust")));
        assert!(
            down[1].iter().all(|row| row.starts_with("│ ")),
            "{:?}",
            down[1][0]
        );
        let close = down[2].iter().position(|row| row.contains("╰─")).unwrap();
        assert!(down[2][..close].iter().all(|row| row.starts_with("│ ")));
        assert!(down[2][close + 2].starts_with("After the code, \u{1b}["));
        let fenced = |rows: &Vec<String>| {
            rows.iter()
                .any(|row| row.contains('╭') || row.contains('│'))
        };
        assert!(!fenced(&down[3]) && !down[2][close + 1..].iter().any(|row| row.contains('│')));
        // Back up, with the text given back in between, reading nothing new.
        let read = SCANNED.get();
        for n in [2, 1, 0] {
            pages[n].release();
            pages[n].cols = 0;
            assert_eq!(look(&mut pages[n], 40), down[n], "page {n} going back up");
        }
        assert_eq!(SCANNED.get(), read);
        std::fs::remove_file(path).unwrap();
    }

    /// A line longer than a page is cut part way through. What follows the
    /// cut is the rest of that line, whatever it looks like.
    #[test]
    fn a_fence_marker_after_a_cut_inside_a_long_line_opens_nothing() {
        let long = "x".repeat(PAGE as usize);
        // The first page ends just before the marker in the first long
        // line, and the fourth just before the one that ends a line of code.
        let mut text = format!("Before.\n{}\x60\x60\x60rust{long}\n", &long[8..]);
        text.push_str("After the line, **bold**.\n");
        fill(&mut text, 3 * PAGE as usize);
        text.push_str("\x60\x60\x60rust\nlet a = 1;\n");
        text.push_str(&"x".repeat(4 * PAGE as usize - text.len()));
        text.push_str(&format!("\x60\x60\x60{}\n", " ".repeat(5000)));
        text.push_str("let b = 2;\n\x60\x60\x60\nLast **words**.\n");
        let (_, mut pages) = item("cut", &text);
        let rows: Vec<Vec<String>> = pages.iter_mut().map(|m| look(m, 80)).collect();
        assert!(
            pages[1].body.starts_with("\x60\x60\x60rustxxx"),
            "{:?}",
            &pages[1].body[..9]
        );
        assert!(
            pages[4].body.starts_with("\x60\x60\x60   "),
            "{:?}",
            &pages[4].body[..9]
        );
        let all = rows.concat();
        // One real fence, opened by the line that starts with a marker.
        assert_eq!(all.iter().filter(|row| row.contains('╭')).count(), 1);
        let after = all
            .iter()
            .position(|row| row.contains("After the line"))
            .unwrap();
        assert!(
            all[after].starts_with("After the line, \u{1b}["),
            "{:?}",
            all[after]
        );
        // The marker that ends a long line of code does not close its fence.
        let b = all.iter().position(|row| row.contains("let")).unwrap();
        let b = b
            + 1
            + all[b + 1..]
                .iter()
                .position(|row| row.contains("let"))
                .unwrap();
        assert!(all[b].starts_with("│ "), "{:?}", all[b]);
        assert!(all[b + 1].contains("╰─") && all[b + 2].starts_with("Last \u{1b}["));
    }
}
