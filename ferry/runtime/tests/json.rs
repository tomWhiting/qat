//! JSON value, parser and writer through the public API.

use ferry_rt::{Json, MAX_DEPTH, Number};

fn parse(text: &str) -> Json {
    Json::parse(text.as_bytes()).unwrap_or_else(|error| panic!("{text:?}: {error}"))
}

fn rejects(bytes: &[u8], offset: usize, message: &str) {
    let error = Json::parse(bytes).expect_err("input must be rejected");
    assert_eq!(
        (error.offset, error.message),
        (offset, message),
        "{:?}",
        String::from_utf8_lossy(bytes)
    );
}

/// Expected texts were produced by ECMAScript `String(number)`.
#[test]
fn doubles_format_as_ecmascript_does() {
    let cases: &[(f64, &str)] = &[
        (1e21, "1e+21"),
        (1e-7, "1e-7"),
        (0.000001, "0.000001"),
        (123456789012345680000.0, "123456789012345680000"),
        (-0.0, "0"),
        (0.0, "0"),
        (5e-324, "5e-324"),
        (1.5, "1.5"),
        (-1.5, "-1.5"),
        (100.0, "100"),
        (1e20, "100000000000000000000"),
        (123456.789, "123456.789"),
        (0.1, "0.1"),
        (1.234e-7, "1.234e-7"),
        (f64::MAX, "1.7976931348623157e+308"),
        (9007199254740992.0, "9007199254740992"),
        (9007199254740994.0, "9007199254740994"),
        (0.1 + 0.2, "0.30000000000000004"),
        (1e22, "1e+22"),
        (-1e-10, "-1e-10"),
        (123e-20, "1.23e-18"),
        (4.35, "4.35"),
        (1e5, "100000"),
        (999999999999999900000.0, "999999999999999900000"),
        (1.2e21, "1.2e+21"),
        (25.0, "25"),
        (-2.5e-8, "-2.5e-8"),
        (0.00001234, "0.00001234"),
    ];
    for (value, text) in cases {
        let number = Number::from_f64(*value).expect("finite");
        assert_eq!(number.as_str(), *text, "{value:e}");
        assert_eq!(Number::parse(text), Some(number), "{text} is valid JSON");
    }
    assert_eq!(Number::from_f64(f64::NAN), None);
    assert_eq!(Number::from_f64(f64::INFINITY), None);
    assert_eq!(Number::from_f64(f64::NEG_INFINITY), None);
}

#[test]
fn number_grammar_is_rfc_8259_only() {
    for text in [
        "0", "-0", "10", "1.5", "1e5", "1E+5", "0.1e-2", "-12.50E0", "1E400",
    ] {
        assert!(Number::parse(text).is_some(), "{text}");
    }
    for text in [
        "", "-", "+1", "01", "1.", ".5", "1e", "1e+", "0x10", "1 ", " 1", "NaN", "Infinity",
        "1.e3", "--1", "1_000",
    ] {
        assert!(Number::parse(text).is_none(), "{text:?}");
    }
}

#[test]
fn integers_are_read_from_the_text_without_rounding() {
    let i = |text: &str| Number::parse(text).expect(text).as_i64();
    let u = |text: &str| Number::parse(text).expect(text).as_u64();
    assert_eq!(i("0"), Some(0));
    assert_eq!(i("-0"), Some(0));
    assert_eq!(i("1.0"), Some(1));
    assert_eq!(i("1e3"), Some(1000));
    assert_eq!(i("12.50e1"), Some(125));
    assert_eq!(i("1200e-2"), Some(12));
    assert_eq!(i("0.0e999999999999999999999"), Some(0));
    assert_eq!(i("1.5"), None);
    assert_eq!(i("125e-2"), None);
    assert_eq!(i("1e-1"), None);
    assert_eq!(i("9223372036854775807"), Some(i64::MAX));
    assert_eq!(i("9223372036854775808"), None);
    assert_eq!(i("-9223372036854775808"), Some(i64::MIN));
    assert_eq!(i("-9223372036854775809"), None);
    // One past 2^53 is exact here although no double holds it.
    assert_eq!(i("9007199254740993"), Some(9007199254740993));
    assert_eq!(i("1e19"), None);
    assert_eq!(i("1e400"), None);
    assert_eq!(i("1e999999999999999999999"), None);
    assert_eq!(i("1e-999999999999999999999"), None);
    assert_eq!(u("18446744073709551615"), Some(u64::MAX));
    assert_eq!(u("18446744073709551616"), None);
    assert_eq!(u("1e19"), Some(10_000_000_000_000_000_000));
    assert_eq!(u("-1"), None);
    assert_eq!(u("-0.0"), Some(0));
    assert_eq!(Number::from_i64(i64::MIN).as_str(), "-9223372036854775808");
    assert_eq!(Number::from_u64(u64::MAX).as_str(), "18446744073709551615");
    assert_eq!(Number::parse("0.1e-2").map(|n| n.as_f64()), Some(0.001));
    assert_eq!(
        Number::parse("1E400").map(|n| n.as_f64()),
        Some(f64::INFINITY)
    );
}

