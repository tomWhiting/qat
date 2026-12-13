//! R44. Cancellation inside long scans of one validated value.
//!
//! Contract: at most [`GRANT`] bytes are examined between internal scan
//! checkpoints, plus boundary checks. A run that must examine `v` variable
//! bytes therefore makes at least `v / GRANT` checks. Totals above that floor
//! stay free. A check that observes a request ends the run without another
//! output or callback. Counts cannot show where a check falls inside a scan,
//! so tiny grants and progress per grant belong with the JSON traversal tests.
use lodestone_jq::{Error, Limits, Output, Query};
use lodestone_json::Value;
use std::ops::Range;

const GRANT: usize = 4096;
const LONG: usize = 16 * GRANT;

type Seen = (Option<Range<u64>>, Vec<u8>);

struct Case {
    query: &'static str,
    data: Vec<u8>,
    /// Bytes any correct traversal must examine, excluding fixed structure.
    variable: usize,
    outputs: Vec<Seen>,
    /// One unit per instruction plus the size of each container opened.
    charge: usize,
}

fn seen(output: Output<'_>) -> Seen {
    match output {
        Output::Source(value) => (Some(value.span()), value.raw().to_vec()),
        Output::Null => (None, b"null".to_vec()),
    }
}

fn source(data: &[u8], raw: &[u8]) -> Seen {
    let at = data
        .windows(raw.len())
        .rposition(|w| w == raw)
        .expect("fixture output") as u64;
    (Some(at..at + raw.len() as u64), raw.to_vec())
}

fn check(case: &Case) {
    let query = Query::compile(case.query).expect("fixture query");
    let value = Value::parse(&case.data).expect("fixture record");
    let limits = Limits::default();

    // Never cancelling must keep the outputs, spans and logical charge.
    let mut run = query.run(value, limits);
    let mut checks = 0;
    let mut outputs = Vec::new();
    while let Some(output) = run
        .pull(|| {
            checks += 1;
            false
        })
        .expect("complete run")
    {
        outputs.push(seen(output));
    }
    assert_eq!(outputs, case.outputs, "{}: outputs", case.query);
    let left = run.remaining_work();
    assert_eq!(limits.work - left, case.charge, "{}: charge", case.query);

    // A request first seen at check k must end that pull, so a value is
    // published only before the final check of its pull observes it.
    for k in 1..=checks {
        let mut run = query.run(value, limits);
        let mut calls = 0;
        let mut prefix = Vec::new();
        let error = loop {
            match run.pull(|| {
                calls += 1;
                calls >= k
            }) {
                Ok(Some(output)) => {
                    assert!(calls < k, "{}: published after check {k}", case.query);
                    prefix.push(seen(output));
                }
                Ok(None) => panic!("{}: finished before check {k}", case.query),
                Err(error) => break error,
            }
        };
        assert_eq!(error, Error::Cancelled, "{}: check {k}", case.query);
        assert!(error.is_incomplete());
        assert_eq!(calls, k, "{}: callback after check {k}", case.query);
        assert_eq!(prefix, case.outputs[..prefix.len()], "{}", case.query);
        assert!(run.remaining_work() >= left, "{}: overcharged", case.query);
        let later = run.pull(|| panic!("{}: polled after cancellation", case.query));
        assert!(matches!(later, Ok(None)), "{}: not terminal", case.query);
    }

    // Last, so a failure still shows that everything above holds.
    let floor = case.variable / GRANT;
    assert!(
        checks >= floor,
        "{}: {checks} checks for {} variable bytes, need at least {floor}",
        case.query,
        case.variable
    );
}

#[test]
fn single_long_string() {
    let text = "a".repeat(LONG);
    let data = format!(r#"["{text}"]"#).into_bytes();
    check(&Case {
        query: ".[]",
        outputs: vec![source(&data, format!(r#""{text}""#).as_bytes())],
        variable: LONG,
        charge: 1 + data.len(),
        data,
    });
}

#[test]
fn trailing_whitespace_after_a_short_member() {
    // A lazy traversal may publish 0 first, but must still pass the padding.
    let data = format!("[0{}]", " ".repeat(LONG)).into_bytes();
    check(&Case {
        query: ".[]",
        outputs: vec![(Some(1..2), b"0".to_vec())],
        variable: LONG,
        charge: 1 + data.len(),
        data,
    });
}

#[test]
fn skipped_long_key_and_value() {
    let data = format!(r#"{{"{}":"{}","b":1}}"#, "k".repeat(LONG), "v".repeat(LONG)).into_bytes();
    let one = data.len() as u64 - 2;
    check(&Case {
        query: ".b",
        outputs: vec![(Some(one..one + 1), b"1".to_vec())],
        variable: 2 * LONG,
        charge: 1 + data.len(),
        data,
    });
}

#[test]
fn rejected_equality_on_an_escaped_string() {
    let data = format!(r#"{{"k":"\n{}"}}"#, "a".repeat(LONG)).into_bytes();
    check(&Case {
        query: r#"select(.k == "x")"#,
        outputs: Vec::new(),
        variable: LONG,
        charge: 1 + data.len(),
        data,
    });
}

#[test]
fn nested_rejection_before_a_match() {
    // Checkpoints fall inside escapes and quoted structural bytes. The
    // 13-byte unit is a, b, an escaped quote, `]},` and a UTF-16 escape.
    let unit = [r#"ab\"]},\"#, "u0061"].concat();
    assert_eq!(unit.len(), 13);
    let filler = unit.repeat(LONG / unit.len() + 1);
    let rejected = format!(r#"{{"k":"\n{filler}"}}"#);
    let accepted = r#"{"k":"x"}"#;
    let inner = format!("[{rejected},{accepted}]");
    let data = format!("[{inner}]").into_bytes();
    let parts = [data.len(), inner.len(), rejected.len(), accepted.len()];
    check(&Case {
        query: r#".[][] | select(.k == "x")"#,
        outputs: vec![source(&data, accepted.as_bytes())],
        variable: filler.len(),
        charge: 4 + parts.iter().sum::<usize>(),
        data,
    });
}

#[test]
fn a_request_after_entry_can_still_prevent_publication() {
    // Identity has no scan or child boundary between entry and publication.
    let query = Query::compile(".").expect("identity");
    let input = Value::parse(b"7").expect("number");
    let mut run = query.run(input, Limits::default());
    let mut entered = false;
    let result = run.pull(|| std::mem::replace(&mut entered, true));
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(run.next().is_none());
}
