//! Cross-library contract. The host owns the distinction between a record
//! predicate and a stage yielding one source span per decoded occurrence.
use lodestone_json::{Selector, Step, Value};
use lodestone_regex::{Order, Progress, Regex};
use std::ops::Range;

fn decoded(token: Value<'_>) -> Vec<u8> {
    let mut input = Vec::new();
    token
        .decode(|_, bytes| input.extend_from_slice(bytes))
        .expect("decodable string");
    input
}

fn matches(re: &Regex, token: Value<'_>) -> Vec<(Range<usize>, Range<u64>)> {
    let input = decoded(token);
    let mut out = Vec::new();
    let mut start = 0;
    while start <= input.len() {
        let mut stream = re.stream(Order::Forward, start..=input.len());
        let offset = stream.next_offset();
        match stream
            .feed(offset, &input[offset..], true, 4096)
            .expect("contiguous")
        {
            Progress::Hit(hit) => {
                start = hit.start + 1;
                let source = token.source_span(hit.clone()).expect("exact source");
                out.push((hit, source));
            }
            Progress::Miss => break,
            other => panic!("expected settled answer, got {other:?}"),
        }
    }
    out
}

#[test]
fn occurrences_and_record_predicates_have_different_cardinalities() {
    let re = Regex::new(br"(?<=id=)[0-9]{4}(?=;)").expect("fixed assertions");
    let token = Value::parse(br#""id=9021;id=\u0039021;""#).expect("two IDs");
    let hits = matches(&re, token);
    assert_eq!(hits, [(3..7, 4..8), (11..15, 12..21)]);
    let miss = Value::parse(br#""id=902;""#).expect("short ID");
    let retained = [miss, token]
        .into_iter()
        .filter(|v| !matches(&re, *v).is_empty())
        .map(Value::raw)
        .collect::<Vec<_>>();
    assert_eq!(retained, [token.raw()]);
    let escaped = Value::parse(br#""id=\u0039021;""#).expect("escaped only");
    assert_eq!(re.find(escaped.raw()), None);
    assert_eq!(matches(&re, escaped), [(3..7, 4..13)]);
}

// Compare the two policies through separate paths. A record predicate
// needs one successful search. A producer must preserve every original
// span, even if two matches decode to the same text.
#[test]
fn select_the_field_then_decode_exactly_once() {
    let predicate = Regex::new(br"id=[0-9]{4};").expect("record predicate");
    let digits = Regex::new(br"(?<=id=)[0-9]{4}(?=;)").expect("occurrence");
    for (raw, keep, spans) in [
        (
            br#"{"content":"id=9021;id=\u0039021;"}"#.as_slice(),
            true,
            vec![(3..7, 15..19), (11..15, 23..32)],
        ),
        (
            br#"{"content":"id=\u0039021;"}"#,
            true,
            vec![(3..7, 15..24)],
        ),
        (br#"{"content":"id=\\u0039021;"}"#, false, vec![]),
        (br#"{"other":"id=9021;"}"#, false, vec![]),
        (
            br#"{"other":"id=9021;","content":"id=902;"}"#,
            false,
            vec![],
        ),
    ] {
        let record = Value::parse(raw).expect("object");
        let retained = record
            .children()
            .filter(|c| c.key.is_some_and(|k| k.equals_str("content")))
            .any(|c| predicate.find(&decoded(c.value)).is_some());
        assert_eq!(retained, keep, "{raw:?}");

        let mut selected = Selector::new(&[Step::Key("content")], 1).expect("one field");
        for part in raw.chunks(3) {
            selected.feed(part).expect("chunk");
        }
        let fields = selected.finish().expect("valid record");
        let hits: Vec<_> = record
            .children()
            .filter(|c| fields.contains(&c.value.span()))
            .flat_map(|c| matches(&digits, c.value))
            .collect();
        assert_eq!(hits, spans, "{raw:?}");
    }
}

// Walk the same validated objects directly. Keep source positions separate
// from decoded values, including equal occurrences in distinct messages.
#[test]
fn jq_and_direct_walk_agree_through_a_late_error() {
    use lodestone_jq::{Error, Limits, Output, Query};

    let query =
        Query::compile(r#".messages[] | select(.role == "assistant") | .content"#).expect("filter");
    let re = Regex::new(br"(?<=id=)[0-9]{4}(?=;)").expect("fixed assertions");
    let raw = br#"{"messages":[
        {"role":"assistant","content":"id=0001;","\u0072ole":"user"},
        {"role":"assistant","content":"id=0002;","con\u0074ent":"id=9021;id=\u0039021;"},
        {"role":"assistant"},
        {"role":"\u0061ssistant","content":"id=9021;"},
        42,
        {"role":"assistant","content":"id=0003;"}
    ]}"#;
    let value = Value::parse(raw).expect("record");
    let messages = value.children().next().expect("messages").value;
    let mut direct = Vec::new();
    for message in messages.children().map(|c| c.value) {
        if message.raw()[0] != b'{' {
            direct.push(Err(message.span().start));
            break;
        }
        let mut role = None;
        let mut text = None;
        for child in message.children() {
            match decoded(child.key.expect("object")).as_slice() {
                b"role" => role = Some(decoded(child.value)),
                b"content" => text = Some(child.value),
                _ => (),
            }
        }
        if role.as_deref() == Some(b"assistant".as_slice()) {
            direct.push(Ok(text.map(|v| (v.span(), matches(&re, v)))));
        }
    }
    assert_eq!(direct.len(), 4);
    assert!(matches!(&direct[0], Ok(Some((_, hits))) if hits.len() == 2));
    assert!(matches!(&direct[1], Ok(None)));
    assert!(matches!(&direct[2], Ok(Some((_, hits))) if hits.len() == 1));
    assert!(direct[3].is_err());

    compare_pipeline(&query, &re, raw, &direct);
    let mut cursor = query.run(value, Limits::default());
    for expected in direct {
        let actual = match cursor.next().expect("next result") {
            Ok(Output::Source(v)) => Ok(Some((v.span(), matches(&re, v)))),
            Ok(Output::Null) => Ok(None),
            Err(Error::Type {
                input: Some(at), ..
            }) => Err(at),
            Err(other) => panic!("unexpected error {other:?}"),
        };
        assert_eq!(actual, expected);
    }
    assert!(cursor.next().is_none());
}

type Direct = Result<Option<(Range<u64>, Vec<(Range<usize>, Range<u64>)>)>, u64>;

fn compare_pipeline(query: &lodestone_jq::Query<'_>, regex: &Regex, raw: &[u8], trace: &[Direct]) {
    let plan = host::plan(query, regex, 8).expect("pipeline");
    let input = [Ok(raw), Ok(b"bad next record".as_slice())];
    for grant in [UNIT, LARGE] {
        let mut run = plan.run(&input, CAPS);
        let mut ordinal = 0;
        let mut next = || loop {
            match run.pull(grant, || false) {
                Ok(Pull::Yield) => (),
                row => break row,
            }
        };
        for row in trace {
            match row {
                Ok(Some((_, hits))) => {
                    for (decoded, source) in hits {
                        let value = host::Hit {
                            decoded: decoded.clone(),
                            source: source.clone(),
                        };
                        assert_eq!(
                            next(),
                            Ok(Pull::Output {
                                record: 0,
                                ordinal,
                                value
                            })
                        );
                        ordinal += 1;
                    }
                }
                Ok(None) => (),
                Err(at) => {
                    let e = next().expect_err("error after prefix");
                    assert_eq!((e.stage, e.record, e.ordinal), (1, 0, ordinal));
                    assert!(matches!(e.failure,Failure::Host(host::Fault::Filter(
                        lodestone_jq::Error::Type{input:Some(pos),..}
                    )) if pos==*at));
                    assert_eq!(next(), Ok(Pull::Closed));
                }
            }
        }
        assert_eq!(run.reads(), 1);
    }
}

#[path = "../examples/pipeline/host.rs"]
mod host;

use lodestone_pipeline::{Failure, Limits as Caps, Step as Pull};
use std::num::NonZeroUsize;

const CAPS: Caps = Caps {
    work: 1024,
    outputs: 8,
};
const UNIT: NonZeroUsize = NonZeroUsize::MIN;
const LARGE: NonZeroUsize = NonZeroUsize::MAX;

#[test]
fn page_between_equal_hits_and_stop_before_a_bad_record() {
    let query = lodestone_jq::Query::compile(".content").expect("field");
    let regex = Regex::new(br"(?<=id=)[0-9]{4}(?=;)").expect("digits");
    let plan = host::plan(&query, &regex, 2).expect("typed plan");
    let input = [
        Ok(br#"{"content":"id=\\u0039021;"}"#.as_slice()),
        Ok(br#"{"other":"id=9021;"}"#),
        Ok(br#"{"content":"id=9021;id=\u0039021;"}"#),
        Ok(b"invalid"),
    ];
    let mut reference = None;
    for grant in [UNIT, LARGE] {
        let mut run = plan.run(&input, CAPS);
        let mut charges = Vec::new();
        for (ordinal, (decoded, source)) in
            [(3..7, 15..19), (11..15, 23..32)].into_iter().enumerate()
        {
            loop {
                match run.pull(grant, || false).expect("demand") {
                    Pull::Yield => (),
                    row => {
                        assert_eq!(
                            row,
                            Pull::Output {
                                record: 2,
                                ordinal,
                                value: host::Hit { decoded, source }
                            }
                        );
                        break;
                    }
                }
            }
            assert_eq!(run.reads(), 3);
            charges.push(run.remaining());
        }
        assert_eq!(run.passed(), [3, 3, 2, 2]);
        assert_eq!(run.pull(grant, || panic!()), Ok(Pull::Limit(3)));
        assert_eq!(run.reads(), 3);
        assert_eq!(reference.get_or_insert_with(|| charges.clone()), &charges);
    }
}

#[test]
fn broken_sibling_type_and_safety_stops_are_distinct() {
    let query = lodestone_jq::Query::compile(".content").expect("field");
    let regex = Regex::new(b"x").expect("byte");
    let large = format!(
        r#"{{"content":"{}"}}"#,
        "x".repeat(lodestone_jq::Limits::default().input_bytes)
    );
    let plan = host::plan(&query, &regex, 8).expect("plan");
    for (raw, stage, fault, incomplete) in [
        (
            br#"{"content":"x"}!"#.as_slice(),
            1,
            host::Fault::Json(lodestone_json::ParseError::Invalid(
                lodestone_json::Error::Syntax(15),
            )),
            false,
        ),
        (
            br#"{"content":null}"#,
            2,
            host::Fault::Text(lodestone_json::TextError::NotString),
            false,
        ),
        (large.as_bytes(), 1, host::Fault::RecordBytes, true),
    ] {
        let input = [Ok(raw), Ok(b"{}")];
        let mut run = plan.run(&input, CAPS);
        let err = run.pull(LARGE, || false).expect_err("refuse");
        assert_eq!(
            (err.stage, err.record, err.failure),
            (stage, 0, Failure::Host(fault))
        );
        assert_eq!(
            err.failure.is_incomplete(host::Fault::is_incomplete),
            incomplete
        );
        assert_eq!(run.pull(LARGE, || panic!()), Ok(Pull::Closed));
        assert_eq!(run.reads(), 1);
    }
}

#[test]
fn resume_inside_matching_and_visit_empty_end_once() {
    let query = lodestone_jq::Query::compile(".").expect("identity");
    let regex = Regex::new(b"$").expect("end");
    let text = format!(r#""{}""#, "x".repeat(4094));
    let plan = host::plan(&query, &regex, 8).expect("plan");
    let input = [Ok(text.as_bytes())];
    let mut run = plan.run(&input, CAPS);
    let mut pauses = 0;
    let hit = loop {
        match run.pull(UNIT, || false).expect("grant") {
            Pull::Yield => pauses += usize::from(run.passed() == [1, 1, 0, 0]),
            row => break row,
        }
    };
    assert_eq!(
        hit,
        Pull::Output {
            record: 0,
            ordinal: 0,
            value: host::Hit {
                decoded: 4094..4094,
                source: 4095..4095
            }
        }
    );
    assert!(pauses > 2);
    assert_eq!(run.passed(), [1, 1, 1, 1]);
    assert_eq!(run.pull(LARGE, || false), Ok(Pull::End));
}

#[test]
fn escaped_hit_crosses_decode_intervals_without_losing_source_spelling() {
    let padding = "x".repeat(lodestone_json::CHECKPOINT_BYTES - 5);
    let text = format!(r#""{padding}id=90\u00321;{padding}id=\u0039021;""#);
    let input = [Ok(text.as_bytes())];
    let query = lodestone_jq::Query::compile(".").expect("identity");
    let regex = Regex::new(br"(?<=id=)[0-9]{4}(?=;)").expect("digits");
    let plan = host::plan(&query, &regex, 8).expect("plan");
    let mut run = plan.run(&input, CAPS);
    let raw = Value::parse(text.as_bytes()).expect("string");
    for (ordinal, start) in [padding.len() + 3, 2 * padding.len() + 11]
        .into_iter()
        .enumerate()
    {
        let decoded = start..start + 4;
        let source = raw.source_span(decoded.clone()).expect("exact boundaries");
        let value = host::Hit { decoded, source };
        assert_eq!(
            run.pull(LARGE, || false),
            Ok(Pull::Output {
                record: 0,
                ordinal,
                value
            })
        );
    }
    assert_eq!(run.pull(LARGE, || false), Ok(Pull::End));
}

#[test]
fn no_partial_spelling_or_unvalidated_prefix() {
    let query = lodestone_jq::Query::compile(".").expect("identity");
    let regex = Regex::new(b".").expect("one byte");
    let late = format!(
        r#""{}\ud800""#,
        "a".repeat(lodestone_json::CHECKPOINT_BYTES)
    );
    let plan = host::plan(&query, &regex, 1).expect("plan");
    for (raw, cause) in [
        (
            br#""\u00e9""#.as_slice(),
            lodestone_json::TextError::SplitEscape(1),
        ),
        (
            late.as_bytes(),
            lodestone_json::TextError::UnpairedSurrogate(4097),
        ),
    ] {
        let input = [Ok(raw)];
        let mut run = plan.run(&input, CAPS);
        let err = run.pull(LARGE, || false).expect_err("no exact result");
        assert_eq!(err.failure, Failure::Host(host::Fault::Text(cause)));
        assert_eq!(err.ordinal, 0);
    }
}
