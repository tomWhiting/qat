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

#[test]
fn preview_cuts_never_split_a_scalar_or_escape() {
    let parts = [
        ("a", "a"),
        ("b", "b"),
        ("é", "é"),
        ("🧪", "🧪"),
        (r#"\""#, "\""),
        (r"\\", "\\"),
        (r"\/", "/"),
        (r"\b", "\x08"),
        (r"\f", "\x0c"),
        (r"\t", "\t"),
        (r"\r", "\r"),
        (r"\n", "\n"),
        (r"\u0000", "\0"),
        (r"\u001B", "\x1b"),
        (r"\u0061", "a"),
        (r"\u20ac", "€"),
        (r"\uD83E\uDdea", "🧪"),
        (r"\uDC01", r"\uDC01"),
    ];
    let raw: String = parts.iter().map(|p| p.0).collect();
    let decoded: String = parts.iter().map(|p| p.1).collect();
    for cut in 0..=raw.len() {
        for capacity in 0..=decoded.len() + 1 {
            let mut output = [0xff; 64];
            let more = cut < raw.len();
            let (n, truncated) =
                decode_prefix(&raw.as_bytes()[..cut], more, &mut output[..capacity]);
            let mut used = 0;
            let mut wanted = 0;
            for (source, value) in parts {
                if used + source.len() > cut || wanted + value.len() > capacity {
                    break;
                }
                wanted += value.len();
                used += source.len();
            }
            assert_eq!(
                (n, truncated),
                (wanted, wanted != decoded.len()),
                "{cut}/{capacity}"
            );
            assert_eq!(&output[..n], &decoded.as_bytes()[..wanted]);
            assert!(output[n..].iter().all(|&b| b == 0xff));
        }
    }
}

#[test]
fn lone_surrogates_remain_visible_only_when_settled() {
    for (input, more, expected) in [
        (r"\ud800", true, ""),
        (r"\ud800\uDfa", true, ""),
        (r"\ud800", false, r"\ud800"),
        (r"\uDAbc\u00", true, r"\uDAbc"),
        (r"\uDAbcx", true, r"\uDAbcx"),
        (r"\uDAbc\uD800", true, r"\uDAbc"),
        (r"\uDAbc\uD800\uDC00", false, "\\uDAbc\u{10000}"),
        (r"\uDc11", true, r"\uDc11"),
    ] {
        let mut out = [0; 32];
        let (n, truncated) = decode_prefix(input.as_bytes(), more, &mut out);
        assert_eq!(truncated, more, "{input}");
        assert_eq!(&out[..n], expected.as_bytes(), "{input}");
    }
}

#[test]
fn preview_stops_at_budget_or_damaged_input() {
    let mut out = [0; 8];
    for suffix in [
        &b"\\"[..],
        br"\q",
        br"\u0z00",
        b"\xff",
        b"\xf0\x80",
        b"\x01",
        b"\"",
    ] {
        let input = [&b"ok"[..], suffix].concat();
        assert_eq!(decode_prefix(&input, false, &mut out), (2, true));
        assert_eq!(&out[..2], b"ok");
    }
    assert_eq!(decode_prefix(b"", false, &mut []), (0, false));
    assert_eq!(decode_prefix(b"", true, &mut []), (0, true));
    let large = br"\u0061".repeat(1 << 20);
    assert_eq!(decode_prefix(&large, false, &mut out), (8, true));
    assert_eq!(&out, b"aaaaaaaa");
}
