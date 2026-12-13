use lodestone_jq::{CompileError, Error, Limits, MAX_OPS, MAX_QUERY_BYTES, Output, Query};
use lodestone_json::Value;

const PICK: &str = r#".messages[] | select(.role == "assistant") | .content"#;

fn parse(data: &[u8]) -> Value<'_> {
    Value::parse(data).expect("valid JSON")
}

fn values<'a>(query: &str, data: &'a [u8]) -> Result<Vec<&'a [u8]>, Error> {
    Query::compile(query)
        .expect("valid query")
        .run(parse(data), Limits::default())
        .map(|result| result.map(Output::raw))
        .collect()
}

#[test]
fn decoded_last_key_wins_and_source_spelling_survives() {
    let data = br#"{"messages":[
        {"role":"assistant","content":"wrong","\u0072ole":"user"},
        {"role":"user","\u0072ole":"\u0061ssistant","content":0,"conten\u0074":2.00},
        {"role":"\u0061ssistant","content":"\u0031"},
        {"role":"\\u0061ssistant","content":false}
    ]}"#;
    assert_eq!(
        values(PICK, data).expect("selected"),
        [b"2.00".as_slice(), br#""\u0031""#]
    );
    assert_eq!(
        values(r#"select(.x == "🦀") | .x"#, br#"{"x":"\ud83e\udd80"}"#).expect("unicode"),
        [br#""\ud83e\udd80""#]
    );
}

#[test]
fn suspension_preserves_order_occurrences_absence_and_late_errors() {
    let data = br#" [[],[{"v":1},{"v":1}],[],[{},{"v":null},42,{"v":3}]]"#;
    let query = Query::compile(".[][].v").expect("query");
    let mut run = query.run(parse(data), Limits::default());
    let mut first = None;
    for _ in 0..2 {
        let Some(Ok(Output::Source(value))) = run.next() else {
            panic!("missing hit")
        };
        assert_eq!(value.raw(), b"1");
        assert!(first.is_none_or(|i| i < value.span().start));
        first = Some(value.span().start);
        let range = value.span();
        let at = usize::try_from(range.start).expect("tiny");
        assert_eq!(data[at], b'1');
    }
    assert!(matches!(run.next(), Some(Ok(Output::Null))));
    assert!(matches!(run.next(), Some(Ok(Output::Source(v))) if v.raw() == b"null"));
    let at = data.iter().position(|&b| b == b'4').expect("42") as u64;
    assert_eq!(
        run.next().expect("error").expect_err("type"),
        Error::Type {
            query: 5,
            input: Some(at)
        }
    );
    assert!(run.next().is_none());
    assert!(run.next().is_none());
}

#[test]
fn generator_preserves_prefix_and_can_stop_on_first_result() {
    let data = br#"{"messages":[{"role":"assistant"},{"role":"assistant","content":7},
                  {"role":"assistant","content":"ok"},42,{"role":"assistant","content":"too late"}]}"#;
    let query = Query::compile(PICK).expect("query");
    let input = parse(data);
    let prefix = query
        .run(input, Limits::default())
        .take(3)
        .map(|result| result.expect("prefix").raw())
        .collect::<Vec<_>>();
    assert_eq!(prefix, [b"null".as_slice(), b"7", br#""ok""#]);
    assert!(matches!(
        query.run(input, Limits::default()).nth(3),
        Some(Err(Error::Type { query: 14, .. }))
    ));
    assert_eq!(
        query
            .run(input, Limits::default())
            .next()
            .expect("hit")
            .expect("ok")
            .raw(),
        b"null"
    );
}

#[test]
fn invalid_or_unsupported_never_becomes_an_empty_success() {
    for text in [
        "",
        "|.",
        ". | ",
        ".a.",
        ".x ?",
        ".x[1]",
        "..",
        ".[",
        ".[]foo",
        "select(.x == 1)",
        r#"select(.x == "unterminated)"#,
        r#"select(.x == "\n")"#,
        ".a | select((true,true))",
        ".x | .y, .z",
        ".x | 🦀",
    ] {
        assert!(
            matches!(Query::compile(text), Err(CompileError::Syntax(_))),
            "{text}"
        );
    }
    assert!(Value::parse(br#"{"messages":[],"later":]"#).is_err());
    assert_eq!(
        values(".[]", b" {}"),
        Err(Error::ObjectIteration { query: 1, input: 1 })
    );
    assert_eq!(
        values(".a[]", b"{}"),
        Err(Error::Type {
            query: 2,
            input: None
        })
    );
    assert_eq!(
        values(".[]", b"null"),
        Err(Error::Type {
            query: 1,
            input: Some(0)
        })
    );
    assert_eq!(values(".x.y | .", b"null").expect("null"), [b"null"]);
    assert_eq!(values(".[]", b"[]").expect("empty"), [] as [&[u8]; 0]);
}

#[test]
fn equal_decoded_arrays_can_have_different_work_outcomes() {
    let query = Query::compile(".[]").expect("query");
    let limits = Limits {
        work: 3,
        ..Limits::default()
    };
    let mut compact = query.run(parse(b"[]"), limits);
    let mut spaced = query.run(parse(b"[ ]"), limits);
    assert!(compact.next().is_none());
    assert_eq!(compact.remaining_work(), 0);
    let err = spaced.next().expect("attempt").expect_err("work cap");
    assert_eq!(err, Error::Work);
    assert!(err.is_incomplete());
    assert_eq!(spaced.remaining_work(), 2);
    assert!(spaced.next().is_none());
    for err in [Error::Cancelled, Error::InputBytes, Error::Outputs] {
        assert!(err.is_incomplete());
    }
    assert!(
        !Error::Type {
            query: 0,
            input: None
        }
        .is_incomplete()
    );
}

#[test]
fn exact_and_exhausted_limits() {
    let bytes = b"[0,1]";
    let input = parse(bytes);
    let query = Query::compile(".[]").expect("query");
    let exact = Limits {
        input_bytes: bytes.len(),
        work: bytes.len() + 1,
        outputs: 2,
    };
    assert_eq!(
        query
            .run(input, exact)
            .collect::<Result<Vec<_>, _>>()
            .expect("two")
            .len(),
        2
    );
    for (limits, error) in [
        (
            Limits {
                input_bytes: bytes.len() - 1,
                ..exact
            },
            Error::InputBytes,
        ),
        (
            Limits {
                work: bytes.len(),
                ..exact
            },
            Error::Work,
        ),
        (
            Limits {
                outputs: 0,
                ..exact
            },
            Error::Outputs,
        ),
    ] {
        let mut run = query.run(input, limits);
        assert_eq!(run.next().expect("error").expect_err("limit"), error);
        assert!(run.next().is_none());
    }
    let mut run = query.run(
        input,
        Limits {
            outputs: 1,
            ..exact
        },
    );
    assert_eq!(run.next().expect("hit").expect("ok").raw(), b"0");
    assert!(matches!(run.next(), Some(Err(Error::Outputs))));
    let query = Query::compile(".[] | .x").expect("query");
    let data = br#"[{"x":1},{"x":2}]"#;
    let first = Limits {
        work: 1 + data.len() + 1 + 7,
        ..Limits::default()
    };
    let mut run = query.run(parse(data), first);
    assert_eq!(run.next().expect("first").expect("ok").raw(), b"1");
    assert_eq!(run.remaining_work(), 0);
    assert!(matches!(run.next(), Some(Err(Error::Work))));
}

#[test]
fn bounded_compilation_and_maximum_iterator_depth() {
    let mut text = format!(".{}", " ".repeat(MAX_QUERY_BYTES - 1));
    assert!(Query::compile(&text).is_ok());
    text.push(' ');
    assert!(matches!(
        Query::compile(&text),
        Err(CompileError::QueryBytes)
    ));
    let mut path = format!(".{}", "[]".repeat(MAX_OPS));
    let data = format!("{}true{}", "[".repeat(MAX_OPS), "]".repeat(MAX_OPS));
    assert_eq!(values(&path, data.as_bytes()).expect("deep"), [b"true"]);
    path.push_str("[]");
    assert!(matches!(
        Query::compile(&path),
        Err(CompileError::Operations(_))
    ));
}

#[test]
fn cancellation_during_rejection_is_terminal() {
    let query = Query::compile(PICK).expect("query");
    let input = parse(br#"{"messages":[{}, {}, {}, {}, {}, {}, {}]}"#);
    let mut run = query.run(input, Limits::default());
    let mut checks = 0;
    let result = run.pull(|| {
        checks += 1;
        checks >= 5
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(
        run.pull(|| panic!("polled after cancellation"))
            .expect("finished")
            .is_none()
    );
    assert!(query.run(input, Limits::default()).next().is_none());
}
