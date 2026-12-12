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
