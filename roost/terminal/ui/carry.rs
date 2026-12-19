//! What a page of a long item inherits from the pages before it. A page is
//! read and laid out alone, so a code fence that is open at its first line,
//! a script's lexer part way through the script, or a line that began in
//! the page before has to be handed to it.
//!
//! [`Carry::after`] steps the state over one page of text and lays nothing
//! out. [`page`] lays one page out from the state it was handed. Both split
//! the page with [`parts`], so they cannot disagree about where a fence
//! ends, and every line is drawn the same wherever the page ends fall.
//!
//! The state of a page is only ever stepped from the page before it, never
//! guessed. [`enter`] reads at most [`NEAR`] pages to reach one. Further
//! than that it answers nothing, the page is shown plain, and [`step`]
//! walks towards it from the event loop, [`NEAR`] pages at a time, for as
//! long as a repaint still shows the page.
use super::*;
use message::Limited;
use roost_core::source::{PAGE, Source, Stamp};
use roost_markup::highlight::{Highlighter, Tokens};

/// The state at the first byte of a page.
#[derive(Clone, Copy)]
pub(super) struct Carry {
    open: Open,
    /// The page begins part way through a line. A line longer than a page
    /// is cut at a character, and the rest of it opens and closes nothing.
    mid: bool,
}

#[derive(Clone, Copy)]
enum Open {
    /// The first page of an item, before its first line is seen.
    Start,
    /// Nothing is open.
    Prose,
    /// Inside a code fence, with its lexer where the code so far left it.
    /// `bare` until the fence has a line of code.
    Fence {
        marker: u8,
        size: usize,
        code: Option<Highlighter>,
        bare: bool,
    },
    /// The item is a script named by its first line. All of it is code.
    Script(Highlighter),
}

struct Discard;
impl Tokens for Discard {
    fn paint(&mut self, _: roost_markup::style::Style, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
}

/// Step a lexer over lines of code, drawing nothing.
fn run(code: &mut Option<Highlighter>, text: &str) {
    if let Some(code) = code {
        for line in text.split_inclusive('\n') {
            let _ = code.line(line.as_bytes(), &mut Discard);
        }
    }
}

/// The lexer for a fence's info string, as a whole fence chooses it.
fn lexer(info: &str) -> Option<Highlighter> {
    let name = info.split_ascii_whitespace().next().unwrap_or("code");
    roost_markup::lang::by_name(name.as_bytes())
        .filter(|lang| lang.kind == roost_markup::lang::Kind::Code)
        .map(Highlighter::new)
}

/// The marker, its length and the info string of a line that opens a fence.
fn opens(line: &str) -> Option<(u8, usize, &str)> {
    let trimmed = line.trim_start_matches(' ');
    let marker = *trimmed.as_bytes().first()?;
    let size = trimmed.bytes().take_while(|b| *b == marker).count();
    (matches!(marker, b'\x60' | b'~') && size >= 3).then(|| (marker, size, trimmed[size..].trim()))
}

fn closes(line: &str, marker: u8, size: usize) -> bool {
    let tail = line.trim();
    tail.len() >= size && tail.bytes().all(|b| b == marker)
}

/// One page, split where a fence crosses its first or its last line.
struct Parts<'a> {
    /// Code of a fence that was open before the page.
    inside: &'a str,
    /// The line that closes that fence. `None` leaves the rest empty.
    close: Option<&'a str>,
    /// With no fence open, the rest of a line that began in the page before.
    rest: &'a str,
    /// Text whose fences all close within it.
    text: &'a str,
    /// A fence that opens and is still open at the end of the page: its
    /// marker, length, info string and the code so far.
    open: Option<(u8, usize, &'a str, &'a str)>,
}

