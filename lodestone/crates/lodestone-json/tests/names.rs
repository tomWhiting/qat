//! Cancellable equality must agree with the interior API even at a split
//! scalar, surrogate escape or backslash. Compare in both directions.
use lodestone_json::{Cancelled, Value, same_name};

fn check(a: &str, b: &str, expected: bool) {
    for (left, right) in [(a, b), (b, a)] {
        assert_eq!(same_name(left, right), expected);
        let lhs = format!("\"{left}\"");
        let rhs = format!("\"{right}\"");
        let x = Value::parse(lhs.as_bytes()).expect("valid fixture");
        let y = Value::parse(rhs.as_bytes()).expect("valid fixture");
        let mut asks = 0;
        assert_eq!(
            x.same_name_with(y, || {
                asks += 1;
                false
            }),
            Ok(expected)
        );
        assert!(asks >= 1);
        for stop in 1..=asks {
            let mut at = 0;
            assert_eq!(
                x.same_name_with(y, || {
                    at += 1;
                    at == stop
                }),
                Err(Cancelled)
            );
            assert_eq!(at, stop);
        }
    }
}

#[test]
fn token_equality() {
    for (a, b, expected) in [
        ("", "", true),
        ("", "k", false),
        ("a", "A", false),
        ("é", r"\u00E9", true),
        ("é", r"e\u0301", false),
        (r"\n", r"\u000a", true),
        (r"\\", r"\u005C", true),
        (r"\ud800", r"\uD800", true),
        (r"\ud800", r"\ud801", false),
        (r"\ud800", "�", false),
        ("🐈", r"\ud83d\udc08", true),
        (r"\u0000x", r"\u0000", false),
        (r"\ud83d", "🐈", false),
    ] {
        check(a, b, expected);
    }
    // Removing the delimiters of a non-string can produce the very same
    // interior as a string token. Reject the wrong kind on either side.
    for (raw, quoted) in [("[]", r#""""#), ("null", r#""ul""#), ("123", r#""2""#)] {
        let x = Value::parse(raw.as_bytes()).expect("non-string");
        let y = Value::parse(quoted.as_bytes()).expect("string");
        assert_eq!(x.same_name_with(y, || false), Ok(false));
        assert_eq!(y.same_name_with(x, || false), Ok(false));
    }
    for raw in ["null", "true", "{}", "[1]", "-22"] {
        let x = Value::parse(raw.as_bytes()).expect("valid fixture");
        let y = Value::parse(br#""abc""#).expect("valid fixture");
        for (a, b) in [(x, x), (x, y), (y, x)] {
            assert_eq!(a.same_name_with(b, || false), Ok(false));
            assert_eq!(a.same_name_with(b, || true), Err(Cancelled));
        }
    }
}

#[test]
fn long_equal_and_unequal_names() {
    for cut in [0, 1, 2, 3, 4, 5, 6] {
        let head = "a".repeat(4096 - cut);
        check(
            &format!("{head}🐈é"),
            &format!(r"{head}\uD83D\uDC08\u00e9"),
            true,
        );
        check(
            &format!("{head}🐈é"),
            &format!(r"{head}\uD83D\uDC08\u00e8"),
            false,
        );
    }
    let data = format!("\"{}\"", r"\u0061".repeat(9000));
    let value = Value::parse(data.as_bytes()).expect("valid fixture");
    let mut checks = 0;
    assert_eq!(
        value.same_name_with(value, || {
            checks += 1;
            false
        }),
        Ok(true)
    );
    assert!(checks >= data.len() / lodestone_json::CHECKPOINT_BYTES);
}
