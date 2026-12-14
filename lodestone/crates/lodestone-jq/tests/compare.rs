//! `select` with `==` or `!=` against numbers, null, Booleans and text.
//! Numbers compare as exact decimals, as jq 1.7.1 compares literals: no
//! binary floating point, every significant digit and exponents of any
//! length.
use lodestone_jq::{CompileError, Error, Limits, Output, Query};
use lodestone_json::Value;

fn parse(data: &[u8]) -> Value<'_> {
    Value::parse(data).expect("valid JSON")
}

/// Whether `{"v":DATA}` passes `select(.v OP LITERAL)`.
fn keeps(data: &str, op: &str, literal: &str) -> bool {
    let record = format!(r#"{{"v":{data}}}"#);
    let text = format!("select(.v {op} {literal})");
    let query = Query::compile(&text).expect(&text);
    let outputs: Vec<_> = query
        .run(parse(record.as_bytes()), Limits::default())
        .collect::<Result<_, _>>()
        .expect(&text);
    outputs.len() == 1
}

/// Observed with jq 1.7.1, which keeps literal precision.
const JQ: &[(&str, &str, bool)] = &[
    ("1.0", "1", true),
    ("1e2", "100", true),
    ("1E+2", "100", true),
    ("1e-0", "1", true),
    ("-0", "0", true),
    ("-0.0e9", "0", true),
    ("0.1", "0.10", true),
    ("-1.5", "-15e-1", true),
    ("123e5", "12300000", true),
    ("12.30e-1", "1.23", true),
    ("0.00123e3", "1.23", true),
    ("100000000000000000001", "100000000000000000000", false),
    ("1.000000000000000000001", "1", false),
    ("9007199254740993", "9007199254740992", false),
    ("1e400", "1e401", false),
    ("1e-400", "0", false),
    ("-5", "5", false),
    ("1", "10", false),
    ("12", "21", false),
    (r#""1""#, "1", false),
    ("null", "0", false),
];

/// Exact decimal controls whose exponents carry across many digits.
const CARRY: &[(&str, &str, bool)] = &[
    ("0e99999999999999999999", "0", true),
    ("1e1000000000000000000", "10e999999999999999999", true),
    ("1e2000000000000000001", "100e1999999999999999999", true),
    ("10e999999999999999999", "1e1000000000000000000", true),
    ("1e-1000000000000000000", "0.1e-999999999999999999", true),
    ("1e-999999999999999999", "10e-1000000000000000000", true),
    ("100e-2000000000000000001", "1e-1999999999999999999", true),
    ("1e00000000000000000000000000001", "10", true),
    ("1e1000000000000000000", "1e999999999999999999", false),
    ("1e1000000000000000000", "1e-1000000000000000000", false),
    ("1e99999999999999999999", "1e100000000000000000000", false),
    ("2e1000000000000000000", "20e999999999999999999", true),
    ("2e1000000000000000000", "21e999999999999999999", false),
    ("1e18446744073709551616", "10e18446744073709551615", true),
    ("1e18446744073709551616", "1e18446744073709551615", false),
];

#[test]
fn numbers_compare_exactly() {
    for &(data, literal, equal) in JQ.iter().chain(CARRY) {
        assert_eq!(keeps(data, "==", literal), equal, "{data} == {literal}");
        assert_eq!(keeps(data, "!=", literal), !equal, "{data} != {literal}");
        // Equality is symmetric whenever both sides are numbers.
        if !data.starts_with(['"', 'n']) {
            assert_eq!(keeps(literal, "==", data), equal, "{literal} == {data}");
        }
    }
}

#[test]
fn null_booleans_and_text() {
    for (data, op, literal, expected) in [
        ("null", "==", "null", true),
        ("false", "==", "false", true),
        ("true", "==", "true", true),
        ("0", "==", "false", false),
        (r#""null""#, "==", "null", false),
        ("false", "==", "null", false),
        ("true", "!=", "false", true),
        (r#""a""#, "!=", r#""a""#, false),
        (r#""a""#, "!=", r#""b""#, true),
        (r#""a""#, "==", r#""a""#, true),
        ("1", "==", r#""1""#, false),
    ] {
        assert_eq!(keeps(data, op, literal), expected, "{data} {op} {literal}");
    }
    // A missing field is a null, so it equals null and differs from text.
    for (text, expected) in [
        ("select(.w == null)", true),
        ("select(.w != null)", false),
        (r#"select(.w != "x")"#, true),
        ("select(.w == 0)", false),
        ("select(.w != 0)", true),
    ] {
        let query = Query::compile(text).expect(text);
        let n = query.run(parse(br#"{"v":1}"#), Limits::default()).count();
        assert_eq!(n == 1, expected, "{text}");
    }
}

#[test]
fn wrong_kind_errors_are_unchanged() {
    for text in [
        "select(.v == 1)",
        "select(.v != null)",
        r#"select(.v != "a")"#,
    ] {
        let query = Query::compile(text).expect(text);
        let mut run = query.run(parse(b"[3]"), Limits::default());
        assert_eq!(
            run.next().expect("error").expect_err("type"),
            Error::Type {
                query: 0,
                input: Some(0)
            },
            "{text}"
        );
    }
}

#[test]
fn malformed_literals_reject_the_whole_query() {
    for (text, at) in [
        ("select(.v == 01)", 14),
        ("select(.v == 1.)", 15),
        ("select(.v == -)", 14),
        ("select(.v == 1e)", 15),
        ("select(.v == +1)", 13),
        ("select(.v == nul)", 13),
        ("select(.v == nullx)", 13),
        ("select(.v == True)", 13),
        ("select(.v == [1])", 13),
        ("select(.v = 1)", 10),
        ("select(.v <= 1)", 10),
        ("select(.v == 1 2)", 15),
        ("select(.v !== 1)", 12),
    ] {
        assert_eq!(
            Query::compile(text).err(),
            Some(CompileError::Syntax(at)),
            "{text}"
        );
    }
}

/// The field lookup as for any selection, plus the number literal's own
/// length. Text and keywords add nothing.
#[test]
fn work_is_bounded_by_the_record_and_the_literal() {
    let data = br#"{"v":1e2,"k":7}"#;
    for (text, literal) in [
        ("select(.v == 100) | .k", 3),
        ("select(.v != 5e1) | .k", 3),
        ("select(.v != null) | .k", 0),
        (r#"select(.v != "x") | .k"#, 0),
    ] {
        let query = Query::compile(text).expect(text);
        let work = 1 + data.len() + literal + 1 + data.len();
        let exact = Limits {
            work,
            ..Limits::default()
        };
        let mut run = query.run(parse(data), exact);
        assert_eq!(run.next().expect(text).expect(text).raw(), b"7", "{text}");
        assert_eq!(run.remaining_work(), 0, "{text}");
        let mut run = query.run(
            parse(data),
            Limits {
                work: work - 1,
                ..exact
            },
        );
        assert_eq!(
            run.next().expect("cap").expect_err("work"),
            Error::Work,
            "{text}"
        );
    }
}

/// A long spelling is examined in bounded intervals. Every significant
/// digit counts, including the last.
#[test]
fn long_spellings_are_exact_and_cancellable() {
    let zeros = "0".repeat(100_000);
    let equal = format!(r#"{{"v":1{zeros}}}"#);
    let differs = format!(r#"{{"v":1{}1}}"#, &zeros[1..]);
    let late = format!(r#"{{"v":1.{zeros}1}}"#);
    let query = Query::compile("select(.v == 1e100000)").expect("query");
    let kept = |data: &str| query.run(parse(data.as_bytes()), Limits::default()).count();
    assert_eq!(kept(&equal), 1);
    assert_eq!(kept(&differs), 0);
    let one = Query::compile("select(.v == 1)").expect("query");
    assert_eq!(
        one.run(parse(late.as_bytes()), Limits::default()).count(),
        0
    );
    let input = parse(equal.as_bytes());
    let mut total = 0;
    let mut run = query.run(input, Limits::default());
    assert!(
        run.pull(|| {
            total += 1;
            false
        })
        .expect("ok")
        .is_some()
    );
    // About three 100,001-byte passes, checked once per 4,096 bytes. The
    // upper bound also keeps the quadratic loop below short.
    assert!((40..=200).contains(&total), "{total} checks");
    for stop in 1..total {
        let mut checks = 0;
        let mut run = query.run(input, Limits::default());
        let pulled = run.pull(|| {
            checks += 1;
            checks == stop
        });
        assert!(
            matches!(pulled, Err(Error::Cancelled)),
            "stop {stop} of {total}"
        );
        assert!(run.next().is_none());
    }
}

#[test]
fn membership_matches_full_listing() {
    for text in [
        ".[] | select(.n == 1) | .c",
        ".[] | select(.n != 1) | .c",
        ".[] | select(.n == null) | .c",
    ] {
        let query = Query::compile(text).expect(text);
        for data in [
            br#"[{"n":1.0,"c":false},{"n":10e-1,"c":2}]"#.as_slice(),
            br#"[{"n":2,"c":3},{"c":4}]"#,
            br#"[{"n":null,"c":0}]"#,
            b"[]",
        ] {
            let listed = query
                .run(parse(data), Limits::default())
                .map(|r| r.map(Output::raw))
                .collect::<Result<Vec<_>, _>>()
                .expect("list");
            assert_eq!(
                query.any_truthy(parse(data), Limits::default(), || false),
                Ok(listed.iter().any(|v| !matches!(*v, b"null" | b"false"))),
                "{text} on {data:?}"
            );
        }
    }
}
