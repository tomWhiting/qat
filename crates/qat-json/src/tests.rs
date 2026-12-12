use super::*;

fn parse(input: &[u8], cut: usize) -> Result<Vec<Event>, Error> {
    let mut scanner = Scanner::new();
    let mut out = Vec::new();
    scanner.feed(&input[..cut], |e| out.push(e))?;
    scanner.feed(&input[cut..], |e| out.push(e))?;
    scanner.finish(|e| out.push(e))?;
    Ok(out)
}

#[test]
fn every_split() {
    let raw = r#" {"x": [1,{"é":"\\\"\uD800🧪"}], "x":-0.0001E+99, "z":null} "#;
    let mut start = 0;
    let mut expected = Vec::new();
    for (name, value) in [
        (r#""x""#, r#"[1,{"é":"\\\"\uD800🧪"}]"#),
        (r#""x""#, "-0.0001E+99"),
        (r#""z""#, "null"),
    ] {
        let key = start + raw[start..].find(name).expect("key");
        let offset = key + raw[key..].find(value).expect("value");
        start = offset + value.len();
        expected.push(Event::Member {
            key: key as u64..(key + name.len()) as u64,
            value: offset as u64..start as u64,
        });
    }
    for cut in 0..=raw.len() {
        assert_eq!(parse(raw.as_bytes(), cut).expect("object"), expected);
    }
    for scalar in [
        "-0",
        "1.2e-3",
        "true",
        "false",
        "null",
        "[[],{},2,3]",
        "\"\\b\\f\\n\\t\\r\\/\"",
    ] {
        for cut in 0..=scalar.len() {
            assert_eq!(
                parse(scalar.as_bytes(), cut),
                Ok(vec![Event::Other(0..scalar.len() as u64)])
            );
        }
    }
    assert_eq!(parse(b"{}", 1), Ok(vec![]));
}
#[test]
fn invalid() {
    for raw in [
        &b""[..],
        b" ",
        b"[1,]",
        b"{\"a\":1,}",
        b"{\"a\"}",
        b"[}",
        b"{]",
        b"[1 2]",
        b"01",
        b"0x",
        b"1.",
        b"1e",
        b"1e+",
        b"+1",
        b"--1",
        b"t",
        b"nul",
        b"falsE",
        b"[] true",
        b"\"\\x\"",
        b"\"\\u00x0\"",
        b"\"a\t\"",
        b"\"\x00\"",
        b"\"\xc0\x80\"",
        b"\"\x80\"",
        b"\"\xed\xa0\x80\"",
        b"\"\xf4\x90\x80\x80\"",
        b"\"\xf0\x80\x80\x80\"",
        b"\"\xe0\x80\x80\"",
        b"\"\xe2\"",
        b"\"unterminated",
        b"{\"x\":0}x",
    ] {
        for cut in 0..=raw.len() {
            assert!(matches!(parse(raw, cut), Err(Error::Syntax(_))), "{raw:?}");
        }
    }
}
#[test]
fn explicit_depth_budget() {
    let raw = "[".repeat(DEPTH) + &"]".repeat(DEPTH);
    assert!(parse(raw.as_bytes(), DEPTH).is_ok());
    assert_eq!(
        parse(&[b'['; DEPTH + 1], 0),
        Err(Error::Depth(DEPTH as u64))
    );
}

#[test]
fn equivalent_keys() {
    assert!(same_name("a🧪", r"\u0061\uD83E\uDDEA"));
    assert!(same_name(r"\t\/", r"\u0009/"));
    assert!(!same_name(r"\ud800", r"\ud801"));
    assert!(!same_name(r"\\a", "a"));
}
