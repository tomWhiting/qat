//! `select(has("key"))`: field presence with a decoded jq string key.
//! Expected outputs and errors were observed with jq 1.7.1 (`jq-1.7.1-apple`).
use lodestone_jq::{CompileError, Error, Limits, Output, Query};
use lodestone_json::Value;
use std::ops::Range;

fn parse(data: &[u8]) -> Value<'_> {
    Value::parse(data).expect("valid JSON")
}

type Located = (Option<Range<u64>>, Vec<u8>);

/// Outputs with their source spans, or the first error.
fn run(query: &str, data: &[u8]) -> Result<Vec<Located>, Error> {
    Query::compile(query)
        .expect("valid query")
        .run(parse(data), Limits::default())
        .map(|result| {
            result.map(|output| match output {
                Output::Source(value) => (Some(value.span()), value.raw().to_vec()),
                Output::Null => (None, b"null".to_vec()),
            })
        })
        .collect()
}

/// Each record of a JSON-lines stream run alone, as a host would.
fn lines(query: &str, records: &[&str]) -> Vec<Result<Vec<Vec<u8>>, Error>> {
    records
        .iter()
        .map(|record| {
            run(query, record.as_bytes()).map(|outputs| {
                outputs
                    .into_iter()
                    .map(|(span, raw)| {
                        assert_eq!(span, Some(0..record.len() as u64), "{record}: whole span");
                        raw
                    })
                    .collect()
            })
        })
        .collect()
}

const RECORDS: &[&str] = &[
    r#"{"decision":null}"#,
    r#"{"decision":false}"#,
    "{}",
    r#"{"x":{"decision":1}}"#,
    r#"{"decision":1,"decision":null}"#,
    r#"{"d\u0065cision":2}"#,
    "null",
    r#"{"decisions":1,"decisio":2}"#,
];

#[test]
fn presence_keeps_explicit_null_and_false_and_drops_absence() {
    for query in [
        r#"select(has("decision"))"#,
        r#"select( has ( "d\u0065cision" ) )"#,
        "select (has(\"decision\"))",
    ] {
        let got = lines(query, RECORDS);
        let expected: Vec<Result<Vec<Vec<u8>>, Error>> = RECORDS
            .iter()
            .enumerate()
            .map(|(i, record)| {
                Ok(if matches!(i, 0 | 1 | 4 | 5) {
                    vec![record.as_bytes().to_vec()]
                } else {
                    vec![]
                })
            })
            .collect();
        assert_eq!(got, expected, "{query}");
    }
}

