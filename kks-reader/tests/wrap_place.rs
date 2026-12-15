//! Regression: an over-wide prose token breaks at qat-view's own row
//! boundary, each piece keeps exactly its source bytes, and a held byte in
//! the first piece shows that piece.

use std::io;
use std::ops::Range;

use kks_reader::clock::VirtualClock;
use kks_reader::document::{Document, Markdown};
use kks_reader::reader::{Anchor, Reader, View};
use kks_reader::render::{self, Tok};
use kks_reader::rendition::{PromptMode, Rendition};
use kks_reader::speech::{SpeechEngine as _, Synthetic};
use kks_reader::transform::{Direct, Transformer as _, produce};
use qat_view::rows::{Label, Line};

fn cells(text: &[u8]) -> usize {
    Line::plain(text, 1 << 20, Label::Off)
        .append_stream(&mut io::sink(), None, usize::MAX)
        .ok()
        .flatten()
        .map_or(0, |(_, column)| column)
}

fn reader(source: &str, cols: usize) -> Reader {
    let doc = Document::new("t.md", source.as_bytes().to_vec(), &Markdown);
    let mut reader = Reader::new(doc.clone(), Box::new(VirtualClock::default()), 6, cols);
    let mut engine = Synthetic::new(false);
    let index = reader.begin(Rendition::new(
        PromptMode::Direct,
        Direct.describe(),
        engine.describe(),
    ));
    produce(
        &doc,
        PromptMode::Direct,
        &mut Direct,
        &mut engine,
        &mut |p| reader.ingest(index, p),
    );
    reader.view = View::Original;
    reader
}

fn wide() -> String {
    format!("Wide: {} then 日本語テキスト wraps.\n", "漢字".repeat(20))
}

/// The block holding `needle`, the token's range within that block, and
/// the layout pieces painted from it.
fn pieces(r: &Reader, needle: &str) -> (usize, Range<usize>, Vec<Tok>, Vec<usize>, Vec<u8>) {
    let lay = render::layout(r, View::Original, &r.now());
    let at = String::from_utf8_lossy(&r.doc.bytes)
        .find(needle)
        .expect("needle");
    let item = r
        .doc
        .blocks
        .iter()
        .position(|b| b.span.contains(&at))
        .expect("block");
    let start = at - r.doc.blocks[item].span.start;
    let token = start..start + needle.len();
    let toks = lay.items[item]
        .toks
        .iter()
        .filter(|t| t.src.start < token.end && token.start < t.src.end)
        .cloned()
        .collect();
    (
        item,
        token,
        toks,
        lay.items[item].row_src.clone(),
        lay.items[item].bytes.clone(),
    )
}

/// Every piece paints exactly the source bytes it claims, contiguously,
/// within the row, and no piece starts inside a joined or combining
/// sequence. Continuation rows begin at their piece's own source byte.
fn exact(r: &Reader, needle: &str, limit: usize) -> Vec<(Range<usize>, Range<usize>)> {
    let (item, token, toks, row_src, bytes) = pieces(r, needle);
    let text = &r.doc.bytes[r.doc.blocks[item].span.clone()];
    assert!(!toks.is_empty(), "{needle:?} painted");
    assert_eq!(
        toks[0].src.start, token.start,
        "first piece starts the token"
    );
    assert_eq!(
        toks.last().unwrap().src.end,
        token.end,
        "last piece ends the token"
    );
    let mut total = 0;
    for (i, t) in toks.iter().enumerate() {
        if i > 0 {
            assert_eq!(t.src.start, toks[i - 1].src.end, "pieces are contiguous");
            assert_eq!(
                row_src[t.row], t.src.start,
                "continuation row starts at its piece"
            );
        }
        let source = String::from_utf8(text[t.src.clone()].to_vec()).expect("utf-8 piece");
        let painted = std::str::from_utf8(&bytes[t.out.clone()]).expect("utf-8 out");
        assert!(
            !painted.starts_with(['\u{200d}', '\u{301}']),
            "piece {i} starts a cluster"
        );
        assert_eq!(
            painted,
            source.replace('\u{1b}', "\u{241b}"),
            "piece {i} paints its own bytes"
        );
        assert_eq!(t.cols.len(), cells(painted.as_bytes()), "piece {i} width");
        assert!(
            t.cols.end <= limit,
            "piece {i} fits: {:?} > {limit}",
            t.cols
        );
        total += t.cols.len();
    }
    let whole = String::from_utf8(text[token].to_vec())
        .unwrap()
        .replace('\u{1b}', "\u{241b}");
    assert_eq!(
        total,
        cells(whole.as_bytes()),
        "pieces sum to the token's width"
    );
    toks.iter()
        .map(|t| (t.src.clone(), t.cols.clone()))
        .collect()
}

