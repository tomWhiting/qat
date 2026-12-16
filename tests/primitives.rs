//! One live selection across the public APIs, without a pager or terminal.
#![cfg(unix)]

use lodestone_search::{Direction, Pattern, Scan};
use qat_index::Goal;
use qat_source::pages::Pages;
use qat_terminal::input::{Decoder, Input};
use qat_view::rows::{Label, Line};
use qat_view::screen::Screen;
use std::io;

#[test]
fn click_and_split_search_identify_the_same_bytes() -> io::Result<()> {
    let mut source = Pages::live()?;
    let mut input = "first\nabc界!".as_bytes();
    source.ingest(&mut input, 0)?;
    let goal = Goal::Line(2);
    let (start, _) = goal
        .advance((0, 0), source.window(0)?, None)
        .expect("second line");
    let pattern = Pattern::new("界".as_bytes())?;
    let mut scan = Scan::new(
        Direction::Forward,
        0..source.end() - 2,
        pattern.bytes().len(),
    );
    let found = loop {
        let part = scan.next_window(2).expect("match across a cut");
        let n = usize::try_from(part.end - part.start).expect("two-byte budget");
        if let Some(hit) = scan.feed(&pattern, &source.window(part.start)?[..n]) {
            break hit;
        }
    };
    let bytes = source.at(start)?.expect("retained").bytes;
    let line = Line::plain(bytes, 4, Label::Off);
    let mut screen = Screen::default();
    let mut output = Vec::new();
    for pass in 0..2 {
        output.clear();
        let mut frame = screen.defer(2, 0..2)?;
        assert_eq!(line.paint_rows(&mut frame, 0, 0, 2)?, 2);
        frame.present(&mut output)?;
        assert_eq!(output.is_empty(), pass == 1);
    }

    // One-based SGR left press on the second column of the wide glyph.
    let mut pressed = None;
    Decoder::new().feed_all(b"\x1b[<0;2;2M", |event| pressed = Some(event));
    let Some(Input::Mouse(mouse)) = pressed else {
        panic!("expected a mouse report");
    };
    let range = line
        .hit(usize::from(mouse.row) - 1, usize::from(mouse.col) - 1)
        .expect("painted cell");
    assert_eq!(start + range.start as u64, found);
    assert_eq!(&bytes[range], pattern.bytes());
    Ok(())
}
