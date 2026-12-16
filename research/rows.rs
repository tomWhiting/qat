//! R69. Alternate the two input paths to the same screen on the same frames.
use qat_view::rows::{Label, Line, RowSink};
use qat_view::screen::Screen;
use std::hint::black_box;
use std::io::{self, Write};
use std::time::Instant;

fn run<const DIRECT: bool>(lines: &[Vec<u8>], n: usize) -> io::Result<(usize, u128)> {
    let mut screen = Screen::default();
    let mut image = Vec::with_capacity(16384);
    let mut bytes = 0;
    let start = Instant::now();
    for step in 0..n {
        image.clear();
        let at = step % 2;
        let page = &lines[at..at + 34];
        let mut frame = screen.begin(&mut image, 35);
        if DIRECT {
            let mut rows = frame.into_rows()?;
            for (i, line) in page.iter().enumerate() {
                Line::plain(line, 80, Label::Off).paint_rows(&mut rows, 0, i, 1)?;
            }
            rows.writer(34)?.write_all(b"q quit")?;
            rows.finish()?;
        } else {
            for (i, line) in page.iter().enumerate() {
                Line::plain(line, 80, Label::Off).paint(&mut frame, 0, i + 1, 1)?;
            }
            frame.write_all(b"\x1b[35;1Hq quit")?;
            frame.finish()?;
        }
        bytes += black_box(&image).len();
    }
    Ok((bytes, start.elapsed().as_nanos() / n as u128))
}

fn main() -> io::Result<()> {
    let lines: Vec<_> = (0..35)
        .map(|i| format!("{i:02} {:x<60}", " ").into_bytes())
        .collect();
    for round in 0..8 {
        let run_a = || run::<false>(&lines, 4000);
        let run_b = || run::<true>(&lines, 4000);
        let (a, b) = if round % 2 == 0 {
            (run_a()?, run_b()?)
        } else {
            let b = run_b()?;
            (run_a()?, b)
        };
        assert_eq!(a.0, b.0);
        println!("{} {} {}", a.0, a.1, b.1);
    }
    Ok(())
}