/// `mid` says the page begins part way through a line and `more` that
/// another page follows it. Only a line that starts in this page can open
/// or close a fence, and only one that also ends in it can close one.
fn parts(page: &str, fence: Option<(u8, usize)>, mid: bool, more: bool) -> Parts<'_> {
    let head = match page.find('\n') {
        _ if !mid => 0,
        Some(at) => at + 1,
        None => page.len(),
    };
    let whole = |line: &str| line.ends_with('\n') || !more;
    let (mut inside, mut close, mut from) = ("", None, head);
    if let Some((marker, size)) = fence {
        let mut end = head;
        close = page[head..].split_inclusive('\n').find(|line| {
            let found = whole(line) && closes(line, marker, size);
            end += if found { 0 } else { line.len() };
            found
        });
        inside = &page[..end];
        from = end + close.map_or(0, str::len);
    }
    let after = &page[from..];
    // The marker, length, info string, first byte and first byte of code.
    let mut open: Option<(u8, usize, &str, usize, usize)> = None;
    let mut at = 0;
    for line in after.split_inclusive('\n') {
        match open {
            Some((marker, size, ..)) if whole(line) && closes(line, marker, size) => open = None,
            Some(_) => {}
            None => open = opens(line).map(|(m, n, info)| (m, n, info, at, at + line.len())),
        }
        at += line.len();
    }
    Parts {
        inside,
        close,
        rest: if fence.is_none() { &page[..head] } else { "" },
        text: open.map_or(after, |(.., start, _)| &after[..start]),
        open: open.map(|(marker, size, info, _, body)| (marker, size, info, &after[body..])),
    }
}

impl Carry {
    /// The state at the first byte of an item.
    pub(super) const START: Self = Self {
        open: Open::Start,
        mid: false,
    };

    /// Settle what the first line of an item makes of all of it.
    fn begin(self, page: &str) -> Open {
        match self.open {
            Open::Start if page.starts_with("#!") => {
                let lang = roost_markup::lang::detect(None, page.as_bytes());
                if lang.kind == roost_markup::lang::Kind::Code {
                    Open::Script(Highlighter::new(lang))
                } else {
                    Open::Prose
                }
            }
            Open::Start => Open::Prose,
            other => other,
        }
    }

    /// The state at the first byte of the next page, given all of this one.
    pub(super) fn after(self, page: &str) -> Self {
        if page.is_empty() {
            return self;
        }
        Self {
            open: self.open_after(page),
            mid: !page.ends_with('\n'),
        }
    }

    fn open_after(self, page: &str) -> Open {
        let fence = match self.begin(page) {
            Open::Script(code) => {
                let mut code = Some(code);
                run(&mut code, page);
                return code.map_or(Open::Prose, Open::Script);
            }
            Open::Fence {
                marker,
                size,
                code,
                bare,
            } => Some((marker, size, code, bare)),
            Open::Start | Open::Prose => None,
        };
        let limits = fence.map(|(marker, size, ..)| (marker, size));
        let parts = parts(page, limits, self.mid, true);
        if let (Some((marker, size, mut code, bare)), None) = (fence, parts.close) {
            run(&mut code, parts.inside);
            return Open::Fence {
                marker,
                size,
                code,
                bare: bare && parts.inside.is_empty(),
            };
        }
        let Some((marker, size, info, body)) = parts.open else {
            return Open::Prose;
        };
        let mut code = lexer(info);
        run(&mut code, body);
        Open::Fence {
            marker,
            size,
            code,
            bare: body.is_empty(),
        }
    }
}

/// Rows of code beside the rail of a fence. `fresh` when nothing has been
/// written on the first row yet.
#[expect(
    clippy::disallowed_types,
    reason = "one stretch of code within the page's formatting budget"
)]
fn rails(
    body: &str,
    code: Option<Highlighter>,
    cols: usize,
    fresh: bool,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut styled = Vec::new();
    let limit = body.len() * 8 + 2048;
    let bytes = match code {
        Some(code) if message::lexed(body, code, Limited(&mut styled, limit)).is_ok() => {
            &styled[..]
        }
        _ => body.as_bytes(),
    };
    Line::new(bytes, cols.saturating_sub(2), Label::Off)
        .with_breaks()
        .paint_rows(&mut blocks::Rail(out, fresh), 0, 0, usize::MAX)?;
    Ok(())
}

