//! Reference for literal search within one decoded CSV column. A hit is
//! the source bytes that spell it, published once its row has settled.
//! Each field is materialised. Nothing here is a shipped path.
use lodestone_search::{Direction, Pattern, Scan};
use qat_table::{Dialect, Error, ErrorKind, Field, Scanner};
use std::ops::Range;

/// Shorter than the longest needle, so a partial match crosses windows.
const GRANT: usize = 2;

type ExpectedSpans = &'static [(u64, u64)];

fn index(at: u64) -> usize {
    usize::try_from(at).expect("small fixture")
}

/// Decode one settled field across the cut and append its hits in order.
fn hits(
    source: &[u8],
    cut: usize,
    field: &Field,
    pattern: &Pattern,
    out: &mut Vec<Range<u64>>,
) -> Result<(), Error> {
    // One source span per decoded byte.
    let (mut text, mut origin) = (Vec::new(), Vec::new());
    let mut decoder = field.decoder();
    while !decoder.done() {
        let at = index(decoder.offset());
        let mut bytes = &source[at..if at < cut { cut } else { source.len() }];
        while let Some(part) = decoder.next(&mut bytes)? {
            let Range { start, end } = part.span;
            if part.bytes.len() as u64 == end - start {
                origin.extend((start..end).map(|at| (at, at + 1)));
            } else {
                // A decoded quote stands for both of its source bytes.
                origin.push((start, end));
            }
            text.extend_from_slice(part.bytes);
        }
    }
    let n = pattern.bytes().len();
    let eligible = 0..(text.len() + 1).saturating_sub(n) as u64;
    let mut scan = Scan::new(Direction::Forward, eligible, n);
    while let Some(window) = scan.next_window(GRANT) {
        if let Some(found) = scan.feed(pattern, &text[index(window.start)..index(window.end)]) {
            let first = index(found);
            out.push(origin[first].0..origin[first + n - 1].1);
        }
    }
    Ok(())
}

fn publish(
    source: &[u8],
    cut: usize,
    column: usize,
    pattern: &Pattern,
    published: &mut Vec<Range<u64>>,
) -> Result<(), Error> {
    let (mut row, mut seen) = (Vec::new(), 0);
    let mut settle = |field: &Field| -> Result<(), Error> {
        seen += 1;
        if seen == column {
            hits(source, cut, field, pattern, &mut row)?;
        }
        if field.last() {
            seen = 0;
            published.append(&mut row);
        }
        Ok(())
    };
    let mut scanner = Scanner::new(Dialect::Csv);
    for mut part in [&source[..cut], &source[cut..]] {
        while let Some(field) = scanner.next(&mut part)? {
            settle(&field)?;
        }
    }
    if let Some(field) = scanner.finish()? {
        settle(&field)?;
    }
    Ok(())
}

/// Hits from settled rows in source order, then how the source ended.
/// Columns count from one. The source arrives in two parts.
fn search(
    source: &[u8],
    cut: usize,
    column: usize,
    needle: &[u8],
) -> (Vec<Range<u64>>, Result<(), Error>) {
    let pattern = Pattern::new(needle).expect("nonempty needle");
    let mut published = Vec::new();
    let end = publish(source, cut, column, &pattern, &mut published);
    (published, end)
}

fn spans(list: &[(u64, u64)]) -> Vec<Range<u64>> {
    list.iter().map(|&(start, end)| start..end).collect()
}

#[test]
fn the_design_trace_maps_decoded_hits_to_their_source_spelling_at_every_cut() {
    // The hand-labelled CSV trace in docs/design.md. Field [2,11) of
    // the first record decodes to b CR LF c quote d.
    let trace = b"a,\"b\r\nc\"\"d\",e\r\nx,y,z";
    let cases: [(usize, &[u8], ExpectedSpans); 10] = [
        (2, b"\"", &[(7, 9)]),
        (2, b"\r\n", &[(4, 6)]),
        // Literal run, decoded quote, literal run.
        (2, b"c\"d", &[(6, 10)]),
        (2, b"b\r\nc\"d", &[(3, 10)]),
        // The second record starts at 15 and none starts at 6.
        (2, b"y", &[(17, 18)]),
        (1, b"c", &[]),
        (1, b"\"", &[]),
        (3, b"\"", &[]),
        (2, b"e", &[]),
        (4, b"z", &[]),
    ];
    for cut in 0..=trace.len() {
        for &(column, needle, expected) in &cases {
            assert_eq!(
                search(trace, cut, column, needle),
                (spans(expected), Ok(())),
                "cut {cut} column {column} needle {needle:?}"
            );
        }
    }
}

#[test]
fn a_malformed_suffix_withholds_the_hit_in_its_own_row_at_every_cut() {
    // Column 2 holds one decoded quote in both rows. The second field
    // [12,16) settles at its comma before the row fails or completes.
    let head = b"k,\"\"\"\",ok\nk,\"\"\"\",";
    let quote = |offset| Error {
        offset,
        kind: ErrorKind::QuoteInBareField,
    };
    let open = |offset| Error {
        offset,
        kind: ErrorKind::Unterminated,
    };
    let cases: [(&[u8], ExpectedSpans, Result<(), Error>); 3] = [
        (b"ef\n", &[(3, 5), (13, 15)], Ok(())),
        (b"e\"f\n", &[(3, 5)], Err(quote(18))),
        (b"\"u", &[(3, 5)], Err(open(19))),
    ];
    for (tail, expected, end) in cases {
        let source = [&head[..], tail].concat();
        for cut in 0..=source.len() {
            assert_eq!(
                search(&source, cut, 2, b"\""),
                (spans(expected), end),
                "cut {cut} tail {tail:?}"
            );
        }
    }
}
