use lodestone_json::{CHECKPOINT_BYTES as B, Cancelled, Error, ParseError, Value};

#[test]
fn stop_before_an_invalid_suffix_or_before_publication() {
    let mut record = vec![b' '; B];
    record.push(b'!');
    let mut calls = 0;
    let cancelled = Value::parse_with(&record, || {
        calls += 1;
        calls == 2
    });
    assert_eq!(cancelled.expect_err("stopped"), ParseError::Cancelled);
    assert_eq!(calls, 2);
    assert_eq!(
        Value::parse_with(&record, || false).expect_err("invalid suffix"),
        ParseError::Invalid(Error::Syntax(B as u64))
    );
    record[B] = b'7';
    record.extend_from_slice(&vec![b' '; 2 * B]);
    let mut calls = 0;
    let answer = Value::parse_with(&record, || {
        calls += 1;
        false
    })
    .expect("valid");
    assert_eq!(answer.span(), B as u64..B as u64 + 1);
    assert_eq!(answer.raw(), b"7");
    assert!(calls > record.len().div_ceil(B));
    for cut in 1..=calls {
        let mut seen = 0;
        let error = Value::parse_with(&record, || {
            seen += 1;
            seen == cut
        });
        assert_eq!(error.expect_err("must not publish"), ParseError::Cancelled);
        assert_eq!(seen, cut);
    }
}

#[test]
fn equality_at_every_cut_of_an_escape_or_scalar() {
    for (spelling, decoded) in [
        (r"\ud83e\udd80", "🦀"),
        ("🦀", "🦀"),
        (r"\u0061", "a"),
        (r"\\", "\\"),
    ] {
        for cut in 0..=spelling.len() {
            let pad = "a".repeat(B - cut);
            let data = format!(r#""{pad}{spelling}z""#);
            let expected = format!("{pad}{decoded}z");
            let value = Value::parse(data.as_bytes()).expect("string");
            assert!(value.equals_str_with(&expected, || false).expect("equal"));
            assert!(
                !value
                    .equals_str_with(&format!("{expected}x"), || false)
                    .expect("longer")
            );
            let mut calls = 0;
            let stopped = value.equals_str_with(&expected, || {
                calls += 1;
                calls == 2
            });
            assert_eq!(stopped, Err(Cancelled));
        }
    }
    let isolated = Value::parse(br#""\ud800""#).expect("unpaired escape");
    assert!(!isolated.equals_str_with("�", || false).expect("different"));
}
