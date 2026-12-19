//! Percent-encoding through the public API.

use ferry_rt::{URI_COMPONENT_SAFE, encode_uri_component, percent_encode};

/// The expected text was produced by ECMAScript `encodeURIComponent`.
#[test]
fn uri_component_matches_ecmascript_for_printable_ascii_and_beyond() {
    let mut input: String = (0x20u8..0x7f).map(char::from).collect();
    input.push_str("é😀");
    assert_eq!(
        encode_uri_component(&input),
        "%20!%22%23%24%25%26'()*%2B%2C-.%2F0123456789%3A%3B%3C%3D%3E%3F%40ABCDEFGHIJKLMNOPQRSTUVWXYZ%5B%5C%5D%5E_%60abcdefghijklmnopqrstuvwxyz%7B%7C%7D~%C3%A9%F0%9F%98%80"
    );
    assert_eq!(encode_uri_component("\0\n\u{7f}"), "%00%0A%7F");
    assert_eq!(encode_uri_component(""), "");
}

#[test]
fn the_literal_set_and_space_form_are_the_callers() {
    let encode = |input: &str, safe: &str, plus: bool| {
        let mut out = String::from(">");
        percent_encode(input, safe, plus, &mut out);
        out
    };
    assert_eq!(encode("a b/c?d=é", "", false), ">a%20b%2Fc%3Fd%3D%C3%A9");
    assert_eq!(encode("a b/c?d=é", "/", false), ">a%20b/c%3Fd%3D%C3%A9");
    assert_eq!(encode("a b+c*d", "*-._", true), ">a+b%2Bc*d");
    // A space listed as safe stays literal unless the plus form is requested.
    assert_eq!(encode("a b", " ", false), ">a b");
    assert_eq!(encode("a b", " ", true), ">a+b");
    // Only ASCII members of the set count; non-ASCII text is always escaped.
    assert_eq!(encode("é", "é\u{c3}", false), ">%C3%A9");
    assert_eq!(encode("-_.!~*'()", URI_COMPONENT_SAFE, false), ">-_.!~*'()");
}