/// Lay out one page of an item of several pages. `page` is all of its text
/// and `more` says another page follows it. A fence that is open at either
/// end is drawn as the part of one fence that it is, so a fence the item
/// never closes is a box left open, not the plain text a short message
/// shows while it streams.
pub(super) fn page(
    page: &str,
    more: bool,
    cols: usize,
    enter: Carry,
    mut out: impl Write,
) -> io::Result<()> {
    // The line feed that ends a page another follows is not a row. One
    // that ends the item is an empty row, as it is for text.
    let shown = if more {
        page.strip_suffix('\n').unwrap_or(page)
    } else {
        page
    };
    let last = !more && page.ends_with('\n');
    let line = |code: &str| code.strip_suffix('\n').map_or(code.len(), str::len);
    let fence = match enter.begin(page) {
        Open::Script(code) => return message::lexed(shown, code, out),
        Open::Fence {
            marker,
            size,
            code,
            bare,
        } => Some((marker, size, code, bare)),
        Open::Start | Open::Prose => None,
    };
    let limits = fence.map(|(marker, size, ..)| (marker, size));
    let parts = parts(page, limits, enter.mid, more);
    let mut from = parts.rest.len();
    // The rest of a line of prose is written as it is. Nothing in it is
    // the start of a line, so nothing in it is a heading, a list or a fence.
    out.write_all(&parts.rest.as_bytes()[..from.min(shown.len())])?;
    if let Some((.., code, bare)) = fence {
        let mut body = &parts.inside[..line(parts.inside)];
        if parts.close.is_some() {
            body = body.strip_suffix('\r').unwrap_or(body);
        }
        // A whole fence with no code has one empty row between its ends.
        let rows = !parts.inside.is_empty() || (bare && parts.close.is_some());
        if rows {
            rails(body, code, cols, true, &mut out)?;
        }
        let Some(close) = parts.close else {
            return if last { writeln!(out) } else { Ok(()) };
        };
        write!(out, "{}{DIM}╰─{RESET}", if rows { "\n" } else { "" })?;
        from = parts.inside.len() + close.len();
        if close.ends_with('\n') && from <= shown.len() {
            writeln!(out)?;
        }
    }
    let text = &parts.text[..parts.text.len().min(shown.len() - from.min(shown.len()))];
    if !text.is_empty() {
        blocks::prose(text, cols, &mut out)?;
    }
    if let Some((_, _, info, body)) = parts.open {
        let name = if info.is_empty() || info.chars().any(char::is_control) {
            "code"
        } else {
            info
        };
        write!(out, "{BLUE}╭─ {name}{RESET}")?;
        if !body.is_empty() {
            rails(&body[..line(body)], lexer(info), cols, false, &mut out)?;
        }
        if last {
            writeln!(out)?;
        }
    }
    Ok(())
}

/// Pages one look may read to reach a page's state before its frame is
/// drawn, and pages one step of a walk reads: 2 MiB of text.
pub(super) const NEAR: usize = 32;
/// States held for one item, the least lately used let go first. Reading
/// on keeps one for each page read. A walk keeps one every [`NEAR`] pages,
/// so what it has passed stays within one look's reach.
const KEPT: usize = 1024;
/// Pages one walk is asked for at a time: those of one frame.
const WANTS: usize = 8;
const _: () = assert!(size_of::<Carry>() <= 64);

struct Seen {
    carry: Carry,
    used: u64,
}

/// What is known of one item in one state of its file.
#[expect(
    clippy::disallowed_types,
    reason = "one path, at most 1,024 states of 64 bytes and 8 wanted pages"
)]
struct Trail {
    path: std::sync::Arc<str>,
    item: std::ops::Range<u64>,
    stamp: Stamp,
    seen: BTreeMap<usize, Seen>,
    clock: u64,
    /// Where the walk is: the state at the first byte of page `at`.
    at: usize,
    carry: Carry,
    /// Pages shown plain until the walk reaches them.
    wants: Vec<usize>,
    /// A page could not be read as this stamp has it. Nothing more is
    /// tried until the file, and so the stamp, changes.
    broken: bool,
}

