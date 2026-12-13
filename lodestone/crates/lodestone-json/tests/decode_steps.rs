//! Bounded steps through one validated JSON string, against hand-labelled
//! bytes and spans. Each step passes at most `CHECKPOINT_BYTES` raw interior
//! bytes without splitting a UTF-8 scalar or an escape, including a
//! surrogate pair. Expected boundaries assume each step fills greedily.
use lodestone_json::{CHECKPOINT_BYTES, TextError, Value};
use std::ops::Range;

type Piece = (Range<u64>, Vec<u8>);

const LIMIT: u64 = CHECKPOINT_BYTES as u64;

/// Build a UTF-16 escape at run time so no tool can decode it in the source.
fn esc(hex: &str) -> String {
    format!("{}u{hex}", '\\')
}

/// `n` literal bytes of `a`.
fn run(n: u64) -> String {
    "a".repeat(usize::try_from(n).expect("small"))
}

fn piece(start: u64, end: u64, bytes: &[u8]) -> Piece {
    (start..end, bytes.to_vec())
}

fn local(range: &Range<u64>) -> Range<usize> {
    usize::try_from(range.start).expect("small")..usize::try_from(range.end).expect("small")
}

/// Advance to a terminal result, checking the budget, contiguity, spelling
/// and fusing of every step. Adjacent raw pieces within a step are merged,
/// so a decoder may split literal runs freely. Empty steps are dropped.
fn steps(data: &[u8]) -> (Vec<Vec<Piece>>, Result<(), TextError>) {
    let value = Value::parse(data).expect("valid JSON");
    let mut decoder = value.decoder().expect("string");
    let mut next = value.span().start + 1;
    let mut out = Vec::new();
    loop {
        assert!(out.len() <= data.len(), "no terminal result");
        let mut pieces: Vec<Piece> = Vec::new();
        let result = decoder.advance(|source, bytes| {
            assert_eq!(source.start, next, "gap or overlap at {source:?}");
            next = source.end;
            let spelling = &data[local(&source)];
            assert!(str::from_utf8(bytes).is_ok(), "{source:?} splits a scalar");
            let raw = spelling.len() == bytes.len();
            if raw {
                assert_eq!(spelling, bytes, "literal run changed at {source:?}");
            } else {
                assert_eq!(spelling[0], b'\\', "{source:?} is not an escape");
                assert!(
                    [2, 6, 12].contains(&spelling.len()),
                    "partial escape {source:?}"
                );
            }
            match pieces.last_mut() {
                Some((last, run)) if raw && run.len() as u64 == last.end - last.start => {
                    last.end = source.end;
                    run.extend_from_slice(bytes);
                }
                _ => pieces.push((source, bytes.to_vec())),
            }
        });
        let passed: u64 = pieces.iter().map(|(r, _)| r.end - r.start).sum();
        assert!(passed <= LIMIT, "{passed} raw bytes in one step");
        match result {
            Ok(false) => assert!(passed > 0, "a step without progress"),
            Ok(true) => assert_eq!(next, value.span().end - 1, "ended early"),
            Err(_) => (),
        }
        if !pieces.is_empty() {
            out.push(pieces);
        }
        if result != Ok(false) {
            for _ in 0..2 {
                let again = decoder.advance(|source, _| panic!("{source:?} after the end"));
                assert_eq!(again, result, "not fused");
            }
            return (out, result.map(|_| ()));
        }
    }
}

#[test]
fn escapes_and_literals_keep_their_spans() {
    let data = format!(r#""a\n{}{}{}b""#, esc("00e9"), esc("d83e"), esc("dd80"));
    let expected = vec![vec![
        piece(1, 2, b"a"),
        piece(2, 4, b"\n"),
        piece(4, 10, "é".as_bytes()),
        piece(10, 22, "🦀".as_bytes()),
        piece(22, 23, b"b"),
    ]];
    assert_eq!(steps(data.as_bytes()), (expected, Ok(())));
    assert_eq!(steps(br#""""#), (Vec::new(), Ok(())));
    let number = Value::parse(b"[1]").expect("valid JSON");
    assert_eq!(number.decoder().err(), Some(TextError::NotString));
}

#[test]
fn a_literal_scalar_across_the_budget_moves_to_the_next_step() {
    // Four bytes of the crab start three bytes before the budget.
    let n = LIMIT - 3;
    let data = format!("\"{}🦀z\"", run(n));
    let expected = vec![
        vec![piece(1, 1 + n, run(n).as_bytes())],
        vec![piece(1 + n, 6 + n, "🦀z".as_bytes())],
    ];
    assert_eq!(steps(data.as_bytes()), (expected, Ok(())));
}

#[test]
fn an_escaped_pair_across_the_budget_stays_whole() {
    // Twelve source bytes start six before the budget and decode to four.
    let n = LIMIT - 6;
    let data = format!("\"{}{}{}z\"", run(n), esc("d83e"), esc("dd80"));
    let expected = vec![
        vec![piece(1, 1 + n, run(n).as_bytes())],
        vec![
            piece(1 + n, 13 + n, "🦀".as_bytes()),
            piece(13 + n, 14 + n, b"z"),
        ],
    ];
    assert_eq!(steps(data.as_bytes()), (expected, Ok(())));
}

#[test]
fn a_long_literal_run_takes_one_budget_per_step() {
    let data = format!("\"{}\"", run(3 * LIMIT + 5));
    let expected = vec![
        vec![piece(1, 1 + LIMIT, run(LIMIT).as_bytes())],
        vec![piece(1 + LIMIT, 1 + 2 * LIMIT, run(LIMIT).as_bytes())],
        vec![piece(1 + 2 * LIMIT, 1 + 3 * LIMIT, run(LIMIT).as_bytes())],
        vec![piece(1 + 3 * LIMIT, 6 + 3 * LIMIT, b"aaaaa")],
    ];
    assert_eq!(steps(data.as_bytes()), (expected, Ok(())));
}

#[test]
fn a_lone_surrogate_fails_after_its_prefix() {
    let data = format!(r#""ab{}x""#, esc("d800"));
    let short = steps(data.as_bytes());
    assert_eq!(
        short,
        (
            vec![vec![piece(1, 3, b"ab")]],
            Err(TextError::UnpairedSurrogate(3))
        )
    );

    // Validation-style eager rejection would fail the first step instead.
    let n = LIMIT + 904;
    let data = format!("\"{}{}\"", run(n), esc("d800"));
    let (pieces, result) = steps(data.as_bytes());
    assert_eq!(result, Err(TextError::UnpairedSurrogate(1 + n)));
    let expected = vec![
        vec![piece(1, 1 + LIMIT, run(LIMIT).as_bytes())],
        vec![piece(1 + LIMIT, 1 + n, run(904).as_bytes())],
    ];
    assert_eq!(pieces, expected);
}

#[test]
fn a_short_remainder_defers_a_malformed_escape_until_its_own_interval() {
    let prefix = run(LIMIT - 1);
    let data = format!(r#"  "{prefix}{}""#, esc("dc00"));
    let mut decoder = Value::parse(data.as_bytes())
        .expect("JSON")
        .decoder()
        .expect("text");
    let mut count = 0;
    assert_eq!(decoder.advance(|_, bytes| count += bytes.len()), Ok(false));
    assert_eq!(count, prefix.len());
    assert_eq!(
        decoder.advance(|_, _| panic!()),
        Err(TextError::UnpairedSurrogate(3 + LIMIT - 1))
    );
}
