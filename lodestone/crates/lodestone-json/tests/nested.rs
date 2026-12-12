use lodestone_json::{
    DEPTH, Error, SelectError, Selector,
    Step::{self, Each, Index, Key},
    Value,
};
use std::ops::Range;

fn walk(node: Value<'_>, steps: &[Step<'_>], out: &mut Vec<Range<u64>>) {
    let Some((step, remaining)) = steps.split_first() else {
        out.push(node.span());
        return;
    };
    for (i, child) in node.children().enumerate() {
        if match step {
            Key(name) => child.key.is_some_and(|key| key.equals_str(name)),
            Index(n) => child.key.is_none() && i as u64 == *n,
            Each => true,
        } {
            walk(child.value, remaining, out);
        }
    }
}

fn check(raw: &str, path: &[Step<'_>], tokens: &[&str]) {
    let mut direct = Vec::new();
    walk(
        Value::parse(raw.as_bytes()).expect("valid"),
        path,
        &mut direct,
    );
    let actual: Vec<_> = direct
        .iter()
        .map(|span| {
            &raw[usize::try_from(span.start).expect("start")
                ..usize::try_from(span.end).expect("end")]
        })
        .collect();
    assert_eq!(actual, tokens, "{path:?}");
    let bytes = raw.as_bytes();
    for cut in 0..=bytes.len() {
        let mut selector = Selector::new(path, tokens.len()).expect("path");
        selector.feed(&bytes[..cut]).expect("first");
        selector.feed(b"").expect("stall");
        selector.feed(&bytes[cut..]).expect("last");
        assert_eq!(selector.finish(), Ok(direct.clone()), "{path:?}, cut {cut}");
    }
    let mut s = Selector::new(path, tokens.len()).expect("path");
    for part in bytes.chunks(1) {
        s.feed(part).expect("byte");
    }
    assert_eq!(s.finish(), Ok(direct));
}

#[test]
fn escape_spelling_is_not_decoded_text() {
    let raw = r#"{"\n":1,"\\n":2,"\u000a":3}"#;
    check(raw, &[Key(r"\n")], &["2"]);
    check(raw, &[Key("\n")], &["1", "3"]);
}

#[test]
fn duplicate_paths_are_ordered_and_source_exact_at_every_cut() {
    let raw = r#" { "x":[{"a":-0.00e+10,"\u0061":null},false,{"no":{"a":1}}], "\u0078" : [ {"a": [ ]}, {"a":{"k":"}]\"","\u00aa":0}} ] } "#;
    check(
        raw,
        &[Key("x"), Each, Key("a")],
        &["-0.00e+10", "null", "[ ]", r#"{"k":"}]\"","\u00aa":0}"#],
    );
    check(
        raw,
        &[Key("x"), Index(0), Each],
        &["-0.00e+10", "null", "[ ]"],
    );
    check(raw, &[Each, Index(1), Key("a"), Key("ª")], &["0"]);
    check(raw, &[Index(0)], &[]);
    check(raw, &[], &[raw.trim()]);
    check(" -123.0e+45", &[], &["-123.0e+45"]);
    check(" true ", &[Each], &[]);
    check(
        "[ [1,[2,3],4], [[5],[6,7],8], null ]",
        &[Each, Index(1), Index(0)],
        &["2", "6"],
    );
    check(r#"[{}, [], {"0":2}]"#, &[Each, Key("0")], &["2"]);
}

#[test]
fn names_cross_scalars_escapes_and_surrogate_pairs() {
    let raw = r#"{"":0,"🧪é":1,"\ud83e\uDDEA\u00e9":2,"\ud83e":3,"\ufffd":4,"🧪éé":5}"#;
    check(raw, &[Key("🧪é")], &["1", "2"]);
    check(raw, &[Key("")], &["0"]);
    check(raw, &[Key("�")], &["4"]);
    check(raw, &[Key("🧪")], &[]);
    let root = Value::parse(raw.as_bytes()).expect("valid");
    assert_eq!(
        root.children()
            .nth(2)
            .expect("third")
            .key
            .expect("key")
            .raw(),
        br#""\ud83e\uDDEA\u00e9""#
    );
}

#[test]
fn malformed_siblings_win_over_hits_and_spent_output_budget() {
    for raw in [
        r#"{"a":1,"bad":[0,]}"#,
        r#"{"a":123}x"#,
        r#"{"a":123"#,
        r#"{"a":1,"x":"\u0"}"#,
    ] {
        let error = Value::parse(raw.as_bytes()).expect_err("bad suffix");
        for cap in [0, 1] {
            for cut in 0..=raw.len() {
                let mut s = Selector::new(&[Key("a")], cap).expect("path");
                let input = raw.as_bytes();
                if let Err(e) = s.feed(&input[..cut]) {
                    assert_eq!(s.feed(b" "), Err(e));
                }
                let _ = s.feed(&input[cut..]);
                assert_eq!(s.finish(), Err(SelectError::Invalid(error)));
            }
        }
    }
    let mut s = Selector::new(&[Each], 1).expect("path");
    s.feed(b"[1,2]").expect("valid");
    assert_eq!(s.finish(), Err(SelectError::OutputLimit));
}

#[test]
fn fixed_depth_and_giant_text_across_tiny_reads() {
    let path = vec![Index(0); DEPTH];
    assert!(matches!(
        Selector::new(&vec![Each; DEPTH + 1], 1),
        Err(SelectError::PathDepth)
    ));
    let mut s = Selector::new(&path, 1).expect("exact depth");
    s.feed(&[b'['; DEPTH]).expect("depth");
    s.feed(b"0").expect("leaf");
    s.feed(&[b']'; DEPTH]).expect("close");
    let pos = DEPTH as u64;
    assert!(
        s.finish()
            .expect("leaf")
            .into_iter()
            .eq(std::iter::once(pos..pos + 1))
    );
    let mut s = Selector::new(&[], 1).expect("root");
    assert_eq!(
        s.feed(&[b'['; DEPTH + 1]),
        Err(SelectError::Invalid(Error::Depth(pos)))
    );
    let mut s = Selector::new(&[Key("v")], 1).expect("path");
    s.feed(br#"{"v":""#).expect("start");
    for _ in 0..4096 {
        s.feed(&[b'x'; 256]).expect("string chunk");
    }
    s.feed(br#""}"#).expect("close");
    assert!(
        s.finish()
            .expect("string")
            .into_iter()
            .eq(std::iter::once(5..(1 << 20) + 7))
    );
}

#[test]
fn two_decoded_hits_have_distinct_original_spellings() {
    let raw = br#"{"s":"id=9021;id=\u0039021;"}"#;
    let text = Value::parse(raw)
        .expect("object")
        .children()
        .next()
        .expect("member")
        .value;
    let mut decoded = Vec::new();
    text.decode(|_, part| decoded.extend_from_slice(part))
        .expect("valid text");
    assert_eq!(decoded, b"id=9021;id=9021;");
    assert_eq!(text.source_span(3..7), Ok(9..13));
    assert_eq!(text.source_span(11..15), Ok(17..26));
    assert_eq!(&raw[9..13], b"9021");
    assert_eq!(&raw[17..26], br"\u0039021");
}

#[test]
fn decoded_boundaries_distinguish_missing_and_unrepresentable() {
    use lodestone_json::TextError;
    let text = Value::parse(br#""\ud83e\uDDEA\n""#).expect("valid");
    assert_eq!(text.source_span(0..4), Ok(1..13));
    assert_eq!(text.source_span(1..4), Err(TextError::SplitEscape(1)));
    assert_eq!(text.source_span(4..5), Ok(13..15));
    assert_eq!(text.source_span(5..5), Ok(15..15));
    assert_eq!(text.source_span(5..6), Err(TextError::OutOfBounds));
    let lone = Value::parse(br#""ok\ud800""#).expect("valid JSON");
    assert_eq!(lone.source_span(0..2), Err(TextError::UnpairedSurrogate(3)));
    let empty = Value::parse(br#"  "" "#).expect("empty");
    assert_eq!(empty.source_span(0..0), Ok(3..3));
    assert_eq!(
        Value::parse(b"null").expect("valid").source_span(0..0),
        Err(TextError::NotString)
    );
}

#[test]
fn mixed_steps_agree_after_returning_from_skipped_and_matched_children() {
    let bytes = br#"{
        "a": [{"a":[1,2],"b":{"a":3}},[{"a":4},{"b":5}]],
        "\u0061": [[0, [1,2]], {"a":[], "b":{}}],
        "b": {"a":[true,{"a":false}],"b":[null,"[\"}"]},
        "0": {"a":0}
    }"#;
    let root = Value::parse(bytes).expect("tree");
    let choices = [Key("a"), Key("b"), Key("0"), Index(0), Index(1), Each];
    for depth in 0..=4 {
        for mut code in 0..choices.len().pow(depth) {
            let path: Vec<_> = (0..depth)
                .map(|_| {
                    let step = choices[code % choices.len()];
                    code /= choices.len();
                    step
                })
                .collect();
            let mut expected = Vec::new();
            walk(root, &path, &mut expected);
            let mut s = Selector::new(&path, expected.len()).expect("path");
            for part in bytes.chunks(7) {
                s.feed(part).expect("valid");
            }
            assert_eq!(s.finish(), Ok(expected), "{path:?}");
        }
    }
}