#[test]
fn wide_token_pieces_have_exact_boundaries() {
    let token = "漢字".repeat(20);
    let r = reader(&wide(), 60);
    let got = exact(&r, &token, 60);
    // 29 ideographs (58 cells) after the 2-cell gutter, then 11.
    assert_eq!(got, vec![(6..93, 2..60), (93..126, 2..24)]);
    let r = reader(&wide(), 100);
    let got = exact(&r, &token, 90);
    // 10-cell centring pad, gutter, 78-cell text column: 39 then 1.
    assert_eq!(got, vec![(6..123, 12..90), (123..126, 12..14)]);
}

#[test]
fn held_byte_shows_the_piece_that_paints_it() {
    for (cols, split) in [(60, 93), (100, 123)] {
        let mut r = reader(&wide(), cols);
        let lay = render::layout(&r, View::Original, &r.now());
        for offset in [0, 6, 18, split - 3, split - 1, split, 125, 127] {
            r.views[View::Original.index()].follow = false;
            r.views[View::Original.index()].anchor = Anchor { item: 0, offset };
            let shown = render::top(&r, View::Original, &lay) - lay.starts[0];
            let truth: Vec<usize> = lay.items[0]
                .toks
                .iter()
                .filter(|t| t.src.contains(&offset))
                .map(|t| t.row)
                .collect();
            // The first row claiming the byte is where it is painted.
            assert_eq!(shown, truth[0], "cols {cols} byte {offset} shows its row");
            assert_eq!(truth.len(), 1, "cols {cols} byte {offset} painted once");
        }
    }
}

#[test]
fn joined_emoji_stay_whole() {
    let token = "👩\u{200d}💻".repeat(40);
    let source = format!("{token}\n");
    for (cols, limit) in [(60, 60), (100, 90)] {
        let r = reader(&source, cols);
        // Check painted pieces alone, before source ranges.
        let (_, _, toks, _, bytes) = pieces(&r, &token);
        let painted: Vec<&str> = toks
            .iter()
            .map(|t| std::str::from_utf8(&bytes[t.out.clone()]).expect("utf-8"))
            .collect();
        assert!(
            painted.iter().all(|p| !p.starts_with('\u{200d}')),
            "cols {cols}: a piece starts with a bare joiner"
        );
        let total: usize = toks.iter().map(|t| t.cols.len()).sum();
        assert_eq!(total, 80, "cols {cols}: 40 joined emoji are 80 cells");
        let got = exact(&r, &token, limit);
        assert!(
            got.iter().all(|(src, _)| src.len() % 11 == 0),
            "cols {cols}: {got:?}"
        );
    }
}

