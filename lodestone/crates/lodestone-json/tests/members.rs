//! Locate the member that owns the selected spelling, including duplicates.
use lodestone_json::{
    DEPTH, Error, Key, KeyHit,
    KeyOrder::{self, First, Last},
    KeyScan, Value,
};
use std::ops::Range;

#[test]
fn second_key_keeps_its_decimal_token() {
    let mut key = Key::default();
    key.replace("k").expect("short name");
    for (order, starts) in [(First, 3..9), (Last, 0..9)] {
        let mut scan = KeyScan::new(starts, order);
        scan.feed(&key, br#"{"k":1,"k":2.0}"#).expect("valid");
        assert_eq!(
            scan.finish_member(),
            Ok(Some(KeyHit {
                key: 8..9,
                value: 11..14
            }))
        );
    }
}

// The borrowed walker rescans validated subtrees. Its child boundaries are
// independent of the streaming observer's open and close callbacks.
fn walk(node: Value<'_>, name: &str, hits: &mut Vec<KeyHit>) {
    for child in node.children() {
        if let Some(key) = child.key
            && key.equals_str(name)
        {
            let quoted = key.span();
            hits.push(KeyHit {
                key: quoted.start + 1..quoted.end - 1,
                value: child.value.span(),
            });
        }
        walk(child.value, name, hits);
    }
}

fn compare(key: &Key, raw: &[u8], starts: Range<u64>, order: KeyOrder, expected: Option<&KeyHit>) {
    let expected_key = expected.map(|hit| hit.key.clone());
    for cut in 0..=raw.len() {
        let mut scan = KeyScan::new(starts.clone(), order);
        for part in [&raw[..cut], &[], &raw[cut..]] {
            scan.feed(key, part).expect("valid");
        }
        assert_eq!(scan.retain_from(), expected_key.as_ref().map(|r| r.start));
        assert_eq!(
            scan.finish_member().expect("complete").as_ref(),
            expected,
            "cut {cut}, {order:?}, {starts:?}"
        );
    }
    let mut scan = KeyScan::new(starts, order);
    for part in raw.chunks(1) {
        scan.feed(key, part).expect("valid");
    }
    assert_eq!(scan.finish(), Ok(expected_key));
}

fn check(raw: &str, name: &str, tokens: &[&str]) {
    let mut key = Key::default();
    key.replace(name).expect("short name");
    let mut hits = Vec::new();
    let input = raw.as_bytes();
    walk(Value::parse(input).expect("valid"), name, &mut hits);
    let actual: Vec<_> = hits
        .iter()
        .map(|hit| {
            &raw[usize::try_from(hit.value.start).expect("start")
                ..usize::try_from(hit.value.end).expect("end")]
        })
        .collect();
    assert_eq!(actual, tokens);
    compare(&key, input, 0..u64::MAX, First, hits.first());
    compare(&key, input, 0..u64::MAX, Last, hits.last());
    for hit in &hits {
        // The name and value can both extend beyond the admitted start.
        let start = hit.key.start;
        for order in [First, Last] {
            compare(&key, input, start..start + 1, order, Some(hit));
            compare(&key, input, start..start, order, None);
        }
    }
}

#[test]
fn nested_occurrences_follow_key_order_instead_of_close_order() {
    let input = r#" [ {"id" : [ {"\u0069d": { "id": -0.00e+10, "x":null }}, false ],"tail":{}}, {"ix":"id"} ] "#;
    check(
        input,
        "id",
        &[
            r#"[ {"\u0069d": { "id": -0.00e+10, "x":null }}, false ]"#,
            r#"{ "id": -0.00e+10, "x":null }"#,
            "-0.00e+10",
        ],
    );
    check(input, "i", &[]);
    check(input, "tail", &["{}"]);
    check(
        r#"{"k":{"k":1,"x":2},"q":{"k":3,"q":4}}"#,
        "k",
        &[r#"{"k":1,"x":2}"#, "1", "3"],
    );
}

#[test]
fn scalar_spelling_empty_names_and_surrogates_across_every_cut() {
    check(
        r#"{"":"\"}]","z":"","": [ ], "":true,"":false,"":null,"":9007199254740993}"#,
        "",
        &[
            r#""\"}]""#,
            "[ ]",
            "true",
            "false",
            "null",
            "9007199254740993",
        ],
    );
    let text = r#"{"\ud83e\udd80":"🦀","🦀":"\ud83e\udd80","\ud800":1}"#;
    check(text, "🦀", &[r#""🦀""#, r#""\ud83e\udd80""#]);
    check(text, "�", &[]);
}

#[test]
fn last_hands_retention_to_a_nested_key_only_at_its_closing_quote() {
    let mut key = Key::default();
    key.replace("id").expect("short name");
    let mut scan = KeyScan::new(0..u64::MAX, Last);
    scan.feed(&key, br#"{"id":{"\u0069d"#).expect("prefix");
    assert_eq!(scan.retain_from(), Some(2));
    scan.feed(&key, b"\"").expect("matched child");
    assert_eq!(scan.retain_from(), Some(8));
    scan.feed(&key, b" \r\n:\t[] }} ").expect("complete");
    assert_eq!(
        scan.finish_member(),
        Ok(Some(KeyHit {
            key: 8..15,
            value: 21..23
        }))
    );
}

#[test]
fn invalid_member_or_suffix_prevents_publication() {
    let mut key = Key::default();
    key.replace("k").expect("short name");
    for input in [
        br#"{"k""#.as_slice(),
        br#"{"k":"#,
        br#"{"k":1"#,
        // The selected value is already closed. Only finish can reject
        // the missing delimiter of its parent.
        br#"{"k":1 "#,
        br#"{"k":"ok""#,
        br#"{"k":{}"#,
        br#"{"k":true}!"#,
        br#"{"k":1,"k":[1,]}"#,
        br#"{"k":{},"x":"\u0"}"#,
        b"{\"k\":0,\"k\":\"\xc0\"}",
    ] {
        let error = Value::parse(input).expect_err("invalid");
        for order in [First, Last] {
            for cut in 0..=input.len() {
                let mut scan = KeyScan::new(0..u64::MAX, order);
                for part in [&input[..cut], &input[cut..]] {
                    if let Err(e) = scan.feed(&key, part) {
                        assert_eq!(e, error);
                        assert_eq!(scan.feed(&key, b" "), Err(error));
                    }
                }
                assert_eq!(scan.finish_member(), Err(error));
            }
        }
    }
}

#[test]
fn deepest_member_and_deepest_value_use_the_same_limit() {
    let mut key = Key::default();
    key.replace("k").expect("short name");
    let mut inside = KeyScan::new(0..u64::MAX, First);
    inside.feed(&key, &[b'['; DEPTH - 1]).expect("arrays");
    inside.feed(&key, br#"{"k":""}"#).expect("last object");
    inside.feed(&key, &[b']'; DEPTH - 1]).expect("close");
    let base = DEPTH as u64 - 1;
    assert_eq!(
        inside.finish_member(),
        Ok(Some(KeyHit {
            key: base + 2..base + 3,
            value: base + 5..base + 7
        }))
    );
    for overflow in [false, true] {
        let mut outer = KeyScan::new(0..u64::MAX, First);
        outer.feed(&key, br#"{"k":"#).expect("member");
        outer.feed(&key, &[b'['; DEPTH - 1]).expect("arrays");
        if overflow {
            let error = Error::Depth(5 + base);
            assert_eq!(outer.feed(&key, b"["), Err(error));
            assert_eq!(outer.finish_member(), Err(error));
        } else {
            outer.feed(&key, &[b']'; DEPTH - 1]).expect("close");
            outer.feed(&key, b"}").expect("object");
            assert_eq!(
                outer.finish_member(),
                Ok(Some(KeyHit {
                    key: 2..3,
                    value: 5..5 + 2 * base
                }))
            );
        }
    }
}
