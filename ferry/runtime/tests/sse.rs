//! Event-stream decoding through the public API.

use ferry_rt::{SseDecoder, SseError, SseEvent};

fn event(name: Option<&str>, data: &str) -> SseEvent {
    SseEvent {
        event: name.map(str::to_owned),
        data: data.to_owned(),
        id: None,
        retry: None,
    }
}

/// Feeds the chunks in order, then ends the stream.
fn decode(chunks: &[&[u8]]) -> Result<Vec<SseEvent>, SseError> {
    let mut decoder = SseDecoder::new();
    let mut out = Vec::new();
    for chunk in chunks {
        decoder.feed(chunk, &mut out)?;
    }
    decoder.finish(&mut out)?;
    Ok(out)
}

const STREAM: &[u8] = b"\xEF\xBB\xBF: opening comment\r\n\
event: message_start\r\n\
data: {\"a\":1}\r\n\
\r\n\
:keepalive\n\
data: first\n\
data:second\n\
data:  two spaces\n\
data\n\
\n\
event: ping\r\
\r\
id: 7\r\
retry: 1500\r\
event: delta\r\
data: caf\xC3\xA9 \xF0\x9F\x98\x80\r\
unknown: ignored\r\
\r\
\n\
\n\
event: tail\n\
data: unterminated";

fn expected() -> Vec<SseEvent> {
    vec![
        event(Some("message_start"), "{\"a\":1}"),
        event(None, "first\nsecond\n two spaces\n"),
        event(Some("ping"), ""),
        SseEvent {
            event: Some("delta".to_owned()),
            data: "café 😀".to_owned(),
            id: Some("7".to_owned()),
            retry: Some(1500),
        },
        event(Some("tail"), "unterminated"),
    ]
}

#[test]
fn a_whole_stream_decodes() {
    assert_eq!(decode(&[STREAM]), Ok(expected()));
}

#[test]
fn every_two_way_split_gives_the_same_events() {
    for at in 0..=STREAM.len() {
        let (head, tail) = STREAM.split_at(at);
        assert_eq!(decode(&[head, tail]), Ok(expected()), "split at byte {at}");
    }
}

#[test]
fn byte_at_a_time_gives_the_same_events() {
    let chunks: Vec<&[u8]> = STREAM.chunks(1).collect();
    assert_eq!(decode(&chunks), Ok(expected()));
    let chunks: Vec<&[u8]> = STREAM.chunks(3).collect();
    assert_eq!(decode(&chunks), Ok(expected()));
}

#[test]
fn events_are_delivered_as_soon_as_their_blank_line_arrives() {
    let mut decoder = SseDecoder::new();
    let mut out = Vec::new();
    decoder.feed(b"data: a\n", &mut out).expect("fed");
    assert_eq!(out, []);
    decoder.feed(b"\n", &mut out).expect("fed");
    assert_eq!(out, [event(None, "a")]);
    // A CR ends the blank line at once; the LF that completes it adds nothing.
    decoder.feed(b"data: b\r\n\r", &mut out).expect("fed");
    assert_eq!(out.len(), 2);
    decoder.feed(b"\ndata: c\r\n\r\n", &mut out).expect("fed");
    assert_eq!(out, [event(None, "a"), event(None, "b"), event(None, "c")]);
    decoder.finish(&mut out).expect("finished");
    assert_eq!(out.len(), 3);
}

#[test]
fn field_rules_follow_the_event_stream_grammar() {
    // Only one leading space is stripped; a line without a colon is a field with an empty value.
    assert_eq!(decode(&[b"data:  x\n\n"]), Ok(vec![event(None, " x")]));
    assert_eq!(decode(&[b"data\ndata\n\n"]), Ok(vec![event(None, "\n")]));
    assert_eq!(decode(&[b"data: a: b\n\n"]), Ok(vec![event(None, "a: b")]));
    // Comments and unknown fields alone dispatch nothing, and field names are case-sensitive.
    assert_eq!(decode(&[b": c\n\nfoo: bar\n\nDATA: x\n\n\n\n"]), Ok(vec![]));
    // An id containing NUL and a non-numeric retry are ignored.
    assert_eq!(
        decode(&[b"id: a\0b\nretry: 1s\nretry:\nretry: -1\n\n"]),
        Ok(vec![])
    );
    assert_eq!(
        decode(&[b"id\nretry: 99999999999999999999\nretry: 0010\n\n"]),
        Ok(vec![SseEvent {
            event: None,
            data: String::new(),
            id: Some(String::new()),
            retry: Some(10),
        }])
    );
    // Fields do not leak from one event to the next.
    assert_eq!(
        decode(&[b"event: a\nid: 1\ndata: x\n\ndata: y\n\n"]),
        Ok(vec![
            SseEvent {
                event: Some("a".to_owned()),
                data: "x".to_owned(),
                id: Some("1".to_owned()),
                retry: None,
            },
            event(None, "y"),
        ])
    );
    // The byte order mark is dropped only at the very start of the stream.
    assert_eq!(
        decode(&[b"\xEF\xBB\xBFdata: a\n\n\xEF\xBB\xBFdata: b\n\ndata: c\n\n"]),
        Ok(vec![event(None, "a"), event(None, "c")])
    );
    assert_eq!(decode(&[]), Ok(vec![]));
    assert_eq!(decode(&[b"\n\r\n\r"]), Ok(vec![]));
}