#[test]
fn number_text_survives_a_round_trip_verbatim() {
    let text = r#"[1E400,-0,0.1e-2,123456789012345678901234567890,1.0,-1.50E+2,9007199254740993]"#;
    assert_eq!(parse(text).to_text(), text);
}

#[test]
fn writer_escapes_exactly_what_json_stringify_escapes() {
    let value = Json::String("a\"b\\c\u{8}\t\n\u{c}\r\0\u{1f}\u{7f}\u{2028}é😀/".to_owned());
    let expected = "\"a\\\"b\\\\c\\b\\t\\n\\f\\r\\u0000\\u001f\u{7f}\u{2028}é😀/\"";
    assert_eq!(value.to_text(), expected);
    assert_eq!(parse(expected), value);
    let all_controls: String = (0u8..0x20).map(char::from).collect();
    let written = Json::String(all_controls.clone()).to_text();
    assert_eq!(
        written,
        "\"\\u0000\\u0001\\u0002\\u0003\\u0004\\u0005\\u0006\\u0007\\b\\t\\n\\u000b\\f\\r\\u000e\\u000f\\u0010\\u0011\\u0012\\u0013\\u0014\\u0015\\u0016\\u0017\\u0018\\u0019\\u001a\\u001b\\u001c\\u001d\\u001e\\u001f\""
    );
    assert_eq!(parse(&written), Json::String(all_controls));
}