#[test]
fn combining_and_transformed_pieces_map_to_source() {
    let marks = "e\u{301}".repeat(70);
    let controls = "ab\u{1b}".repeat(30);
    let source = format!("{marks}\n\n{controls}\n\nshort zebra word\n");
    for (cols, limit) in [(60, 60), (100, 90)] {
        let r = reader(&source, cols);
        let got = exact(&r, &marks, limit);
        assert!(
            got.iter().all(|(src, _)| src.len() % 3 == 0),
            "cols {cols}: {got:?}"
        );
        // ESC paints as a 3-byte U+241B, so painted and source offsets
        // differ; the cut still lands on the source byte it paints.
        let got = exact(&r, &controls, limit);
        let want = if cols == 60 {
            vec![(0..58, 2..60), (58..90, 2..34)]
        } else {
            vec![(0..78, 12..90), (78..90, 12..24)]
        };
        assert_eq!(
            got.iter()
                .map(|(s, c)| (s.clone(), c.clone()))
                .collect::<Vec<_>>(),
            want
        );
        // An ordinary word is untouched: one piece, its whole bytes.
        let got = exact(&r, "zebra", limit);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0.len(), 5);
    }
}

/// The timed word over the whole token and its midpoint.
fn timed(r: &Reader, at: usize) -> (Range<usize>, u64) {
    r.rendition()
        .expect("rendition")
        .sentences
        .iter()
        .filter_map(|s| Some((s.source.clone()?, s.timing.as_ref()?)))
        .flat_map(|(src, t)| {
            t.words.iter().map(move |w| {
                (
                    src.start + w.range.start..src.start + w.range.end,
                    u64::midpoint(w.start_ms, w.end_ms),
                )
            })
        })
        .find(|(range, _)| range.contains(&at))
        .expect("timed word")
}

/// Painted rows as (text, inverse text), trimmed of trailing blanks.
fn painted(r: &Reader) -> Vec<(String, String)> {
    let mut frame = Vec::new();
    render::frame(r, &mut frame).expect("frame");
    render::rows_of(&frame, r.rows)
}

/// Emphasis must cover every visible piece of the word,
/// with nothing else inverted, including when only the second is shown.
#[test]
fn emphasis_covers_every_piece_of_a_wrapped_word() {
    for (cols, first, second) in [(60, 29, 11), (100, 39, 1)] {
        let mut r = reader(&wide(), cols);
        let (range, ms) = timed(&r, 6);
        assert_eq!(range, 6..126);
        r.pos_ms = ms;
        let ideographs: Vec<char> = "漢字".repeat(20).chars().collect();
        let head: String = ideographs[..first].iter().collect();
        let tail: String = ideographs[first..].iter().collect();
        assert_eq!(first + second, 40);
        let inverse = |rows: &[(String, String)]| -> Vec<String> {
            rows.iter()
                .map(|(_, inv)| inv.clone())
                .filter(|inv| !inv.is_empty())
                .collect()
        };
        let lay = render::layout(&r, View::Original, &r.now());
        let first_piece = lay.items[0].toks.iter().find(|t| t.src.start == 6).unwrap();
        assert_eq!(lay.current, Some((0, first_piece.row)));
        let follow = painted(&r);
        assert_eq!(
            inverse(&follow),
            vec![head.clone(), tail.clone()],
            "cols {cols} following"
        );
        // Hold byte 93 (60) or 123 (100) at the top: the first piece is
        // offscreen and the second still carries the emphasis.
        let split = 6 + 3 * first;
        r.views[View::Original.index()].follow = false;
        r.views[View::Original.index()].anchor = Anchor {
            item: 0,
            offset: split,
        };
        let held = painted(&r);
        assert!(
            !held.iter().any(|(text, _)| text.contains(&head)),
            "cols {cols}"
        );
        assert_eq!(inverse(&held), vec![tail.clone()], "cols {cols} held");
        // Emphasis off: same text and top, nothing inverted.
        r.emphasize_word = false;
        let plain = painted(&r);
        assert_eq!(
            plain.iter().map(|(t, _)| t).collect::<Vec<_>>(),
            held.iter().map(|(t, _)| t).collect::<Vec<_>>(),
            "cols {cols} text"
        );
        assert!(inverse(&plain).is_empty(), "cols {cols} no emphasis");
    }
}

