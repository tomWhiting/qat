//! Selections whose name or text is written with JSON escapes or Unicode.
//! Expected outputs were observed with jq 1.7.1.
use lodestone_jq::{CompileError, Error, Limits, Output, Query};
use lodestone_json::Value;

fn parse(data: &[u8]) -> Value<'_> {
    Value::parse(data).expect("valid JSON")
}

fn outputs<'a>(query: &str, data: &'a [u8]) -> Result<Vec<&'a [u8]>, Error> {
    Query::compile(query)
        .expect("valid query")
        .run(parse(data), Limits::default())
        .map(|result| result.map(Output::raw))
        .collect()
}

const ROWS: &[u8] = br#"[{"r":"assistant","c":1},{"r":"\u0061ssistant","c":2},
    {"\u0072":"assistant","c":3},{"r":"b","c":4},{"r":5,"c":5},{"c":6},
    {"r":"line\nbreak","c":7},{"r":"caf\u00e9","c":8},{"r":"\ud83e\udd80","c":9}]"#;

#[test]
fn decoded_text_and_names_select_either_spelling() {
    for (query, expected) in [
        (
            r#".[] | select(.r == "assistant") | .c"#,
            vec![b"1".as_slice(), b"2", b"3"],
        ),
        (
            r#".[] | select(.r == "\u0061ssistant") | .c"#,
            vec![b"1", b"2", b"3"],
        ),
        (
            r#".[] | select(.["r"] == "assistant") | .c"#,
            vec![b"1", b"2", b"3"],
        ),
        (
            r#".[] | select(.["\u0072"] == "\u0061ssistant") | .c"#,
            vec![b"1", b"2", b"3"],
        ),
        (r#".[] | select(.r == "line\nbreak") | .c"#, vec![b"7"]),
        (r#".[] | select(.r == "line\u000abreak") | .c"#, vec![b"7"]),
        (".[] | select(.r == \"caf\u{e9}\") | .c", vec![b"8"]),
        (r#".[] | select(.r == "caf\u00e9") | .c"#, vec![b"8"]),
        (r#".[] | select(.r == "\ud83e\udd80") | .c"#, vec![b"9"]),
        (".[] | select(.r == \"\u{1f980}\") | .c", vec![b"9"]),
        // A number never equals text, even with the same digits.
        (r#".[] | select(.r == "5") | .c"#, vec![]),
        (r#".[] | select(.["r"] == "\u0035") | .c"#, vec![]),
    ] {
        assert_eq!(outputs(query, ROWS).expect(query), expected, "{query}");
    }
}

#[test]
fn wrong_kind_and_provenance_are_unchanged() {
    for text in [
        r#".[] | select(.r == "\u0061")"#,
        r#".[] | select(.r == "a")"#,
    ] {
        assert_eq!(
            outputs(text, br#"[{"r":"a"},5]"#),
            Err(Error::Type {
                query: 6,
                input: Some(11)
            }),
            "{text}"
        );
    }
    let data = br#"[{"r":"\u0061"},{"r":"a"}]"#;
    let query = Query::compile(r#".[] | select(.r == "\u0061")"#).expect("query");
    let spans: Vec<_> = query
        .run(parse(data), Limits::default())
        .map(|r| match r.expect("ok") {
            Output::Source(v) => v.span(),
            Output::Null => panic!("selected a computed null"),
        })
        .collect();
    assert_eq!(spans, [1..15, 16..25]);
}

#[test]
fn malformed_text_and_names_reject_the_whole_query() {
    for (text, at) in [
        (r#"select(.x == "\x")"#, 15),
        (r#"select(.x == "\ud800")"#, 14),
        (r#"select(.x == "a\udc00b")"#, 15),
        ("select(.x == \"a\tb\")", 15),
        (r#"select(.x == "open)"#, 19),
        ("select(.x == 01)", 14),
        (r#"select(.["a"] == 01)"#, 18),
        (r#"select(.["\q"] == "a")"#, 11),
        (r#"select(. "a" == "b")"#, 8),
        (r#"select(.[0] == "a")"#, 9),
        (r#"select(.x == "a"x)"#, 16),
        (r#"select(.["a" == "b")"#, 13),
    ] {
        assert_eq!(
            Query::compile(text).err(),
            Some(CompileError::Syntax(at)),
            "{text}"
        );
    }
}

/// Decoded comparison costs the same as the unescaped path.
#[test]
fn work_matches_the_unescaped_selection() {
    let data = br#"{"r":"a","c":1}"#;
    for text in [
        r#"select(.r == "a") | .c"#,
        r#"select(.r == "\u0061") | .c"#,
        r#"select(.["\u0072"] == "a") | .c"#,
    ] {
        let query = Query::compile(text).expect("query");
        let work = 1 + data.len() + 1 + data.len();
        let exact = Limits {
            work,
            ..Limits::default()
        };
        let mut run = query.run(parse(data), exact);
        assert_eq!(run.next().expect("hit").expect("ok").raw(), b"1", "{text}");
        assert_eq!(run.remaining_work(), 0, "{text}");
        let mut run = query.run(
            parse(data),
            Limits {
                work: work - 1,
                ..exact
            },
        );
        assert_eq!(
            run.next().expect("cap").expect_err("work"),
            Error::Work,
            "{text}"
        );
    }
}

#[test]
fn cancellation_inside_a_long_decoded_comparison_is_terminal() {
    let text = format!(r#"select(.r == "{}") | .c"#, r"\u0061".repeat(600));
    let data = format!(r#"{{"r":"{}","c":1}}"#, "a".repeat(600));
    let input = parse(data.as_bytes());
    let query = Query::compile(&text).expect("query");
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

/// Unescaped quoted names keep the paired walk. Escaped text takes the
/// general path. Membership agrees either way.
#[test]
fn membership_agrees_across_spellings() {
    for text in [
        r#".[] | select(.r == "assistant") | .c"#,
        r#".[] | select(.["r"] == "assistant") | .["c"]"#,
        r#".[] | select(.r == "\u0061ssistant") | .c"#,
        r#".[] | select(.["\u0072"] == "assistant") | .c"#,
    ] {
        let query = Query::compile(text).expect("query");
        for (data, expected) in [
            (
                br#"[{"r":"assistant","c":false},{"r":"\u0061ssistant","c":2}]"#.as_slice(),
                true,
            ),
            (br#"[{"r":"assistant","c":null},{"r":"b","c":1}]"#, false),
            (br#"[{"r":"assistant","c":1,"r":"x"}]"#, false),
            (b"[]", false),
        ] {
            assert_eq!(
                query.any_truthy(parse(data), Limits::default(), || false),
                Ok(expected),
                "{text} on {data:?}"
            );
        }
    }
}