#[test]
fn parser_decodes_escapes_and_surrogate_pairs() {
    assert_eq!(
        parse(r#""\"\\\/\b\f\n\r\t\u00e9\u00E9\ud83d\ude00""#),
        Json::String("\"\\/\u{8}\u{c}\n\r\té\u{e9}😀".to_owned())
    );
}

#[test]
fn compact_output_matches_and_whitespace_is_dropped() {
    let value = parse(" { \"a\" : [ 1 , true , false , null , { } , [ ] ] ,\r\n\t\"b\" : \"x\" } ");
    assert_eq!(
        value.to_text(),
        r#"{"a":[1,true,false,null,{},[]],"b":"x"}"#
    );
    assert_eq!(value.to_bytes(), value.to_text().into_bytes());
    let mut out = b"prefix".to_vec();
    value.get("b").expect("b").write(&mut out);
    assert_eq!(out, b"prefix\"x\"");
}

#[test]
fn duplicate_keys_and_member_order_are_kept() {
    let text = r#"{"b":1,"a":2,"b":3}"#;
    let value = parse(text);
    assert_eq!(value.as_object().map(<[_]>::len), Some(3));
    assert_eq!(value.get("b"), Some(&Json::Number(Number::from_i64(1))));
    assert_eq!(value.get("c"), None);
    assert_eq!(value.to_text(), text);
}

#[test]
fn accessors_report_kind() {
    let value = parse(r#"[null,true,1,"s",[],{}]"#);
    let items = value.as_array().expect("array");
    let kinds: Vec<&str> = items.iter().map(Json::kind).collect();
    assert_eq!(
        kinds,
        ["null", "boolean", "number", "string", "array", "object"]
    );
    assert_eq!(value.kind(), "array");
    assert!(items[0].is_null() && !items[1].is_null());
    assert_eq!(items[1].as_bool(), Some(true));
    assert_eq!(items[3].as_str(), Some("s"));
    assert_eq!(items[2].as_str(), None);
    assert_eq!(items[3].as_bool(), None);
    assert_eq!(items[5].as_array(), None);
    assert_eq!(items[4].as_object(), None);
    assert_eq!(items[4].get("a"), None);
}

#[test]
fn depth_limit_holds_exactly() {
    for (open, close) in [("[", "]"), ("{\"a\":", "}")] {
        let nest = |depth: usize| {
            let mut text = open.repeat(depth);
            text.push_str(if open == "[" { "" } else { "0" });
            text.push_str(&close.repeat(depth));
            text
        };
        let deepest = nest(MAX_DEPTH);
        assert_eq!(parse(&deepest).to_text(), deepest);
        let error = Json::parse(nest(MAX_DEPTH + 1).as_bytes()).expect_err("one past the limit");
        assert_eq!(error.message, "nesting too deep");
        assert_eq!(error.offset, open.len() * MAX_DEPTH);
    }
    // Unclosed input far past the limit fails at the limit, not by exhausting the stack.
    let error = Json::parse("[".repeat(1_000_000).as_bytes()).expect_err("too deep");
    assert_eq!(
        (error.offset, error.message),
        (MAX_DEPTH, "nesting too deep")
    );
}

#[test]
fn invalid_inputs_are_rejected_with_an_offset() {
    rejects(b"", 0, "unexpected end of input");
    rejects(b"   ", 3, "unexpected end of input");
    rejects(b"[1,]", 3, "expected a value");
    rejects(b"{\"a\":1,}", 7, "expected a member name");
    rejects(b"[1 2]", 3, "expected ',' or ']'");
    rejects(b"{\"a\" 1}", 5, "expected ':'");
    rejects(b"{\"a\":1 \"b\":2}", 7, "expected ',' or '}'");
    rejects(b"{a:1}", 1, "expected a member name");
    rejects(b"01", 1, "unexpected data after the value");
    rejects(b"-", 0, "invalid number");
    rejects(b"1.", 0, "invalid number");
    rejects(b"[1e]", 1, "invalid number");
    rejects(b"+1", 0, "expected a value");
    rejects(b"\"a\nb\"", 2, "control character in string");
    rejects(b"\"a\x1fb\"", 2, "control character in string");
    rejects(b"\"abc", 4, "unterminated string");
    rejects(b"\"abc\\", 5, "unterminated string");
    rejects(b"\"\\u12", 5, "invalid unicode escape");
    rejects(b"\"\\u12G4\"", 5, "invalid unicode escape");
    rejects(b"\"\\x41\"", 2, "invalid escape");
    rejects(b"\"\xff\"", 1, "invalid UTF-8");
    rejects(b"[\"ok\", \"\xc3\"]", 8, "invalid UTF-8");
    rejects(b"\"\\ud83d\"", 3, "unpaired surrogate escape");
    rejects(b"\"\\ud83dx\"", 3, "unpaired surrogate escape");
    rejects(b"\"\\ud83d\\u0041\"", 3, "unpaired surrogate escape");
    rejects(b"\"\\ude00\"", 3, "unpaired surrogate escape");
    rejects(b"{} x", 3, "unexpected data after the value");
    rejects(b"null null", 5, "unexpected data after the value");
    rejects(b"nul", 0, "expected a value");
    rejects(b"True", 0, "expected a value");
    rejects(b"[", 1, "unexpected end of input");
    rejects(b"[1", 2, "unexpected end of input");
    rejects(b"{", 1, "unexpected end of input");
    rejects(b"{\"a\"", 4, "unexpected end of input");
    rejects(b"{\"a\":", 5, "unexpected end of input");
    rejects(b"{\"a\":1", 6, "unexpected end of input");
    rejects(b"\xef\xbb\xbf1", 0, "expected a value");
    let error = Json::parse(b"[1,]").expect_err("rejected");
    assert_eq!(
        error.to_string(),
        "invalid JSON at byte 3: expected a value"
    );
}
