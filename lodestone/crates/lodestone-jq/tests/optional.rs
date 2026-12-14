//! A trailing `?` on one field or index. Expected outputs and failures were
//! observed with jq 1.7.1. Only a wrong kind at that instruction is
//! suppressed, and its branch produces nothing.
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
fn wrong_kind_ends_only_that_branch() {
    let none: Vec<Option<&[u8]>> = vec![];
    for (query, data, expected) in [
        (".a?", b"5".as_slice(), none.clone()),
        (".a?", br#""s""#, none.clone()),
        (".a?", br#"{"a":2}"#, vec![Some(b"2".as_slice())]),
        // Null is not a wrong kind. A missing field is still a null.
        (".a?", b"null", vec![None]),
        (".a?", b"{}", vec![None]),
        (".[0]?", br#"{"a":1}"#, none.clone()),
        (".[0]?", b"[]", vec![None]),
        (
            ".[] | .[0]?",
            br#"[[1],{},"x",[2]]"#,
            vec![Some(b"1".as_slice()), Some(b"2")],
        ),
        // Iteration continues after a suppressed branch.
        (
            ".[].a?",
            br#"[1,{"a":2},3,{"a":4}]"#,
            vec![Some(b"2".as_slice()), Some(b"4")],
        ),
        (".a[0]?", br#"{"a":{}}"#, none.clone()),
        (".a?[0]", br#"{"a":[1]}"#, vec![Some(b"1".as_slice())]),
        (
            ".[] | .a[0]?",
            br#"[{"a":{}},{"a":[7]}]"#,
            vec![Some(b"7".as_slice())],
        ),
        (".a? | .b", b"5", none.clone()),
        (
            r#".[] | select(.r == "x") | .c[0]?"#,
            br#"[{"r":"x","c":{}},{"r":"x","c":[3]}]"#,
            vec![Some(b"3".as_slice())],
        ),
    ] {
        assert_eq!(
            outputs(query, data).expect(query),
            expected,
            "{query} on {data:?}"
        );
    }
}

/// `?` belongs to the step it follows, never to an earlier or later one.
#[test]
fn pairs_with_the_preceding_step_only() {
    for (query, data, error) in [
        (
            ".a.b?",
            b"5".as_slice(),
            Error::Type {
                query: 0,
                input: Some(0),
            },
        ),
        (
            ".a?.b",
            br#"{"a":5}"#,
            Error::Type {
                query: 3,
                input: Some(5),
            },
        ),
        (
            ".a?[0]",
            br#"{"a":5}"#,
            Error::Type {
                query: 3,
                input: Some(5),
            },
        ),
        (
            ".a[0]?",
            b"5",
            Error::Type {
                query: 0,
                input: Some(0),
            },
        ),
        (
            ".[]? | .a",
            b"[1]",
            Error::Type {
                query: 7,
                input: Some(1),
            },
        ),
        (
            ".[] | select(.r == \"x\") | .c?",
            b"[5]",
            Error::Type {
                query: 6,
                input: Some(1),
            },
        ),
    ] {
        let result = Query::compile(query).map(|q| {
            q.run(parse(data), Limits::default())
                .map(|r| r.map(Output::raw))
                .collect::<Result<Vec<_>, _>>()
        });
        assert_eq!(result, Ok(Err(error)), "{query}");
    }
    // An earlier output survives a later unsuppressed failure.
    let query = Query::compile(".[] | .a?.b").expect("query");
    let mut run = query.run(parse(br#"[1,{"a":{"b":2}},{"a":3}]"#), Limits::default());
    assert_eq!(run.next().expect("first").expect("ok").raw(), b"2");
    assert!(matches!(
        run.next(),
        Some(Err(Error::Type { query: 9, .. }))
    ));
    assert!(run.next().is_none());
}

#[test]
fn misplaced_postfix_is_rejected() {
    for (text, at) in [
        (".?", 1),
        (".?a", 1),
        ("?.a", 0),
        (".[]??", 4),
        (".[] ?", 4),
        (".a??", 3),
        (".[0]??", 5),
        (".a ?", 3),
        (".a?b", 3),
        (".[?]", 2),
        (r#"select(.a == "x")?"#, 17),
        (r#"select(.a? == "x")"#, 9),
    ] {
        assert_eq!(
            Query::compile(text).err(),
            Some(CompileError::Syntax(at)),
            "{text}"
        );
    }
}

/// A suppressed branch still pays its instruction. Limits are never optional.
#[test]
fn work_is_exhaustive_and_limits_are_not_suppressed() {
    let data = br#"[1,{"a":2}]"#;
    let query = Query::compile(".[] | .a?").expect("query");
    // Iteration and array, the suppressed instruction, then the instruction
    // and object on the second element.
    let work = 1 + data.len() + 1 + 1 + br#"{"a":2}"#.len();
    let mut run = query.run(
        parse(data),
        Limits {
            work,
            ..Limits::default()
        },
    );
    assert_eq!(run.next().expect("hit").expect("ok").raw(), b"2");
    assert_eq!(run.remaining_work(), 0);
    assert!(run.next().is_none());
    let mut run = query.run(
        parse(data),
        Limits {
            work: work - 1,
            ..Limits::default()
        },
    );
    assert_eq!(run.next().expect("cap").expect_err("work"), Error::Work);
    assert!(run.next().is_none());
    // Suppression consumes no output allowance.
    let data = br#"[1,{"a":2},3,{"a":4}]"#;
    let mut run = query.run(
        parse(data),
        Limits {
            outputs: 1,
            ..Limits::default()
        },
    );
    assert_eq!(run.next().expect("hit").expect("ok").raw(), b"2");
    assert_eq!(
        run.next().expect("cap").expect_err("outputs"),
        Error::Outputs
    );
    let mut run = query.run(
        parse(data),
        Limits {
            input_bytes: data.len() - 1,
            ..Limits::default()
        },
    );
    assert_eq!(
        run.next().expect("cap").expect_err("input"),
        Error::InputBytes
    );
}

#[test]
fn cancellation_inside_an_optional_lookup_is_terminal() {
    // Equal-width keys keep the object simple to read.
    let fields = "\"k\":0,".repeat(5_000);
    let data = format!("{{{fields}\"a\":1}}");
    let input = parse(data.as_bytes());
    for query in [".a?", ".[0]?"] {
        let query = Query::compile(query).expect("query");
        let mut checks = 0;
        let mut run = query.run(input, Limits::default());
        let pulled = run.pull(|| {
            checks += 1;
            checks > 1
        });
        if checks > 1 {
            assert!(
                matches!(pulled, Err(Error::Cancelled)),
                "a request was ignored"
            );
            assert!(run.next().is_none());
        } else {
            // An index on an object fails on kind before any scan.
            assert!(matches!(pulled, Ok(None)));
        }
    }
}

#[test]
fn membership_and_the_paired_walk_agree_with_the_plain_projection() {
    let pick = r#".[] | select(.r == "a") | .c"#;
    let optional = r#".[] | select(.r == "a") | .c?"#;
    let cases: [(&[u8], bool); 5] = [
        (br#"[{"r":"a","c":false},{"r":"a","c":1}]"#, true),
        (br#"[{"r":"b","c":1}]"#, false),
        (br#"[{"r":"a"}]"#, false),
        (br#"[{"r":"a","c":null},{"r":"\u0061","c":0}]"#, true),
        (b"[]", false),
    ];
    for query in [pick, optional] {
        let query = Query::compile(query).expect("query");
        for (data, expected) in cases {
            assert_eq!(
                query.any_truthy(parse(data), Limits::default(), || false),
                Ok(expected),
                "{data:?}"
            );
        }
    }
    let query = Query::compile(".[] | .a?").expect("query");
    for (data, expected) in [
        (br#"[1,{"a":2}]"#.as_slice(), true),
        (b"[1,2]", false),
        (br#"[1,{"a":false}]"#, false),
        (br#"[{"a":null},"s"]"#, false),
    ] {
        assert_eq!(
            query.any_truthy(parse(data), Limits::default(), || false),
            Ok(expected),
            "{data:?}"
        );
    }
}

/// `.[]?` skips a wrong kind only. Objects and arrays still iterate.
#[test]
fn optional_iteration_skips_only_a_wrong_kind() {
    let none: Vec<Option<&[u8]>> = vec![];
    for (query, data, expected) in [
        (".[]?", b"5".as_slice(), none.clone()),
        (".[]?", br#""s""#, none.clone()),
        (".[]?", b"true", none.clone()),
        (".[]?", b"null", none.clone()),
        (".a[]?", b"{}", none.clone()),
        (".[]?", b"[1,2]", vec![Some(b"1".as_slice()), Some(b"2")]),
        (
            ".[][]?",
            b"[[1],5,[2]]",
            vec![Some(b"1".as_slice()), Some(b"2")],
        ),
        (
            ".[] | .[]?",
            br#"[[1],5,"x",null]"#,
            vec![Some(b"1".as_slice())],
        ),
    ] {
        assert_eq!(
            outputs(query, data).expect(query),
            expected,
            "{query} on {data:?}"
        );
    }
    // An object is a supported kind, so `?` changes nothing there.
    for query in [".[]", ".[]?"] {
        assert_eq!(
            outputs(query, br#" {"a":1}"#).expect(query),
            [Some(b"1".as_slice())],
            "{query}"
        );
    }
    // A suppressed iteration pays its instruction and opens nothing.
    let data = b"[5,[6]]";
    let work = 1 + data.len() + 1 + 1 + b"[6]".len();
    let query = Query::compile(".[][]?").expect("query");
    let mut run = query.run(
        parse(data),
        Limits {
            work,
            ..Limits::default()
        },
    );
    assert_eq!(run.next().expect("hit").expect("ok").raw(), b"6");
    assert_eq!(run.remaining_work(), 0);
    let mut run = query.run(
        parse(data),
        Limits {
            work: work - 1,
            ..Limits::default()
        },
    );
    assert_eq!(run.next().expect("cap").expect_err("work"), Error::Work);
    // Membership uses the same frames.
    let query = Query::compile(".[] | .[]? | .x").expect("query");
    for (data, expected) in [
        (br#"[5,[{"x":1}]]"#.as_slice(), true),
        (br#"[5,[{"x":false}],"s"]"#, false),
    ] {
        assert_eq!(
            query.any_truthy(parse(data), Limits::default(), || false),
            Ok(expected),
            "{data:?}"
        );
    }
}