#[test]
fn finish_flushes_and_readies_the_decoder_for_another_stream() {
    let mut decoder = SseDecoder::default();
    let mut out = Vec::new();
    decoder
        .feed(b"event: a\ndata: partial\r", &mut out)
        .expect("fed");
    decoder.finish(&mut out).expect("finished");
    assert_eq!(out, [event(Some("a"), "partial")]);
    // The new stream may open with a byte order mark and an LF that is not half of a CRLF.
    decoder
        .feed(b"\xEF\xBB\xBFdata: b\n\n", &mut out)
        .expect("fed");
    decoder.finish(&mut out).expect("finished");
    assert_eq!(out, [event(Some("a"), "partial"), event(None, "b")]);
}

#[test]
fn invalid_utf8_fails_and_the_failure_is_final() {
    let mut decoder = SseDecoder::new();
    let mut out = Vec::new();
    decoder
        .feed(b"data: ok\n\ndata: \xFF", &mut out)
        .expect("line not yet complete");
    assert_eq!(decoder.feed(b"\n", &mut out), Err(SseError::Utf8));
    assert_eq!(out, [event(None, "ok")]);
    assert_eq!(
        decoder.feed(b"data: later\n\n", &mut out),
        Err(SseError::Utf8)
    );
    assert_eq!(decoder.finish(&mut out), Err(SseError::Utf8));
    assert_eq!(out.len(), 1);
    assert_eq!(decode(&[b"data: \xC3"]), Err(SseError::Utf8));
    assert_eq!(
        SseError::Utf8.to_string(),
        "event stream: line is not valid UTF-8"
    );
}

#[test]
fn the_size_limit_holds_exactly_for_one_line() {
    let payload = "x".repeat(100);
    let stream = format!("data: {payload}\n\n");
    let run = |limit: usize| {
        let mut decoder = SseDecoder::with_limit(limit);
        let mut out = Vec::new();
        for chunk in stream.as_bytes().chunks(9) {
            decoder.feed(chunk, &mut out)?;
        }
        decoder.finish(&mut out)?;
        Ok(out)
    };
    // The line `data: ` plus the payload is 106 bytes.
    assert_eq!(run(106), Ok(vec![event(None, &payload)]));
    assert_eq!(run(105), Err(SseError::TooLarge));
    assert_eq!(run(0), Err(SseError::TooLarge));
    assert_eq!(
        SseError::TooLarge.to_string(),
        "event stream: pending event exceeds the size limit"
    );
}

#[test]
fn the_size_limit_counts_fields_already_collected_for_the_event() {
    // Ten data lines of nine bytes each: 90 bytes of data and 9 joining newlines are held.
    let stream = "data: 123456789\n".repeat(10) + "\n";
    let run = |limit: usize| {
        let mut decoder = SseDecoder::with_limit(limit);
        let mut out = Vec::new();
        decoder.feed(stream.as_bytes(), &mut out)?;
        Ok(out.len())
    };
    // The last line needs its own 15 bytes while 89 are already held.
    assert_eq!(run(104), Ok(1));
    assert_eq!(run(103), Err(SseError::TooLarge));
    // Separate events each start from nothing, so many small events fit a small limit.
    let many = "event: e\ndata: 123456789\n\n".repeat(1000);
    let mut decoder = SseDecoder::with_limit(24);
    let mut out = Vec::new();
    decoder
        .feed(many.as_bytes(), &mut out)
        .expect("each event fits");
    assert_eq!(out.len(), 1000);
    // A stream that never ends a line cannot grow the decoder past the limit.
    let mut decoder = SseDecoder::with_limit(1024);
    let mut failed = false;
    for _ in 0..100 {
        failed = decoder.feed(&[b'x'; 64], &mut out).is_err();
        if failed {
            break;
        }
    }
    assert!(failed);
}