thread_local! {
    /// The items last laid out, newest first: one for each of two panes.
    #[expect(clippy::disallowed_types, reason = "at most two bounded trails")]
    static TRAILS: std::cell::RefCell<Vec<Trail>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Pages read to step a state forward.
    #[cfg(test)]
    pub(super) static SCANNED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn index(source: &Source) -> usize {
    ((source.page.start - source.item.start) / PAGE) as usize
}

impl Trail {
    fn is(&self, source: &Source, stamp: Stamp) -> bool {
        *self.path == *source.path && self.item == source.item && self.stamp == stamp
    }
    /// The page of the last known state at or before page `n`.
    fn known(&self, n: usize) -> usize {
        self.seen.range(..=n).next_back().map_or(0, |(at, _)| *at)
    }
    /// That page and its state. The first page always starts an item.
    fn nearest(&mut self, n: usize) -> (usize, Carry) {
        self.clock += 1;
        match self.seen.range_mut(..=n).next_back() {
            Some((at, seen)) => {
                seen.used = self.clock;
                (*at, seen.carry)
            }
            None => (0, Carry::START),
        }
    }
    fn keep(&mut self, n: usize, carry: Carry) {
        self.clock += 1;
        let used = self.clock;
        self.seen.insert(n, Seen { carry, used });
        if self.seen.len() > KEPT
            && let Some(old) = self.seen.iter().min_by_key(|(_, seen)| seen.used)
        {
            let old = *old.0;
            self.seen.remove(&old);
        }
    }
    /// Read page `at` alone and step `carry` over it.
    fn pass(&self, at: usize, carry: Carry) -> Option<Carry> {
        let from = self.item.start + at as u64 * PAGE;
        let page = Source {
            path: self.path.clone(),
            page: from..(from + PAGE).min(self.item.end),
            item: self.item.clone(),
        };
        #[cfg(test)]
        SCANNED.set(SCANNED.get() + 1);
        match page.read() {
            Ok(read) if read.stamp == self.stamp => Some(carry.after(&read.text)),
            _ => None,
        }
    }
    fn want(&mut self, n: usize) {
        if !self.broken && !self.wants.contains(&n) {
            if self.wants.len() == WANTS {
                self.wants.remove(0);
            }
            self.wants.push(n);
        }
    }
}

/// The trail of this item in this state of its file, made if there is none.
#[expect(clippy::disallowed_types, reason = "at most two bounded trails")]
fn trail<'a>(trails: &'a mut Vec<Trail>, source: &Source, stamp: Stamp) -> &'a mut Trail {
    let at = trails.iter().position(|trail| trail.is(source, stamp));
    let found = match at {
        Some(at) => trails.remove(at),
        None => {
            // An earlier state of the same file goes first, then the older item.
            let same = |trail: &Trail| *trail.path == *source.path && trail.item == source.item;
            if let Some(stale) = trails.iter().position(same) {
                trails.remove(stale);
            }
            trails.truncate(1);
            Trail {
                path: source.path.clone(),
                item: source.item.clone(),
                stamp,
                seen: BTreeMap::new(),
                clock: 0,
                at: 0,
                carry: Carry::START,
                wants: Vec::new(),
                broken: false,
            }
        }
    };
    trails.insert(0, found);
    &mut trails[0]
}

/// What the pages before this one leave open at its first byte, given the
/// page's own text. `None` when that is more than [`NEAR`] pages from any
/// state held: the page is shown plain, and asks the walk for it with
/// [`want`] in each frame that shows it.
///
/// Reading on costs no read, because each page leaves its end for the
/// next. The answer is stepped from the item's file as `stamp` has it and
/// from nothing else, so every way of reaching a page agrees.
pub(super) fn enter(source: &Source, stamp: Stamp, body: &str) -> Option<Carry> {
    TRAILS.with_borrow_mut(|trails| {
        let trail = trail(trails, source, stamp);
        let n = index(source);
        let (mut at, mut carry) = trail.nearest(n);
        if trail.broken {
            return None;
        }
        if n - at > NEAR {
            return None;
        }
        while at < n {
            let Some(next) = trail.pass(at, carry) else {
                // The file changed under the read. The next look at this
                // page finds the new stamp and begins again from it.
                (trail.broken, trail.wants) = (true, Default::default());
                return None;
            };
            (at, carry) = (at + 1, next);
            trail.keep(at, carry);
        }
        if source.page.end != source.item.end {
            trail.keep(n + 1, carry.after(body));
        }
        Some(carry)
    })
}

/// Whether [`enter`] would answer for this page now.
pub(super) fn ready(source: &Source, stamp: Stamp) -> bool {
    let n = index(source);
    TRAILS.with_borrow(|trails| {
        let trail = trails.iter().find(|trail| trail.is(source, stamp));
        trail.map_or(n <= NEAR, |trail| {
            !trail.broken && n - trail.known(n) <= NEAR
        })
    })
}

/// Ask the walk for a page that a frame shows plain.
pub(super) fn want(source: &Source, stamp: Stamp) {
    TRAILS.with_borrow_mut(|trails| trail(trails, source, stamp).want(index(source)));
}

/// Drop every request for a page, at the start of a repaint. The pages
/// that the repaint shows and that are still plain ask again, so a walk
/// never goes on for a page that has left the screen. What it has reached
/// is kept, and it is taken up from there if the page comes back.
pub(super) fn forget() {
    TRAILS.with_borrow_mut(|trails| trails.iter_mut().for_each(|trail| trail.wants.clear()));
}

/// Whether a walk has pages left to reach. The event loop steps it without
/// waiting while this holds, and waits as it otherwise would once it does not.
pub(super) fn walking() -> bool {
    TRAILS.with_borrow(|trails| trails.iter().any(|trail| !trail.wants.is_empty()))
}

