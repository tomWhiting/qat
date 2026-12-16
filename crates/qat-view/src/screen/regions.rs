use super::{
    tests::{apply, draw},
    *,
};
use crate::rows::RowSink;

fn present<const CAP: usize, const H: usize>(
    screen: &mut CachedScreen<CAP, H>,
    rows: &[&str],
    region: Range<usize>,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut frame = screen
        .begin_region(&mut out, rows.len(), region)
        .expect("region");
    for (i, row) in rows.iter().enumerate() {
        if !row.is_empty() {
            write!(frame, "\x1b[{};1H{row}", i + 1).expect("stage");
        }
    }
    frame.finish().expect("finish");
    out
}

fn deferred(screen: &mut Screen, rows: &[&str], region: Range<usize>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut frame: Deferred<'_> = screen.defer(rows.len(), region).expect("region");
    for (i, row) in rows.iter().enumerate() {
        if !row.is_empty() {
            frame.row(i, row.as_bytes()).expect("row");
        }
    }
    frame.present(&mut out).expect("present");
    out
}

fn ordered(
    screen: &mut Screen,
    rows: &[&str],
    region: Option<Range<usize>>,
) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let frame = match region {
        Some(r) => screen.begin_region(&mut out, rows.len(), r)?,
        None => screen.begin(&mut out, rows.len()),
    };
    let mut frame = frame.into_rows()?;
    for (i, row) in rows.iter().enumerate() {
        if !row.is_empty() {
            frame.writer(i)?.write_all(row.as_bytes())?;
        }
    }
    frame.finish()?;
    Ok(out)
}

#[test]
fn ordered_status_and_overflow_match_the_addressed_stream() -> io::Result<()> {
    let mut a = Screen::default();
    let mut b = Screen::default();
    let large = "z".repeat(BYTES + 1);
    for text in ["x", "", "y", &large, "x", "y"] {
        assert_eq!(
            ordered(&mut a, &[text, "", "status"], None)?,
            draw(&mut b, &[text, ""], "status")
        );
    }
    assert!(ordered(&mut a, &["text", ""], None).is_err());
    let mut out = Vec::new();
    let mut rows = a.begin(&mut out, 3).into_rows()?;
    rows.writer(1)?.write_all(b"x")?;
    assert!(rows.writer(1).is_err());
    assert!(rows.finish().is_err());
    assert_eq!(out, b"");
    Ok(())
}

#[test]
fn fixed_and_moving_rows_follow_the_full_image() {
    let mut screen = Screen::default();
    let mut direct = Screen::default();
    let mut streaming = Screen::default();
    let mut rows = [const { Vec::new() }; 5];
    let mut shifts = 0;
    for region in [0..0, 2..3, 0..4, 1..5, 1..4, 0..5] {
        let images: [[&str; 5]; 32] = std::array::from_fn(|bits| {
            std::array::from_fn(|i| {
                if bits & (1 << i) == 0 {
                    ""
                } else {
                    "longer   "
                }
            })
        });
        for a in &images {
            for b in &images {
                let before = present(&mut screen, a, region.clone());
                assert_eq!(deferred(&mut direct, a, region.clone()), before);
                assert_eq!(
                    ordered(&mut streaming, a, Some(region.clone())).expect("stream"),
                    before
                );
                apply(&mut rows, &before);
                let delta = present(&mut screen, b, region.clone());
                assert_eq!(deferred(&mut direct, b, region.clone()), delta);
                shifts += usize::from(delta.windows(3).any(|cmd| cmd == b"\x1b[M"));
                assert_eq!(
                    ordered(&mut streaming, b, Some(region.clone())).expect("stream"),
                    delta
                );
                apply(&mut rows, &delta);
                assert_eq!(rows, b.map(str::as_bytes), "{region:?} from {a:?} to {b:?}");
            }
        }
    }
    assert!(shifts > 0);
}

