//! Edge cases found by mutation testing of the compiler and the exact
//! decimal comparison. Each test pins public behaviour that a surviving
//! variant changed.
use lodestone_jq::{CompileError, Limits, Output, Query};
use lodestone_json::Value;

fn parse(data: &[u8]) -> Value<'_> {
    Value::parse(data).expect("valid JSON")
}

fn first<'a>(query: &str, data: &'a [u8]) -> Option<&'a [u8]> {
    Query::compile(query)
        .expect(query)
        .run(parse(data), Limits::default())
        .next()
        .map(|r| r.expect(query))
        .and_then(|o| match o {
            Output::Source(v) => Some(v.raw()),
            Output::Null => None,
        })
}

/// An identifier starts with a letter or underscore. Digits may follow,
/// never lead. Underscores may appear anywhere.
#[test]
fn identifier_letters_underscores_and_later_digits() {
    let data = br#"{"a_b":1,"_x":2,"a1b2":3,"_1":4,"x9":5,"__":6,"k_1":"v"}"#;
    for (query, expected) in [
        (".a_b", b"1".as_slice()),
        ("._x", b"2"),
        (".a1b2", b"3"),
        ("._1", b"4"),
        (".x9", b"5"),
        (".__", b"6"),
    ] {
        assert_eq!(first(query, data), Some(expected), "{query}");
    }
    assert_eq!(
        first(r#"select(.k_1 == "v") | .x9"#, data),
        Some(b"5".as_slice())
    );
    assert_eq!(first(r#"select(.k_1 != "v") | .x9"#, data), None);
    for (text, at) in [(".1", 1), (".1a", 1), (".9_", 1), ("select(.1 == 1)", 8)] {
        assert_eq!(
            Query::compile(text).err(),
            Some(CompileError::Syntax(at)),
            "{text}"
        );
    }
}

/// Cancellation checks fall at least once per 4,096 examined bytes and no
/// more often than a small multiple of that pace.
#[test]
fn number_comparison_checks_at_a_bounded_pace() {
    for digits in [40_000, 100_000] {
        let data = format!(r#"{{"v":1{}}}"#, "0".repeat(digits));
        let text = format!("select(.v == 1e{digits})");
        let query = Query::compile(&text).expect("query");
        let mut checks = 0;
        let kept = query.run(parse(data.as_bytes()), Limits::default()).count();
        assert_eq!(kept, 1);
        let mut run = query.run(parse(data.as_bytes()), Limits::default());
        let output = run.pull(|| {
            checks += 1;
            false
        });
        assert!(matches!(output, Ok(Some(_))));
        let paced = digits / 4096;
        assert!(
            (2 * paced..=4 * paced + 16).contains(&checks),
            "{checks} checks for {digits} digits"
        );
    }
}

fn kept(query: &str, data: &[u8]) -> bool {
    first(query, data).is_some()
}

/// Exponents of different lengths compare every digit of the longer one,
/// whichever side is longer and whether or not the other has an exponent.
#[test]
fn exponents_of_different_lengths() {
    for (field, literal, equal) in [
        ("1e10", "1", false),
        ("1", "1e10", false),
        ("1e-10", "1", false),
        ("1", "1e-10", false),
        ("1e12", "1e2", false),
        ("1e2", "1e12", false),
        ("1e10", "10000000000", true),
        ("10000000000", "1e10", true),
        ("1e012", "1e12", true),
    ] {
        let data = format!(r#"{{"v":{field}}}"#);
        assert_eq!(
            kept(&format!("select(.v == {literal})"), data.as_bytes()),
            equal,
            "{field} == {literal}"
        );
        assert_eq!(
            kept(&format!("select(.v != {literal})"), data.as_bytes()),
            !equal,
            "{field} != {literal}"
        );
    }
}

/// A text constant costs nothing extra, even when the field is missing or
/// not a string.
#[test]
fn text_constant_against_missing_field_charges_nothing() {
    let data = br#"{"v":1e2,"k":7}"#;
    for text in [
        r#"select(.w != "x") | .k"#,
        r#"select(.w == "abcdef") | .k"#,
        r#"select(.v != "x") | .k"#,
    ] {
        let query = Query::compile(text).expect("query");
        let kept = text.contains("!=");
        let work = 1 + data.len() + if kept { 1 + data.len() } else { 0 };
        let limits = Limits {
            work,
            ..Limits::default()
        };
        let mut run = query.run(parse(data), limits);
        assert_eq!(run.next().is_some(), kept, "{text}");
        assert!(run.next().is_none(), "{text}");
        assert_eq!(run.remaining_work(), 0, "{text}");
    }
}

/// A field that is not a number is never read as one: a number constant
/// costs the same cancellation checks as `null` against a long string.
#[test]
fn non_number_field_is_not_scanned_as_a_number() {
    let data = format!(r#"{{"v":"{}"}}"#, "e".repeat(40_000));
    let checks = |text: &str| {
        let query = Query::compile(text).expect("query");
        let mut run = query.run(parse(data.as_bytes()), Limits::default());
        let mut checks = 0;
        assert!(
            matches!(
                run.pull(|| {
                    checks += 1;
                    false
                }),
                Ok(None)
            ),
            "{text}"
        );
        checks
    };
    assert_eq!(checks("select(.v == 1)"), checks("select(.v == null)"));
    assert_eq!(checks("select(.v == 0)"), checks("select(.v == null)"));
}