/// A token wider than the 2^20-column
/// measuring line was measured by its final column and never split.
#[test]
fn a_token_wider_than_the_measuring_line_still_breaks() {
    let n = (1 << 20) + 1;
    let source = format!("{}\n", "a".repeat(n));
    let doc = Document::new("t.md", source.into_bytes(), &Markdown);
    let mut r = Reader::new(doc, Box::new(VirtualClock::default()), 6, 60);
    r.view = View::Original;
    let lay = render::layout(&r, View::Original, &r.now());
    let toks = &lay.items[0].toks;
    assert_eq!(toks.len(), n.div_ceil(58), "58 letters per row");
    assert!(toks.iter().all(|t| t.cols.end <= 60), "every piece fits");
    assert!(toks.windows(2).all(|w| w[0].src.end == w[1].src.start));
    assert_eq!((toks[0].src.start, toks[toks.len() - 1].src.end), (0, n));
}

/// The Spoken view paints a long timed word on every visible row too,
/// driven by commands on a paused virtual clock. Scrolling, both toggles
/// and resizing never seek or change pause, and only the word is inverted.
#[test]
fn spoken_emphasis_covers_every_piece_through_commands() {
    use kks_reader::reader::Command;

    let ideographs: Vec<char> = "漢字".repeat(20).chars().collect();
    let run = |range: Range<usize>| -> String { ideographs[range].iter().collect() };
    let inverse = |rows: &[(String, String)]| -> Vec<String> {
        rows.iter()
            .map(|(_, inv)| inv.clone())
            .filter(|inv| !inv.is_empty())
            .collect()
    };
    for (cols, first) in [(60, 29), (100, 39)] {
        let (head, tail) = (run(0..first), run(first..40));
        let doc = Document::new("t.md", wide().into_bytes(), &Markdown);
        let clock = VirtualClock::default();
        let mut r = Reader::new(doc.clone(), Box::new(clock.clone()), 6, cols);
        let mut engine = Synthetic::new(false);
        let index = r.begin(Rendition::new(
            PromptMode::Direct,
            Direct.describe(),
            engine.describe(),
        ));
        produce(
            &doc,
            PromptMode::Direct,
            &mut Direct,
            &mut engine,
            &mut |p| {
                r.ingest(index, p);
            },
        );
        assert_eq!(r.view, View::Spoken);
        r.apply(Command::TogglePause);
        let (range, ms) = timed(&r, 6);
        assert_eq!(range, 6..126);
        clock.hold_at(ms);
        r.tick();
        assert!(r.paused());
        let follow = painted(&r);
        assert_eq!(
            inverse(&follow),
            vec![head.clone(), tail.clone()],
            "cols {cols} spoken following"
        );
        let lay = render::layout(&r, View::Spoken, &r.now());
        let piece = lay.items[0].toks.iter().find(|t| t.src.start == 6);
        assert_eq!(
            lay.current.map(|c| c.1),
            piece.map(|t| t.row),
            "cols {cols}: follow targets the first piece"
        );

        // Scroll until only the second piece remains, then both toggles
        // and a resize round trip. The player never sees a seek or a
        // pause call; the held row and its emphasis come back unchanged.
        let player = || {
            let s = clock.0.borrow();
            (s.seeks.len(), s.pause_calls, s.pos, s.paused)
        };
        let before = player();
        r.apply(Command::LineDown);
        r.apply(Command::LineDown);
        assert!(
            !r.views[View::Spoken.index()].follow,
            "cols {cols} detached"
        );
        let held = painted(&r);
        assert!(
            held[0].0.contains(&tail),
            "cols {cols} tail on top: {held:?}"
        );
        assert!(!held.iter().any(|(text, _)| text.contains(&head)));
        assert_eq!(inverse(&held), vec![tail.clone()], "cols {cols} held");
        assert_eq!(player(), before, "cols {cols} scroll");
        r.apply(Command::ToggleWord);
        let plain = painted(&r);
        assert_eq!(
            plain.iter().map(|(t, _)| t).collect::<Vec<_>>(),
            held.iter().map(|(t, _)| t).collect::<Vec<_>>(),
            "cols {cols} emphasis off keeps text and top"
        );
        assert!(inverse(&plain).is_empty(), "cols {cols} emphasis off");
        assert_eq!(player(), before, "cols {cols} ToggleWord off");
        r.apply(Command::ToggleWord);
        assert_eq!(painted(&r), held, "cols {cols} emphasis back");
        assert_eq!(player(), before, "cols {cols} ToggleWord on");
        let other = if cols == 60 { 100 } else { 60 };
        for (command, view) in [
            (Command::ToggleView, View::Original),
            (
                Command::Resize {
                    rows: 6,
                    cols: other,
                },
                View::Original,
            ),
            (Command::ToggleView, View::Spoken),
            (Command::Resize { rows: 6, cols }, View::Spoken),
        ] {
            let label = format!("cols {cols} {command:?}");
            r.apply(command);
            assert_eq!(r.view, view, "{label}: view");
            assert_eq!(player(), before, "{label}: player");
            let rows = painted(&r);
            // At either width some piece of the word stays inverted, and
            // nothing but the word's own ideographs is.
            let inv = inverse(&rows);
            assert!(!inv.is_empty(), "{label}: emphasis kept");
            assert!(
                inv.iter()
                    .all(|i| i.chars().all(|c| c == '漢' || c == '字')),
                "{label}: bleed {inv:?}"
            );
        }
        assert_eq!(painted(&r), held, "cols {cols} held after round trip");
        r.apply(Command::Follow);
        assert_eq!(
            inverse(&painted(&r)),
            vec![head, tail],
            "cols {cols} follow"
        );
        assert_eq!(player(), before, "cols {cols} follow does not seek");
    }
}