/// Walk at most [`NEAR`] pages towards the nearest wanted page, each read
/// alone. True when one was reached or the walk had to stop, which is when
/// the frame is worth drawing again.
pub(super) fn step() -> bool {
    TRAILS.with_borrow_mut(|trails| {
        let Some(trail) = trails.iter_mut().find(|trail| !trail.wants.is_empty()) else {
            return false;
        };
        let Some(&target) = trail.wants.iter().min() else {
            return false;
        };
        // Go on from where the walk is, unless a state held is nearer.
        let (known, carry) = trail.nearest(target);
        if trail.at < known || trail.at > target {
            (trail.at, trail.carry) = (known, carry);
        }
        for _ in 0..NEAR {
            if trail.at == target {
                break;
            }
            let Some(next) = trail.pass(trail.at, trail.carry) else {
                (trail.broken, trail.wants) = (true, Default::default());
                return true;
            };
            (trail.at, trail.carry) = (trail.at + 1, next);
            if trail.at.is_multiple_of(NEAR) {
                trail.keep(trail.at, next);
            }
        }
        if trail.at != target {
            return false;
        }
        trail.keep(target, trail.carry);
        trail.wants.retain(|page| *page != target);
        true
    })
}

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "short fixtures and the rows they are drawn as"
)]
mod tests {
    use super::*;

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
    fn rows(styled: &[u8], cols: usize) -> Vec<String> {
        let mut rows = Rows(Vec::new());
        Line::new(styled, cols, Label::Off)
            .with_breaks()
            .paint_rows(&mut rows, 0, 0, usize::MAX)
            .unwrap();
        text(rows)
    }

    /// The rows of `text` laid out as pages that end at each of `ends`.
    fn paged(text: &str, ends: &[usize], cols: usize) -> Vec<String> {
        let (mut from, mut enter, mut all) = (0, Carry::START, Vec::new());
        for &end in ends.iter().chain([&text.len()]) {
            let mut styled = Vec::new();
            page(
                &text[from..end],
                end != text.len(),
                cols,
                enter,
                &mut styled,
            )
            .unwrap();
            all.extend(rows(&styled, cols));
            enter = enter.after(&text[from..end]);
            from = end;
        }
        all
    }

    const TICKS: &str = "\x60\x60\x60";

    /// Split at every line start, and at every pair of them, each item is
    /// drawn as it is in one piece.
    #[test]
    fn every_page_end_leaves_the_rows_as_they_are_in_one_piece() {
        let fenced = format!(
            "# Title\n\nSome *prose* here.\n{TICKS}rust\nfn a() {{}}\n/* open\n**still** a comment\n\n   \
             closed */ let s = \"a\nb\";\n{TICKS}\nBetween.\n  ~~~~\n{TICKS}\n~~~\n# code\n  ~~~~~\n\
             {TICKS}\n{TICKS}\n\n{TICKS}\n\n{TICKS}\n{TICKS}\nplain code with a very long line that wraps past the width of the frame\n\
             {TICKS}{TICKS}  \r\n> a quote\n\n- an item\n{TICKS}python\ndef f():\n    \"\"\"never\n    closed\n"
        );
        let script = "#!/bin/sh\n# a comment\ncat <<EOF\nnot a $comment # here\nEOF\necho 'two\nlines' \"done\"\n";
        let unended = format!("Text.\n{TICKS}\ncode\n{TICKS}\nlast line with no end");
        let empty = format!("{TICKS}js\n{TICKS}\n{TICKS}\n");
        for text in [
            fenced.as_str(),
            script,
            &unended,
            &empty,
            "one line\n",
            "\n\n",
        ] {
            let starts: Vec<usize> = text.match_indices('\n').map(|(at, _)| at + 1).collect();
            let starts = &starts[..starts.len() - usize::from(text.ends_with('\n'))];
            for cols in [12, 80] {
                let whole = paged(text, &[], cols);
                for (n, &first) in starts.iter().enumerate() {
                    assert_eq!(paged(text, &[first], cols), whole, "split at {first}");
                    for &second in &starts[n + 1..] {
                        let split = paged(text, &[first, second], cols);
                        assert_eq!(split, whole, "split at {first} and {second}");
                    }
                }
            }
        }
        // A fence the item never closes is a box left open.
        let whole = paged(&fenced, &[], 80);
        let open = whole
            .iter()
            .rposition(|row| row.contains("╭─ python"))
            .unwrap();
        assert!(
            whole[open + 1..whole.len() - 1]
                .iter()
                .all(|row| row.starts_with("│ "))
        );
        assert_eq!(
            (whole.len() - open, whole.last().unwrap().as_str()),
            (5, "")
        );
        // The script is lexed from where the page before it stopped.
        let at = script.find("not a").unwrap();
        let mut styled = Vec::new();
        page(
            &script[at..],
            false,
            80,
            Carry::START.after(&script[..at]),
            &mut styled,
        )
        .unwrap();
        let mut fresh = Vec::new();
        page(&script[at..], false, 80, Carry::START, &mut fresh).unwrap();
        assert_ne!(styled, fresh);
    }

