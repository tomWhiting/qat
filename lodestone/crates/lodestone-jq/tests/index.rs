//! Constant array indices, from the start or from the end.
//!
//! Expected outputs were observed with jq 1.7.1 on the same filter and
//! input. They are literals so the test needs no external process.
use lodestone_jq::{CompileError, Error, Limits, Output, Query, RING};
use lodestone_json::Value;

fn parse(data: &[u8]) -> Value<'_> {
    Value::parse(data).expect("valid JSON")
}

/// Output spellings, with a computed null shown as `None`.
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
fn agrees_with_jq_on_positions_absence_and_source_spelling() {
    let array: &[u8] = br#" [ 1.0e0 , "\u0032" , [3, [4]] ] "#;
    for (query, expected) in [
        (".[0]", Some(b"1.0e0".as_slice())),
        (".[1]", Some(br#""\u0032""#)),
        (".[2]", Some(b"[3, [4]]")),
        (".[ 2 ][1][0]", Some(b"4")),
        (".[01]", Some(br#""\u0032""#)),
        // Past the end produces a computed null, however large.
        (".[3]", None),
        (".[99999999999999999999999]", None),
        // Indexing a computed null stays null.
        (".[3][0]", None),
    ] {
        assert_eq!(outputs(query, array).expect(query), [expected], "{query}");
    }
    assert_eq!(outputs(".[0]", b"[]").expect("empty"), [None]);
    assert_eq!(outputs(".[0]", b"null").expect("null"), [None]);
    // A source null is distinguishable from a missing element.
    assert_eq!(
        outputs(".[0]", b"[null]").expect("null"),
        [Some(b"null".as_slice())]
    );
}

#[test]
fn provenance_is_the_element_span() {
    let data = br#"[ "a" , {"b" : [ 7 ]} ]"#;
    let query = Query::compile(".[1].b[0]").expect("query");
    let Some(Ok(Output::Source(value))) = query.run(parse(data), Limits::default()).next() else {
        panic!("missing element")
    };
    let at = data.iter().position(|&b| b == b'7').expect("seven") as u64;
    assert_eq!(value.span(), at..at + 1);
}

#[test]
fn binds_tighter_than_pipe_and_composes_with_fields_iteration_and_selection() {
    let data = br#"{"m":[{"r":"a","c":[1,2]},{"r":"b","c":[]},{"r":"a","c":[3]}],
        "\u006d":[{"r":"a","c":["last key"]}]}"#;
    // The decoded duplicate key wins, as for field access.
    assert_eq!(
        outputs(".m[0].c[0]", data).expect("dup"),
        [Some(br#""last key""#.as_slice())]
    );
    let data = br#"{"m":[{"r":"a","c":[1,2]},{"r":"b","c":[]},{"r":"a","c":[3]}]}"#;
    for (query, expected) in [
        (".m[] | .c[1]", vec![Some(b"2".as_slice()), None, None]),
        (".m[].c[1]", vec![Some(b"2".as_slice()), None, None]),
        (".m[0] | .c[]", vec![Some(b"1".as_slice()), Some(b"2")]),
        (".m[0].c[]", vec![Some(b"1".as_slice()), Some(b"2")]),
        (
            r#".m[] | select(.r == "a") | .c[0]"#,
            vec![Some(b"1".as_slice()), Some(b"3")],
        ),
        (".m[2].c[0]", vec![Some(b"3".as_slice())]),
        (".m | .[1] | .c | .[0]", vec![None]),
        (".m[1].c[0].x", vec![None]),
    ] {
        assert_eq!(outputs(query, data).expect(query), expected, "{query}");
    }
}

#[test]
fn wrong_kind_is_a_type_error_after_earlier_outputs() {
    for data in [b"{}".as_slice(), br#""s""#, b"7", b"true", b"false"] {
        assert_eq!(
            outputs(".[0]", data),
            Err(Error::Type {
                query: 1,
                input: Some(0)
            }),
            "{data:?}"
        );
    }
    // jq prints 1 and null, then fails on the object.
    let data = br#"[[1],[],{"0":2},[3]]"#;
    let query = Query::compile(".[] | .[0]").expect("query");
    let mut run = query.run(parse(data), Limits::default());
    assert_eq!(run.next().expect("one").expect("ok").raw(), b"1");
    assert!(matches!(run.next(), Some(Ok(Output::Null))));
    assert_eq!(
        run.next().expect("error").expect_err("object"),
        Error::Type {
            query: 7,
            input: Some(8)
        }
    );
    assert!(run.next().is_none(), "an error ends the run");
}

#[test]
fn malformed_and_unsupported_indices_reject_the_whole_query() {
    for (text, at) in [
        (".[", 2),
        (".[-]", 3),
        (".[--1]", 3),
        (".[- 1]", 3),
        (".[-1.5]", 4),
        (".[-1", 4),
        (".[1", 3),
        (".[ 1 2]", 5),
        (".[1.5]", 3),
        (".[+1]", 2),
        (".[1e0]", 3),
        (".['a']", 2),
        (".[1:2]", 3),
        (".[:2]", 2),
        (".[0]??", 5),
        (".a.[0", 5),
        (".[0] [1]", 5),
        (".[]]", 3),
        (".[0", 3),
    ] {
        assert_eq!(
            Query::compile(text).err(),
            Some(CompileError::Syntax(at)),
            "{text}"
        );
    }
}

/// One unit for the instruction plus the raw bytes of the array opened.
#[test]
fn exact_work_and_one_less() {
    let data = b"[10, 20, 30]";
    for (query, expected) in [(".[1]", Some(b"20".as_slice())), (".[9]", None)] {
        let query = Query::compile(query).expect("query");
        let exact = Limits {
            work: 1 + data.len(),
            ..Limits::default()
        };
        let mut run = query.run(parse(data), exact);
        let output = run.next().expect("one").expect("ok");
        assert_eq!(
            match output {
                Output::Source(value) => Some(value.raw()),
                Output::Null => None,
            },
            expected
        );
        assert_eq!(run.remaining_work(), 0);
        assert!(run.next().is_none());
        let mut run = query.run(
            parse(data),
            Limits {
                work: data.len(),
                ..exact
            },
        );
        assert_eq!(run.next().expect("cap").expect_err("work"), Error::Work);
        assert!(run.next().is_none());
    }
    // Null and wrong kinds open nothing.
    let query = Query::compile(".[0]").expect("query");
    let mut run = query.run(
        parse(b"null"),
        Limits {
            work: 1,
            ..Limits::default()
        },
    );
    assert!(matches!(run.next(), Some(Ok(Output::Null))));
    assert_eq!(run.remaining_work(), 0);
}

#[test]
fn output_and_input_limits_apply_to_an_index() {
    let data = b"[[1],[2]]";
    let query = Query::compile(".[][0]").expect("query");
    let mut run = query.run(
        parse(data),
        Limits {
            outputs: 1,
            ..Limits::default()
        },
    );
    assert_eq!(run.next().expect("first").expect("ok").raw(), b"1");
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
fn cancellation_while_seeking_is_terminal() {
    let data = format!("[{}1]", "0,".repeat(20_000));
    let input = parse(data.as_bytes());
    let query = Query::compile(".[20000]").expect("query");
    let mut checks = 0;
    let mut run = query.run(input, Limits::default());
    // Allow the branch check and the first child, then cancel in the scan.
    let pulled = run.pull(|| {
        checks += 1;
        checks > 2
    });
    assert!(matches!(pulled, Err(Error::Cancelled)));
    assert_eq!(checks, 3);
    assert!(run.next().is_none());
    let mut run = query.run(input, Limits::default());
    assert_eq!(run.next().expect("last").expect("ok").raw(), b"1");
}

#[test]
fn membership_sees_an_indexed_value() {
    let query = Query::compile(".m[1]").expect("query");
    let cases: [(&[u8], bool); 4] = [
        (br#"{"m":[false,1]}"#, true),
        (br#"{"m":[1,false]}"#, false),
        (br#"{"m":[1]}"#, false),
        (br#"{"m":[0,null]}"#, false),
    ];
    for (data, expected) in cases {
        assert_eq!(
            query.any_truthy(parse(data), Limits::default(), || false),
            Ok(expected),
            "{data:?}"
        );
    }
}

const fn raw(output: Output<'_>) -> Option<&[u8]> {
    match output {
        Output::Source(value) => Some(value.raw()),
        Output::Null => None,
    }
}

#[test]
fn from_the_end_agrees_with_jq() {
    let array: &[u8] = br#" [ 1.0e0 , "\u0032" , [3, [4]] ] "#;
    for (query, expected) in [
        (".[-1]", Some(b"[3, [4]]".as_slice())),
        (".[-3]", Some(b"1.0e0")),
        (".[ -2 ]", Some(br#""\u0032""#)),
        (".[-1][-1][-1]", Some(b"4")),
        // Minus zero is the first element.
        (".[-0]", Some(b"1.0e0")),
        (".[-4]", None),
        (".[-99999999999999999999999]", None),
        (".[-1]?", Some(b"[3, [4]]")),
    ] {
        assert_eq!(outputs(query, array).expect(query), [expected], "{query}");
    }
    assert_eq!(outputs(".[-1]", b"[]").expect("empty"), [None]);
    assert_eq!(outputs(".[-1]", b"null").expect("null"), [None]);
    assert_eq!(
        outputs(".[] | .[-1]?", br#"[[1,2],[],{"0":1}]"#).expect("optional"),
        [Some(b"2".as_slice()), None]
    );
    assert_eq!(
        outputs(".[-1]", b"{}"),
        Err(Error::Type {
            query: 1,
            input: Some(0)
        })
    );
    let data = br#"[ "a" , [ 7 ] ]"#;
    let query = Query::compile(".[-1][-1]").expect("query");
    let Some(Ok(Output::Source(value))) = query.run(parse(data), Limits::default()).next() else {
        panic!("missing element")
    };
    let at = data.iter().position(|&b| b == b'7').expect("seven") as u64;
    assert_eq!(value.span(), at..at + 1);
}

/// One opening within the ring, two beyond it, whether found or missing.
/// The two choices meet at the ring boundary with the same results.
#[test]
fn ring_and_two_pass_charges_are_exact() {
    assert_eq!(RING, 64);
    let data = format!("{:?}", (0..100).collect::<Vec<_>>());
    let data = data.as_bytes();
    let len = data.len();
    for (query, expected, work) in [
        (".[-1]", Some(b"99".as_slice()), 1 + len),
        (".[-64]", Some(b"36"), 1 + len),
        (".[-65]", Some(b"35"), 1 + 2 * len),
        (".[-100]", Some(b"0"), 1 + 2 * len),
        (".[-101]", None, 1 + 2 * len),
        // A position too large for usize finds nothing and is still charged.
        (".[-99999999999999999999999]", None, 1 + 2 * len),
    ] {
        let compiled = Query::compile(query).expect("query");
        let exact = Limits {
            work,
            ..Limits::default()
        };
        let mut run = compiled.run(parse(data), exact);
        assert_eq!(
            raw(run.next().expect(query).expect(query)),
            expected,
            "{query}"
        );
        assert_eq!(run.remaining_work(), 0, "{query}");
        assert!(run.next().is_none());
        let mut run = compiled.run(
            parse(data),
            Limits {
                work: work - 1,
                ..exact
            },
        );
        assert_eq!(
            run.next().expect("cap").expect_err("work"),
            Error::Work,
            "{query}"
        );
        assert!(run.next().is_none());
    }
}

/// Count the checks of an uncancelled run, then cancel at the last one
/// that still precedes publication, in each lookup mode.
#[test]
fn cancellation_in_either_pass_is_terminal() {
    let data = format!("[{}1]", "0,".repeat(20_000));
    let input = parse(data.as_bytes());
    for query in [".[-1]", ".[-20001]"] {
        let query = Query::compile(query).expect("query");
        let mut total = 0;
        let mut run = query.run(input, Limits::default());
        assert!(
            run.pull(|| {
                total += 1;
                false
            })
            .expect("ok")
            .is_some()
        );
        // The final check guards publication. Cancel just before it.
        for stop in [2, total - 1] {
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
}

#[test]
fn membership_sees_a_value_from_the_end() {
    let query = Query::compile(".m[-1]").expect("query");
    let cases: [(&[u8], bool); 4] = [
        (br#"{"m":[false,1]}"#, true),
        (br#"{"m":[1,false]}"#, false),
        (br#"{"m":[]}"#, false),
        (br#"{"m":[1,null]}"#, false),
    ];
    for (data, expected) in cases {
        assert_eq!(
            query.any_truthy(parse(data), Limits::default(), || false),
            Ok(expected),
            "{data:?}"
        );
    }
}