#[test]
fn duplicates_publish_once_and_projection_takes_the_last_value() {
    let data = br#"[{"a":1,"\u0061":null},{"b":1},{"a":false}]"#;
    assert_eq!(
        run(r#".[] | select(has("a"))"#, data),
        Ok(vec![
            (Some(1..22), br#"{"a":1,"\u0061":null}"#.to_vec()),
            (Some(31..42), br#"{"a":false}"#.to_vec()),
        ])
    );
    assert_eq!(
        run(r#".[] | select(has("a")) | .a"#, data),
        Ok(vec![
            (Some(17..21), b"null".to_vec()),
            (Some(36..41), b"false".to_vec()),
        ])
    );
}

#[test]
fn null_input_and_computed_null_have_no_key() {
    assert_eq!(run(r#"select(has("a"))"#, b"null"), Ok(vec![]));
    assert_eq!(run(r#".missing | select(has("a"))"#, b"{}"), Ok(vec![]));
    assert_eq!(
        run(r#".a | select(has("a"))"#, br#"{"a":null}"#),
        Ok(vec![])
    );
}

#[test]
fn other_kinds_are_type_errors_at_the_selection() {
    for data in [&b"[1]"[..], b"\"s\"", b"1", b"true", b"false"] {
        assert_eq!(
            run(r#" select(has("a"))"#, data),
            Err(Error::Type {
                query: 1,
                input: Some(0)
            }),
            "{}",
            String::from_utf8_lossy(data)
        );
    }
}

#[test]
fn late_type_error_follows_earlier_outputs() {
    let query = Query::compile(r#".[] | select(has("a"))"#).expect("valid query");
    let data = br#"[{"a":1},1,{"a":2}]"#;
    let mut run = query.run(parse(data), Limits::default());
    assert_eq!(
        run.next().map(|r| r.map(Output::raw)),
        Some(Ok(&br#"{"a":1}"#[..]))
    );
    assert_eq!(
        run.next().map(|r| r.map(Output::raw)),
        Some(Err(Error::Type {
            query: 6,
            input: Some(9)
        }))
    );
    assert!(run.next().is_none(), "an error ends the run");
}

#[test]
fn unsupported_forms_stay_refused() {
    for text in [
        "select(has(1))",
        "select(has(.a))",
        "select(has(a))",
        r#"has("a")"#,
        r#".[] | has("a")"#,
        r#"select(has("a"; "b"))"#,
        r#"select(has("a")"#,
        r#"select(has("a")) x"#,
        r#"select(hasx("a"))"#,
        r#"select(has("a") and has("b"))"#,
        r#"select(has("a") | not)"#,
        r#"select(has("\ud800"))"#,
        r#"select(has("a)"#,
    ] {
        assert!(
            matches!(Query::compile(text), Err(CompileError::Syntax(_))),
            "{text}"
        );
    }
}

const KEYS: [&str; 2] = [r#"select(has("a"))"#, r#"select(has("\u0061"))"#];

#[test]
fn exact_work_succeeds_and_one_less_is_refused() {
    for text in KEYS {
        check_work(&Query::compile(text).expect("valid presence query"));
    }
}

fn check_work(query: &Query<'_>) {
    let data = br#"{"z":0,"a":null}"#;
    // One instruction plus the object opened for the lookup.
    let exact = 1 + data.len();
    let limits = Limits {
        work: exact,
        ..Limits::default()
    };
    let mut run = query.run(parse(data), limits);
    assert_eq!(run.next().map(|r| r.map(Output::raw)), Some(Ok(&data[..])));
    assert!(run.next().is_none());
    assert_eq!(run.remaining_work(), 0);

    let mut short = query.run(
        parse(data),
        Limits {
            work: exact - 1,
            ..limits
        },
    );
    assert_eq!(
        short.next().map(|r| r.map(Output::raw)),
        Some(Err(Error::Work))
    );
    assert!(short.next().is_none());

    // Absence pays the same opening and publishes nothing.
    let mut absent = query.run(parse(br#"{"z":0,"b":null}"#), limits);
    assert!(absent.next().is_none());
    assert_eq!(absent.remaining_work(), 0);
}

#[test]
fn cancellation_during_the_member_scan_publishes_nothing() {
    let mut data = b"{".to_vec();
    for i in 0..4096 {
        data.extend_from_slice(format!("\"k{i:05}\":null,").as_bytes());
    }
    data.extend_from_slice(br#""a":null}"#);
    for text in KEYS {
        check_cancellation(&Query::compile(text).expect("valid presence query"), &data);
    }
}

fn check_cancellation(query: &Query<'_>, data: &[u8]) {
    let value = parse(data);
    let mut checks = 0;
    let mut run = query.run(value, Limits::default());
    let first = run.pull(|| {
        checks += 1;
        false
    });
    assert_eq!(first.map(|o| o.map(Output::raw)), Ok(Some(data)));
    // Entry and publish checks plus checkpoints inside the scan.
    assert!(checks >= 2 + data.len() / 4096, "{checks} checks");

    for k in 1..=checks {
        let mut calls = 0;
        let mut run = query.run(value, Limits::default());
        let result = run.pull(|| {
            calls += 1;
            calls >= k
        });
        assert_eq!(
            result.map(|o| o.map(Output::raw)),
            Err(Error::Cancelled),
            "{k}"
        );
        assert_eq!(calls, k, "no check after cancellation at {k}");
        assert_eq!(run.pull(|| false).map(|o| o.map(Output::raw)), Ok(None));
    }
}

#[test]
fn cursor_ends_normally_and_stays_ended() {
    let query = Query::compile(r#".[] | select(has("a"))"#).expect("valid query");
    let data = br#"[{"a":1},{},{"a":null}]"#;
    let mut run = query.run(parse(data), Limits::default());
    let mut seen = Vec::new();
    while let Some(output) = run.pull(|| false).expect("complete run") {
        seen.push(output.raw());
    }
    assert_eq!(seen, [&br#"{"a":1}"#[..], br#"{"a":null}"#]);
    assert_eq!(run.pull(|| false).map(|o| o.map(Output::raw)), Ok(None));

    // A membership caller must stop before the later type error.
    assert_eq!(
        query.any_truthy(parse(br#"[{"a":false},5]"#), Limits::default(), || false),
        Ok(true)
    );
    assert_eq!(
        query.any_truthy(parse(b"[{},null]"), Limits::default(), || false),
        Ok(false)
    );
}