#[test]
fn scrolling_with_fixed_header_and_composer_emits_one_row() {
    let mut screen = CachedScreen::<32768>::default();
    let lines: Vec<_> = (0..81).map(|i| format!("{i:04} {:x<232}", " ")).collect();
    let mut rows = [const { Vec::new() }; 80];
    let page = |offset: usize| -> [&str; 80] {
        std::array::from_fn(|i| {
            let step = if (1..76).contains(&i) { offset } else { 0 };
            lines[i + step].as_str()
        })
    };
    for step in [0, 1, 0] {
        let expected = page(step);
        let out = present(&mut screen, &expected, 1..76);
        if !rows[0].is_empty() {
            assert!(out.len() < 270, "rewritten bytes {}", out.len());
            assert!(out.windows(3).any(|cmd| cmd == b"\x1b[M"));
        }
        apply(&mut rows, &out);
        assert_eq!(rows, expected.map(str::as_bytes));
    }
    let mut next = page(1);
    next[0] = "title";
    next[79] = ">";
    let delta = present(&mut screen, &next, 1..76);
    assert!(delta.len() < 300);
    apply(&mut rows, &delta);
    assert_eq!(rows, next.map(str::as_bytes));
}

#[test]
fn explicit_bounds_and_switching_status_policy() {
    let mut screen = Screen::default();
    let mut out = Vec::new();
    let end = 2;
    for (height, region) in [(0, 0..0), (3, 3..end), (2, 0..3)] {
        assert!(
            matches!(screen.begin_region(&mut out, height, region), Err(e) if e.kind() == io::ErrorKind::InvalidInput)
        );
    }
    assert_eq!(out, b"");
    draw(&mut screen, &["a", "b"], "footer");
    assert_eq!(present(&mut screen, &["a", "b", "footer"], 0..2), b"");
    assert_eq!(
        present(&mut screen, &["a", "b", ""], 0..3),
        b"\x1b[3;1H\x1b[2K"
    );
    assert_eq!(
        draw(&mut screen, &["a", "b"], "new"),
        b"\x1b[3;1H\x1b[2Knew"
    );
    assert_eq!(present(&mut screen, &["", "", ""], 0..0), CLEAR);
    assert_eq!(present(&mut screen, &["", "", ""], 0..0), b"");
}

#[test]
fn capacity_and_streaming_are_independent_of_the_bottom_row() {
    let mut screen = CachedScreen::<7, 2>::default();
    let full = present(&mut screen, &["a", ""], 0..2);
    assert_eq!(present(&mut screen, &["a", ""], 0..2), b"");
    assert_eq!(
        present(&mut screen, &["aa", ""], 0..2),
        b"\x1b[H\x1b[2J\x1b[1;1Haa"
    );
    assert_eq!(present(&mut screen, &["a", ""], 0..2), full);
    assert_eq!(present(&mut screen, &["a", "", ""], 0..3), full);
    assert_eq!(present(&mut screen, &["", "", ""], 0..3), CLEAR);
    assert_eq!(
        present(&mut CachedScreen::<0, 0>::default(), &["a", ""], 0..0),
        full
    );
}

#[test]
fn a_failed_insert_never_commits_the_shift() {
    let mut screen = Screen::default();
    let original = ["title", "first", "second", "third", "draft"];
    let full = present(&mut screen, &original, 1..4);
    let mut sink = io::Cursor::new([0; 9]);
    let mut frame = screen.begin_region(&mut sink, 5, 1..4).expect("region");
    frame
        .write_all(b"\x1b[1;1Htitle\x1b[2;1Hsecond\x1b[3;1Hthird\x1b[4;1Hx\x1b[5;1Hdraft")
        .expect("stage");
    assert!(frame.finish().is_err());
    assert_eq!(sink.into_inner(), *b"\x1b[2;1H\x1b[M");
    assert_eq!(present(&mut screen, &original, 1..4), full);
}

