//! Quoted field names, `.["name"]`, compared with the input's names once
//! both are decoded. Expected outputs were observed with jq 1.7.1.
use lodestone_jq::{CompileError, Error, Limits, Output, Query};
use lodestone_json::Value;

fn parse(data: &[u8]) -> Value<'_> {
    Value::parse(data).expect("valid JSON")
}

fn outputs<'a>(query: &str, data: &'a [u8]) -> Result<Vec<Option<&'a [u8]>>, Error> {
    Query::compile(query)
        .expect("valid query")
        .run(parse(data), Limits::default())
        .map(|result| {
            result.map(|output| match output {
                Output::Source(value) => Some(value.raw()),
                Output::Null => None,
            })
        })
        .collect()
}

#[test]
fn decoded_names_match_either_spelling() {
    for (query, data, expected) in [
        (r#".["a b"]"#, r#"{"a b":1}"#, Some(b"1".as_slice())),
        (r#".["\u0061"]"#, r#"{"a":1}"#, Some(b"1")),
        (r#".["a"]"#, r#"{"\u0061":1}"#, Some(b"1")),
        (".[\"\u{e9}\"]", r#"{"\u00e9":2}"#, Some(b"2")),
        (r#".["\ud83e\udd80"]"#, "{\"\u{1f980}\":3}", Some(b"3")),
        (r#".["\""]"#, r#"{"\"":4}"#, Some(b"4")),
        (r#".["\/"]"#, r#"{"/":5}"#, Some(b"5")),
        (r#".[ "a" ]"#, r#"{"a":6}"#, Some(b"6")),
        // The last decoded duplicate wins, as for identifiers.
        (r#".["k"]"#, r#"{"k":1,"\u006b":2.0}"#, Some(b"2.0")),
        (r#".a["b c"]"#, r#"{"a":{"b c":7}}"#, Some(b"7")),
        (r#".["a"]["b"]"#, r#"{"a":{"b":8}}"#, Some(b"8")),
        (r#".["a"][0]"#, r#"{"a":[9]}"#, Some(b"9")),
        (r#".["missing"]"#, r#"{"a":1}"#, None),
        (r#".["a"]"#, "null", None),
        (r#".["a"].b"#, r#"{"a":null}"#, None),
    ] {
        assert_eq!(
            outputs(query, data.as_bytes()).expect(query),
            [expected],
            "{query} on {data}"
        );
    }
    assert_eq!(
        outputs(r#".[] | .["k"]"#, br#"[{"k":1},{"\u006b":2},{}]"#).expect("each"),
        [Some(b"1".as_slice()), Some(b"2"), None]
    );
}

#[test]
fn wrong_kind_and_optional() {
    for data in [b"5".as_slice(), b"[1]", br#""s""#, b"true"] {
        assert_eq!(
            outputs(r#".["a"]"#, data),
            Err(Error::Type {
                query: 1,
                input: Some(0)
            }),
            "{data:?}"
        );
        assert_eq!(outputs(r#".["a"]?"#, data).expect("optional"), []);
    }
    assert_eq!(
        outputs(r#".[] | .["a"]?"#, br#"[1,{"a":2},[3]]"#).expect("each"),
        [Some(b"2".as_slice())]
    );
}

#[test]
fn malformed_names_reject_the_whole_query() {
    for (text, at) in [
        (r#".["abc"#, 6),
        (r#".["a""#, 5),
        (r#".["a"x]"#, 5),
        (".['a']", 2),
        (r#". "a""#, 2),
        (r#".a."b"#, 5),
        (".a.", 3),
        (".a.?", 3),
        (r#".["a"]??"#, 7),
        (r#".["\"#, 4),
    ] {
        assert_eq!(
            Query::compile(text).err(),
            Some(CompileError::Syntax(at)),
            "{text}"
        );
    }
    // The JSON grammar and decoder report the first offending byte: an
    // unknown escape letter, the quote cutting a short escape, a control
    // byte, or the backslash opening an isolated surrogate.
    for (text, at) in [
        (r#".["\x"]"#, 4),
        (r#".["\(1)"]"#, 4),
        (r#".["\u12"]"#, 7),
        (".[\"a\tb\"]", 4),
        (r#".["\ud800"]"#, 3),
        (r#".["a\udc00"]"#, 4),
        (r#".["\ud83e\u0061"]"#, 3),
    ] {
        assert_eq!(
            Query::compile(text).err(),
            Some(CompileError::Syntax(at)),
            "{text}"
        );
    }
}

#[test]
fn work_and_limits_match_an_identifier() {
    let data = br#"{"a":1,"b":2}"#;
    for query in [r#".["a"]"#, ".a"] {
        let query = Query::compile(query).expect("query");
        let exact = Limits {
            work: 1 + data.len(),
            ..Limits::default()
        };
        let mut run = query.run(parse(data), exact);
        assert_eq!(run.next().expect("hit").expect("ok").raw(), b"1");
        assert_eq!(run.remaining_work(), 0);
        let mut run = query.run(
            parse(data),
            Limits {
                work: data.len(),
                ..exact
            },
        );
        assert_eq!(run.next().expect("cap").expect_err("work"), Error::Work);
    }
}

/// A long name that matches only once the input's escapes are decoded.
#[test]
fn cancellation_inside_a_long_comparison_is_terminal() {
    let plain = "a".repeat(3_000);
    let escaped = r"\u0061".repeat(3_000);
    let data = format!(r#"{{"b":0,"{escaped}":1}}"#);
    let input = parse(data.as_bytes());
    let text = format!(r#".["{plain}"]"#);
    let query = Query::compile(&text).expect("query");
    let mut total = 0;
    let mut run = query.run(input, Limits::default());
    assert_eq!(
        run.pull(|| {
            total += 1;
            false
        })
        .expect("ok")
        .map(Output::raw),
        Some(b"1".as_slice())
    );
    assert!(total > 4, "{total} checks");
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

/// A quoted projection takes the general path and agrees with `.c`.
#[test]
fn membership_agrees_with_the_identifier_projection() {
    let cases: [(&[u8], bool); 4] = [
        (br#"[{"r":"a","c":false},{"r":"a","\u0063":1}]"#, true),
        (br#"[{"r":"b","c":1}]"#, false),
        (br#"[{"r":"a"}]"#, false),
        (br#"[{"r":"a","c":1,"c":null}]"#, false),
    ];
    for text in [
        r#".[] | select(.r == "a") | .c"#,
        r#".[] | select(.r == "a") | .["c"]"#,
    ] {
        let query = Query::compile(text).expect("query");
        for (data, expected) in cases {
            assert_eq!(
                query.any_truthy(parse(data), Limits::default(), || false),
                Ok(expected),
                "{text} on {data:?}"
            );
        }
    }
}

/// jq 1.7 spellings: a string after a dot, and a bracket after a dot.
#[test]
fn dotted_strings_and_brackets_agree_with_jq() {
    let data: &[u8] = br#"{"a":{"b":1,"c d":[[5],6]},"x":[1,2]}"#;
    for (query, expected) in [
        (
            r#"."a""#,
            vec![Some(br#"{"b":1,"c d":[[5],6]}"#.as_slice())],
        ),
        (r#"."a"."b""#, vec![Some(b"1")]),
        (r#".a."b""#, vec![Some(b"1")]),
        (r#"."a".b"#, vec![Some(b"1")]),
        (r#".a."c d"[1]"#, vec![Some(b"6")]),
        (r#".a.["b"]"#, vec![Some(b"1")]),
        (".x.[1]", vec![Some(b"2")]),
        (".x.[-1]", vec![Some(b"2")]),
        (".x.[]", vec![Some(b"1"), Some(b"2")]),
        (r#".a."c d".[0].[0]"#, vec![Some(b"5")]),
        (r#"."@u0061".b"#, vec![Some(b"1")]),
        (r#"."missing""#, vec![None]),
        (r#".x."a"?"#, vec![]),
        (".x.[]?", vec![Some(b"1"), Some(b"2")]),
    ] {
        let query = query.replace('@', "\\");
        assert_eq!(outputs(&query, data).expect(&query), expected, "{query}");
    }
    assert_eq!(
        outputs(r#".a."b"?"#, br#"{"a":5}"#).expect("optional"),
        Vec::<Option<&[u8]>>::new()
    );
    assert_eq!(
        outputs(r#".x."a""#, data),
        Err(Error::Type {
            query: 2,
            input: Some(31)
        })
    );
    // A dotted name matches the bracket spelling instruction for instruction.
    for (dotted, bracket) in [(r#".a."b""#, r#".a["b"]"#), (".x.[1]", ".x[1]")] {
        let data = br#"{"a":{"b":1},"x":[0,7]}"#;
        let work = |text: &str| {
            let query = Query::compile(text).expect("query");
            let mut run = query.run(parse(data), Limits::default());
            run.next();
            run.remaining_work()
        };
        assert_eq!(work(dotted), work(bracket), "{dotted}");
    }
    let query = Query::compile(r#".[] | select(."r" == "a") | ."c""#).expect("query");
    assert_eq!(
        query.any_truthy(parse(br#"[{"r":"a","c":1}]"#), Limits::default(), || false),
        Ok(true)
    );
}