    /// A page can end part way through a line longer than a page. The
    /// rest of that line opens and closes nothing, whatever it holds.
    #[test]
    fn a_page_end_inside_a_line_leaves_the_rest_of_the_line_alone() {
        let long = "x".repeat(300);
        let text = format!(
            "Before.\n{long}{TICKS}rust {long}\n# After **this**.\n{TICKS}text\n{long}{TICKS}\n> still code\n{TICKS}\nEnd.\n"
        );
        let whole = paged(&text, &[], 80);
        let tail = whole.iter().position(|row| row.contains("After")).unwrap();
        let (open, close) = (
            text.find(TICKS).unwrap(),
            text.rfind(&format!("{TICKS}\n>")).unwrap(),
        );
        for ends in [
            &[open][..],
            &[close],
            &[open, close],
            &[open - 7, open, open + 3, close, close + 1],
        ] {
            let rows = paged(&text, ends, 80);
            assert_eq!(
                rows.iter().filter(|row| row.contains('╭')).count(),
                1,
                "{ends:?}"
            );
            let at = rows.iter().position(|row| row.contains("After")).unwrap();
            // From the next line on, the rows are those of the item in one piece,
            // but for the long line of code that the second cut divides.
            let (cut, one) = (&rows[at..], &whole[tail..]);
            assert_eq!(cut[..2], one[..2], "{ends:?}");
            assert_eq!(cut[cut.len() - 4..], one[one.len() - 4..], "{ends:?}");
            assert!(
                cut[2..cut.len() - 3]
                    .iter()
                    .all(|row| row.starts_with("│ ")),
                "{ends:?}"
            );
            // Every byte of the long line is shown once.
            let shown: String = rows[1..at].concat();
            assert_eq!(shown, format!("{long}{TICKS}rust {long}"), "{ends:?}");
        }
    }

    /// Reading down an item of any length holds a bounded number of states,
    /// and a page whose state was let go is stepped to again, not guessed.
    #[test]
    fn the_states_held_for_one_item_are_bounded() {
        let dir = std::env::temp_dir().join(format!("roost-trail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("long").into_os_string().into_string().unwrap();
        let item = 0..(KEPT as u64 + 200) * PAGE;
        std::fs::File::create(&path)
            .unwrap()
            .set_len(item.end)
            .unwrap();
        let page = |n: u64| Source {
            path: path.as_str().into(),
            page: n * PAGE..(n + 1) * PAGE,
            item: item.clone(),
        };
        let stamp = page(0).stamp().unwrap();
        SCANNED.set(0);
        for n in 0..KEPT as u64 + 100 {
            assert!(enter(&page(n), stamp, "").is_some(), "page {n}");
        }
        assert_eq!(SCANNED.get(), 0);
        assert_eq!(TRAILS.with_borrow(|trails| trails[0].seen.len()), KEPT);
        // The states of the first pages were the least lately used.
        assert!(ready(&page(3), stamp) && enter(&page(3), stamp, "").is_some());
        assert_eq!(SCANNED.get(), 3);
        assert!(!walking());
        std::fs::remove_file(path).unwrap();
    }

    /// Text whose fences all close is drawn as a short message draws it.
    #[test]
    fn whole_fences_are_drawn_as_a_short_message_draws_them() {
        let text = format!(
            "# Title\n\n{TICKS}rust\nfn a() {{}}\n{TICKS}\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n~~~\n{TICKS}\n~~~\n{TICKS}\n{TICKS}\nEnd.\n"
        );
        let script = "#!/usr/bin/env python3\nprint('x')\n";
        for text in [text.as_str(), script] {
            let mut short = Vec::new();
            message::render(text, 60, &mut short).unwrap();
            assert_eq!(paged(text, &[], 60), rows(&short, 60));
        }
    }
}