#[test]
fn timed_part_of_a_compound_stops_at_its_own_edges() {
    // A speech engine can time two parts of the same token separately.
    // The escape before the word also changes the painted byte offsets.
    for (prefix, count, suffix) in [
        ("pre-", 1, "-tail"),
        ("pre-", 11, "-tail"),
        ("p\u{1b}e-", 11, "."),
        ("", 1, "."),
    ] {
        let target = "middle".repeat(count);
        let mut r = reader(&format!("{prefix}{target}{suffix}"), 60);
        let sentence = &mut r.renditions[0].sentences[0];
        let timing = sentence.timing.as_mut().unwrap();
        let tsv = format!("word\tstart_sec\tend_sec\n{target}\t0.0\t0.1\n");
        timing.words = kks_reader::native::word_times(&sentence.text, &tsv, timing.end_ms).unwrap();
        timing.exact_words = true;
        r.pos_ms = 50;
        assert_eq!(r.now().word_text, target);
        for view in [View::Spoken, View::Original] {
            r.view = view;
            let parts: String = painted(&r).into_iter().map(|(_, inv)| inv).collect();
            assert_eq!(parts, target, "{view:?} {prefix:?}");
        }
    }
}

#[test]
fn deeply_indented_code_leaves_room_for_a_wide_character() {
    let r = reader(&format!("```\n{}漢字\n```\n", " ".repeat(40)), 24);
    let lay = render::layout(&r, View::Original, &r.now());
    let item = &lay.items[0];
    let mut observed = String::new();
    for t in &item.toks {
        assert!(t.cols.end <= r.cols, "off-screen token {t:?}");
        let text = std::str::from_utf8(&item.bytes[t.out.clone()]).unwrap();
        if text.contains(['漢', '字']) {
            observed.push_str(text);
        }
    }
    assert_eq!(observed, "漢字");
}
