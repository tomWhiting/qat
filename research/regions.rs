//! R68. Count bytes handed to a writer for the same complete frames.
//! See docs/research/runtime.md for the standalone build.
use qat_view::screen::CachedScreen;
use std::io::{self, Write};

fn trace<const CAP: usize>(w: usize, h: usize, region: bool) -> io::Result<[usize; 4]> {
    let mut screen = CachedScreen::<CAP>::default();
    let fill = "x".repeat(w - 6);
    let mut bytes = Vec::new();
    let mut counts = [0; 4];
    for (i, (step, suffix)) in [(0, ""), (1, ""), (1, "!"), (1, "!")]
        .into_iter()
        .enumerate()
    {
        bytes.clear();
        let mut frame = if region {
            screen.begin_region(&mut bytes, h, 0..h - 4)?
        } else {
            screen.begin(&mut bytes, h)
        };
        for row in 1..h {
            let n = if row >= h - 3 { 9000 + row } else { row + step };
            write!(frame, "\x1b[{row};1H{n:04} {fill}")?;
        }
        write!(frame, "\x1b[{h};1H> draft{suffix}")?;
        frame.finish()?;
        counts[i] = bytes.len();
    }
    Ok(counts)
}

fn main() -> io::Result<()> {
    println!("columns × rows   [open, scroll, type, repeat]");
    for (w, h) in [(80, 35), (160, 50), (240, 80)] {
        let pager = trace::<16384>(w, h, false)?;
        let fixed = trace::<16384>(w, h, true)?;
        let large = trace::<32768>(w, h, true)?;
        println!("{w}×{h}  pager {pager:?}  region {fixed:?}  larger region {large:?}");
    }
    Ok(())
}
