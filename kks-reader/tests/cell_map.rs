//! Every painted cell of wrapped prose maps back to
//! an exact source byte range, through sanitising (ESC) and qat-view's own
//! control pictures, combining marks and joined emoji, with no gap or
//! overlap across row breaks.

use std::io;
use std::ops::Range;

use kks_reader::clock::VirtualClock;
use kks_reader::document::{Document, Markdown};
use kks_reader::reader::{Reader, View};
use kks_reader::render;
use qat_view::rows::{Label, Line};

fn cells(text: &str) -> usize {
    Line::plain(text.as_bytes(), 1 << 16, Label::Off)
        .append_stream(&mut io::sink(), None, usize::MAX)
        .ok()
        .flatten()
        .map_or(0, |(_, column)| column)
}

fn sanitize(text: &str) -> String {
    text.replace('\u{1b}', "\u{241b}")
}

/// What qat-view paints for `text` alone, as decoded screen characters.
fn display(text: &str) -> String {
    let mut out = Vec::new();
    Line::plain(text.as_bytes(), 1 << 16, Label::Off)
        .paint(&mut out, 0, 1, 1)
        .expect("paint");
    render::rows_of(&out, 1)[0].0.clone()
}

/// Cells of one piece from its own source bytes: each cluster's columns
/// and the source bytes that produced it, from qat-view's width of each
/// source prefix. A scalar that adds no width joins the cluster before it.
fn clusters(source: &str, base: usize, col: usize) -> Vec<(Range<usize>, Range<usize>)> {
    let mut out: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let mut before = 0;
    for (i, c) in source.char_indices() {
        let after = cells(&sanitize(&source[..i + c.len_utf8()]));
        let bytes = base + i..base + i + c.len_utf8();
        if after > before {
            out.push((col + before..col + after, bytes));
        } else {
            // Joins the cluster before it. A provisional cell painted for
            // an unfinished sequence (a trailing joiner) folds back in.
            while out.len() > 1 && out[out.len() - 1].0.start >= col + after {
                let tail = out.pop().expect("checked");
                out.last_mut().expect("checked").1.end = tail.1.end;
            }
            let last = out
                .last_mut()
                .expect("a piece starts with a scalar that has width");
            last.0.end = col + after;
            last.1.end = bytes.end;
        }
        before = after;
    }
    out
}

fn text() -> String {
    // 7 cells and 17 bytes per unit: a, ESC, e + U+0301, a joined emoji, BEL.
    let unit = "a\u{1b}e\u{301}👩\u{200d}💻\u{7}";
    format!(
        "Lead esc\u{1b}[31mred bel\u{7}x del\u{7f}y re\u{301}sume\u{301} 👩\u{200d}💻 {} tail word.\n",
        unit.repeat(30)
    )
}

#[test]
fn every_painted_cell_maps_to_exact_source_bytes() {
    let source = text();
    for cols in [60, 100] {
        let doc = Document::new("t.md", source.clone().into_bytes(), &Markdown);
        let mut r = Reader::new(doc, Box::new(VirtualClock::default()), 40, cols);
        r.view = View::Original;
        let lay = render::layout(&r, View::Original, &r.now());
        let item = &lay.items[0];
        let block = r.doc.blocks[0].span.clone();
        let text = std::str::from_utf8(&r.doc.bytes[block]).expect("utf-8");
        let mut frame = Vec::new();
        render::frame(&r, &mut frame).expect("frame");
        let rows = render::rows_of(&frame, r.rows);
        let mut prev: Option<Range<usize>> = None;
        let mut broken = 0;
        for (row, (painted, _)) in rows.iter().enumerate().take(item.row_src.len()) {
            let toks: Vec<_> = item.toks.iter().filter(|t| t.row == row).collect();
            let mut expect = String::new();
            let mut at = toks.first().map_or(0, |t| t.cols.start);
            for t in &toks {
                // Source to cells inside the piece, exactly and contiguously.
                let map = clusters(&text[t.src.clone()], t.src.start, t.cols.start);
                assert_eq!(
                    map.first().map(|m| m.1.start),
                    Some(t.src.start),
                    "{cols}/{row}"
                );
                assert_eq!(map.last().map(|m| m.1.end), Some(t.src.end), "{cols}/{row}");
                assert_eq!(
                    map.first().map(|m| m.0.start),
                    Some(t.cols.start),
                    "{cols}/{row}"
                );
                assert_eq!(
                    map.last().map(|m| m.0.end),
                    Some(t.cols.end),
                    "{cols}/{row}"
                );
                for w in map.windows(2) {
                    assert_eq!(w[0].0.end, w[1].0.start, "{cols}/{row}: cell gap");
                    assert_eq!(
                        w[0].1.end, w[1].1.start,
                        "{cols}/{row}: source gap or overlap"
                    );
                }
                // Across a row break, a token's next piece starts exactly
                // where the previous one ended.
                if let Some(p) = &prev {
                    if p.end > t.src.start && p.start < t.src.end {
                        panic!("{cols}/{row}: pieces overlap {p:?} {:?}", t.src);
                    }
                    if t.row > 0 && t.cols.start == toks[0].cols.start && p.end == t.src.start {
                        broken += 1;
                    }
                }
                prev = Some(t.src.clone());
                expect.push_str(&" ".repeat(t.cols.start - at));
                expect.push_str(&display(&sanitize(&text[t.src.clone()])));
                at = t.cols.end;
            }
            // The frame paints exactly those cells after the gutter.
            let painted = painted.trim_end();
            let lead = painted.strip_suffix(expect.as_str()).unwrap_or_else(|| {
                panic!("{cols}/{row}: painted {painted:?}\n expected tail {expect:?}")
            });
            assert!(
                lead.chars().all(|c| c == ' ' || c == '▌'),
                "{cols}/{row}: {lead:?}"
            );
        }
        assert!(
            broken >= 2,
            "cols {cols}: the long token crossed {broken} row breaks"
        );
        // Every byte of the long token is covered once, in order.
        let unit_start = text.find("a\u{1b}e").expect("unit");
        let end = text.find(" tail").expect("tail");
        let covered: usize = item
            .toks
            .iter()
            .filter(|t| t.src.start >= unit_start && t.src.end <= end)
            .map(|t| t.src.len())
            .sum();
        assert_eq!(covered, end - unit_start, "cols {cols}");
    }
}