#[test]
fn abandoned_and_rejected_candidates_preserve_the_confirmed_screen() -> io::Result<()> {
    let mut screen = Screen::default();
    let old = ["head", "body", ""];
    present(&mut screen, &old, 0..3);
    {
        let mut pending = screen.defer(2, 0..2)?;
        let mut row = pending.writer(0)?;
        write!(row, "obsolete {}", 1)?;
        row.flush()?;
    }
    let end = 1;
    for (height, region) in [(0, 0..0), (ROWS + 1, 0..0), (3, 2..end), (2, 0..3)] {
        assert!(
            matches!(screen.defer(height, region), Err(e) if e.kind() == io::ErrorKind::InvalidInput)
        );
    }
    for index in [0, 1, 3, usize::MAX] {
        let mut pending = screen.defer(3, 1..2)?;
        pending.row(1, b"changed")?;
        assert_eq!(
            pending.row(index, b"x").expect_err("invalid row").kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(pending.row(2, b"late").is_err());
        let mut out = Vec::new();
        assert!(pending.present(&mut out).is_err());
        assert_eq!(out, b"");
    }
    assert_eq!(deferred(&mut screen, &old, 0..3), b"");
    Ok(())
}

#[test]
fn deferred_capacity_is_hard_even_for_a_partial_address() -> io::Result<()> {
    let mut screen = CachedScreen::<8, 2>::default();
    let mut bytes = Vec::new();
    for (first, index) in [(b"123".as_slice(), 0), (b"1", 1)] {
        let mut pending = screen.defer(2, 0..2)?;
        let result = if index == 0 {
            pending.row(index, first)
        } else {
            pending.row(0, first)?;
            pending.row(index, b"")
        };
        assert_eq!(
            result.expect_err("overflow").kind(),
            io::ErrorKind::WriteZero
        );
        assert!(pending.present(&mut bytes).is_err());
        assert_eq!(bytes, b"");
    }
    let mut pending = screen.defer(2, 0..2)?;
    write!(pending.writer(1)?, "{}", 42)?;
    pending.present(&mut bytes)?;
    assert_eq!(bytes, b"\x1b[H\x1b[2J\x1b[2;1H42");
    let mut overflow = screen.defer(2, 0..2)?;
    {
        let mut row = overflow.writer(1)?;
        row.write_all(b"ab")?;
        assert!(row.write_all(b"c").is_err());
        assert!(row.write_all(b"d").is_err());
    }
    assert!(overflow.present(&mut bytes).is_err());
    assert_eq!(bytes, b"\x1b[H\x1b[2J\x1b[2;1H42");
    assert_eq!(present(&mut screen, &["", "42"], 0..2), b"");
    Ok(())
}

#[test]
fn trusted_payloads_are_opaque_and_partial_output_forces_repaint() -> io::Result<()> {
    let mut screen = Screen::default();
    // Colon-delimited SGR is outside the streaming frame parser's grammar.
    let styled = "\x1b[4:3mtext\x1b[0m";
    let full = deferred(&mut screen, &[styled, ""], 0..0);
    assert_eq!(full, format!("\x1b[H\x1b[2J\x1b[1;1H{styled}").as_bytes());
    assert_eq!(deferred(&mut screen, &[styled, ""], 0..0), b"");
    let mut pending = screen.defer(2, 0..0)?;
    pending.row(0, b"changed")?;
    assert!(pending.present(&mut io::Cursor::new([0; 4])).is_err());
    assert_eq!(deferred(&mut screen, &[styled, ""], 0..0), full);
    Ok(())
}

#[test]
fn abandoned_large_frame_cannot_leak_a_partial_repaint() -> io::Result<()> {
    let mut screen = Screen::default();
    let mut out = Vec::new();
    let mut frame = screen.defer(80, 0..76)?;
    for index in 0..65 {
        frame.row(index, &[b'x'; 239])?;
    }
    let error = (65..68)
        .try_for_each(|index| frame.row(index, &[b'x'; 239]))
        .expect_err("the default image holds fewer than 68 rows this wide");
    assert_eq!(error.kind(), io::ErrorKind::WriteZero);
    assert!(frame.present(&mut out).is_err());
    assert_eq!(out, b"");
    Ok(())
}
