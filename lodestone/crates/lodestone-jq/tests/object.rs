//! Object iteration in jq order. Expected outputs were observed with jq
//! 1.7.1: the first occurrence of each decoded name, holding the value of
//! its last occurrence.
use lodestone_jq::{Error, Limits, Output, Query};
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

fn some(values: &[&'static [u8]]) -> Vec<Option<&'static [u8]>> {
    values.iter().copied().map(Some).collect()
}

#[test]
fn first_name_order_with_last_value() {
    for (data, expected) in [
        (br#"{"a":1,"b":2,"a":3}"#.as_slice(), some(&[b"3", b"2"])),
        (
            br#"{"b":1,"a":2,"b":3,"c":4,"a":5}"#,
            some(&[b"3", b"5", b"4"]),
        ),
        (br#"{"a":1,"\u0061":2,"b":3}"#, some(&[b"2", b"3"])),
        // An escaped surrogate pair names the same member as the literal.
        (
            r#"{"\ud83e\udd80":1,"🦀":2.00}"#.as_bytes(),
            some(&[b"2.00"]),
        ),
        // Isolated surrogate escapes stay distinct from any other name.
        (
            br#"{"\ud800":1,"\udc00":2,"\ud800":3}"#,
            some(&[b"3", b"2"]),
        ),
        (br#"{"a":{"x":1},"a":[2]}"#, some(&[b"[2]"])),
        (b" { } ", some(&[])),
        (br#"{"x":null}"#, some(&[b"null"])),
    ] {
        assert_eq!(outputs(".[]", data).expect("iterate"), expected, "{data:?}");
    }
    assert_eq!(
        outputs(".[] | .[]", br#"{"p":{"z":1,"y":2},"q":[3]}"#).expect("nested"),
        some(&[b"1", b"2", b"3"])
    );
    assert_eq!(
        outputs(".[]?", br#"{"a":1,"b":2}"#).expect("optional"),
        some(&[b"1", b"2"])
    );
    assert_eq!(
        outputs(".[][]?", br#"[[1],2,{"a":3}]"#).expect("mixed"),
        some(&[b"1", b"3"])
    );
}

#[test]
fn provenance_is_the_last_duplicate() {
    let data = br#"{"k":1,"other":2,"\u006b":3}"#;
    let query = Query::compile(".[]").expect("query");
    let Some(Ok(Output::Source(value))) = query.run(parse(data), Limits::default()).next() else {
        panic!("missing member")
    };
    let at = data.iter().rposition(|&b| b == b'3').expect("three") as u64;
    assert_eq!(value.span(), at..at + 1);
}

/// One unit for the instruction, the opening, then one full rescan per
/// member whether it produces a value or is a later duplicate.
#[test]
fn work_is_one_opening_plus_one_rescan_per_member() {
    // The last column counts values produced before one unit runs out.
    for (data, members, outputs, short) in [
        (br#"{"b":1,"a":2,"b":3,"c":4,"a":5}"#.as_slice(), 5, 3, 3),
        (br#"{"a":1}"#, 1, 1, 0),
        (b"{}", 0, 0, 0),
    ] {
        let len = data.len();
        let work = 1 + len * (1 + members);
        let query = Query::compile(".[]").expect("query");
        let mut run = query.run(
            parse(data),
            Limits {
                work,
                ..Limits::default()
            },
        );
        assert_eq!(run.by_ref().take(outputs + 1).count(), outputs, "{data:?}");
        assert_eq!(run.remaining_work(), 0, "{data:?}");
        let mut run = query.run(
            parse(data),
            Limits {
                work: work - 1,
                ..Limits::default()
            },
        );
        let all: Vec<_> = run.by_ref().collect();
        assert!(matches!(all.last(), Some(Err(Error::Work))), "{data:?}");
        assert_eq!(all.len(), short + 1, "{data:?}");
    }
}

#[test]
fn output_and_input_limits_apply() {
    let data = br#"{"a":1,"b":2}"#;
    let query = Query::compile(".[]").expect("query");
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

/// Long names that agree only once decoded, compared and cancelled in
/// bounded intervals.
#[test]
fn long_escaped_duplicates_and_cancellation_in_a_rescan() {
    let escaped = "\\u0061".repeat(3_000);
    let plain = "a".repeat(3_000);
    let data = format!(r#"{{"{escaped}":1,"b":2,"{plain}":3}}"#);
    let input = parse(data.as_bytes());
    let query = Query::compile(".[]").expect("query");
    let all: Vec<_> = query
        .run(input, Limits::default())
        .map(|r| r.map(Output::raw))
        .collect::<Result<_, _>>()
        .expect("iterate");
    assert_eq!(all, [b"3".as_slice(), b"2"]);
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
    // A long comparison makes several checks. Stop at each point in turn.
    assert!(total > 8, "{total} checks");
    for stop in 2..total {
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

/// The paired walk must not see a duplicate member that jq would hide.
#[test]
fn membership_over_objects_uses_the_deduplicated_members() {
    let query = Query::compile(r#".[] | select(.r == "a") | .c"#).expect("query");
    for (data, expected) in [
        (
            br#"{"x":{"r":"a","c":1},"x":{"r":"b","c":1}}"#.as_slice(),
            false,
        ),
        (br#"{"x":{"r":"b","c":1},"x":{"r":"a","c":1}}"#, true),
        (br#"{"x":{"r":"a","c":false},"y":{"r":"a","c":2}}"#, true),
        (b"{}", false),
    ] {
        assert_eq!(
            query.any_truthy(parse(data), Limits::default(), || false),
            Ok(expected),
            "{data:?}"
        );
        let listed = outputs(r#".[] | select(.r == "a") | .c"#, data).expect("list");
        assert_eq!(
            listed
                .iter()
                .any(|o| !matches!(o, None | Some(b"null" | b"false"))),
            expected,
            "{data:?}"
        );
    }
}
