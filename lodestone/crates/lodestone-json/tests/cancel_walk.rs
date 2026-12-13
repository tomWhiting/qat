//! A checked walk yields the same children as the plain iterator and
//! asks before every call and before each further interval of source.

use lodestone_json::{CHECKPOINT_BYTES, Cancelled, Child, Value};
use std::ops::Range;

type Spans = (Option<Range<u64>>, Range<u64>);

fn spans(child: Child<'_>) -> Spans {
    (child.key.map(Value::span), child.value.span())
}

fn member(raw: &[u8], from: usize, to: usize, colon: Option<usize>) -> Spans {
    let trim = |from: usize, to: usize| {
        let part = &raw[from..to];
        let start = from + part.len() - part.trim_ascii_start().len();
        start as u64..(start + part.trim_ascii().len()) as u64
    };
    colon.map_or_else(
        || (None, trim(from, to)),
        |at| (Some(trim(from, at)), trim(at + 1, to)),
    )
}

/// Knows only quotes, escape pairs, bracket depth and top-level commas.
/// A call owns the bytes up to and including its comma. Each call asks
/// once, then again whenever the next byte or escape pair would not fit.
/// A walk already at the closing bracket makes one final silent call.
fn reference(raw: &[u8]) -> (Vec<Spans>, Vec<usize>) {
    let last = raw.len() - 1;
    let (mut children, mut asks) = (Vec::new(), Vec::new());
    let (mut depth, mut quoted, mut colon) = (0_usize, false, None);
    let (mut from, mut count, mut left) = (1, 1, CHECKPOINT_BYTES);
    let mut i = 1;
    while i < last {
        let unit = if quoted && raw[i] == b'\\' { 2 } else { 1 };
        if unit > left {
            count += 1;
            left = CHECKPOINT_BYTES;
        }
        left -= unit;
        match raw[i] {
            b'"' => quoted = !quoted,
            _ if quoted => (),
            b'[' | b'{' => depth += 1,
            b']' | b'}' => depth -= 1,
            b':' if depth == 0 && colon.is_none() => colon = Some(i),
            b',' if depth == 0 => {
                children.push(member(raw, from, i, colon.take()));
                asks.push(count);
                (from, count, left) = (i + 1, 1, CHECKPOINT_BYTES);
            }
            _ => (),
        }
        i += unit;
    }
    if from == last {
        asks.push(0);
    } else if raw[from..last].iter().all(u8::is_ascii_whitespace) {
        asks.push(count);
    } else {
        children.push(member(raw, from, last, colon));
        asks.extend([count, 0]);
    }
    (children, asks)
}

/// Cancel at the one-based `stop`th check of the whole walk. Report the
/// children produced, the checks made by each call and whether it stopped.
fn checked(value: Value<'_>, stop: usize) -> (Vec<Spans>, Vec<usize>, bool) {
    let mut walk = value.children();
    let (mut seen, mut asks, mut total) = (Vec::new(), Vec::new(), 0);
    loop {
        let before = total;
        let result = walk.next_with(|| {
            assert!(total < stop, "asked again after cancellation");
            total += 1;
            total == stop
        });
        asks.push(total - before);
        match result {
            Ok(Some(child)) => seen.push(spans(child)),
            Ok(None) => return (seen, asks, false),
            Err(Cancelled) => {
                assert_eq!(total, stop);
                let silent = walk.next_with(|| panic!("asked a finished walk"));
                assert!(matches!(silent, Ok(None)));
                assert!(walk.next().is_none());
                return (seen, asks, true);
            }
        }
    }
}

/// Completion agrees with the plain iterator and the reference. Stopping
/// at every check keeps exactly the children of the earlier calls.
fn verify(raw: &[u8]) -> Vec<usize> {
    let value = Value::parse(raw).expect("valid fixture");
    assert_eq!(value.raw(), raw, "fixtures have no outer padding");
    let (children, asks) = reference(raw);
    let plain: Vec<_> = value.children().map(spans).collect();
    assert_eq!(plain, children);
    assert_eq!(
        checked(value, usize::MAX),
        (children.clone(), asks.clone(), false)
    );
    let mut stop = 0;
    for (call, &count) in asks.iter().enumerate() {
        for within in 1..=count {
            stop += 1;
            let mut partial = asks[..call].to_vec();
            partial.push(within);
            assert_eq!(
                checked(value, stop),
                (children[..call].to_vec(), partial, true),
                "stop {stop}"
            );
        }
    }
    asks
}

fn text(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

#[test]
fn every_active_call_asks_first_and_finished_walks_stay_silent() {
    assert_eq!(verify(b"[]"), [0]);
    assert_eq!(verify(b"{}"), [0]);
    assert_eq!(verify(b"[ \t\r\n]"), [1]);
    assert_eq!(verify(b"[1,2,3]"), [1, 1, 1, 0]);
    assert_eq!(
        verify(br#"{ "a" : [ "]" , {"b":"\"}"} ] , "a":-1.5e3,"a\\" : null }"#),
        [1, 1, 1, 0]
    );
    for scalar in [b"7".as_slice(), br#""[1,2]""#, b"null"] {
        let mut walk = Value::parse(scalar).expect("scalar").children();
        let none = walk.next_with(|| panic!("asked about a scalar"));
        assert!(matches!(none, Ok(None)));
    }
    // A padded empty container is scanned once and then remembered.
    let mut walk = Value::parse(b"[  ]").expect("padded").children();
    assert!(matches!(walk.next_with(|| false), Ok(None)));
    assert!(matches!(walk.next_with(|| panic!("asked again")), Ok(None)));
    // Both entry points share one cursor.
    let mut walk = Value::parse(b"[1,2,3]").expect("array").children();
    assert_eq!(walk.next().expect("first").value.raw(), b"1");
    let second = walk
        .next_with(|| false)
        .expect("unstopped")
        .expect("second");
    assert_eq!(second.value.raw(), b"2");
    assert_eq!(walk.next().expect("third").value.raw(), b"3");
}

// Hand-labelled, independent of the reference. One call owns every byte
// between the brackets, so its length alone fixes the number of checks.
#[test]
fn a_full_interval_needs_no_second_check_and_one_more_byte_does() {
    let string = |interior: usize| text(&[b"[\"", &vec![b'a'; interior], b"\"]"]);
    assert_eq!(verify(&string(CHECKPOINT_BYTES - 2)), [1, 0]);
    assert_eq!(verify(&string(CHECKPOINT_BYTES - 1)), [2, 0]);
    assert_eq!(verify(&string(2 * CHECKPOINT_BYTES - 2)), [2, 0]);
    assert_eq!(verify(&string(2 * CHECKPOINT_BYTES - 1)), [3, 0]);
    // An escape pair that straddles the boundary moves the check one byte
    // earlier. The same 8,192 bytes then need a third check.
    let escapes = |pairs: usize| text(&[b"[\"", &b"\\n".repeat(pairs), b"\"]"]);
    assert_eq!(verify(&escapes(CHECKPOINT_BYTES / 2 - 1)), [1, 0]);
    assert_eq!(verify(&escapes(CHECKPOINT_BYTES / 2)), [2, 0]);
    assert_eq!(verify(&escapes(CHECKPOINT_BYTES - 1)), [3, 0]);
}

#[test]
fn checks_arrive_during_one_long_child_of_each_kind() {
    let size = 8 * CHECKPOINT_BYTES;
    let inside = size / CHECKPOINT_BYTES;
    let numbers = b"1,".repeat(size / 2 - 2);
    for giant in [
        text(&[b"\"", &vec![b'x'; size - 2], b"\""]),
        text(&[b"[", &numbers, b"12]"]),
        text(&[b"{\"k\":", &vec![b' '; size - 7], b"0}"]),
    ] {
        assert_eq!(giant.len(), size);
        // The giant and its comma are size + 1 bytes of one call.
        let asks = verify(&text(&[b"[", &giant, b",7]"]));
        assert_eq!(asks, [1 + inside, 1, 0]);
    }
    let key = text(&[b"{\"", &vec![b'k'; size - 2], b"\":0,\"z\":1}"]);
    assert_eq!(verify(&key), [1 + (size + 2) / CHECKPOINT_BYTES, 1, 0]);
    let padding = text(&[b"[", &vec![b'\n'; size], b"]"]);
    assert_eq!(verify(&padding), [1 + (size - 1) / CHECKPOINT_BYTES]);
}

// Put the boundary on every byte of one member, including each half of
// an escape, the colon, the comma and the padding around them.
#[test]
fn the_boundary_can_fall_on_any_byte_of_a_member() {
    let member = br#""k\"\\" : [ "]\\\"" , {"a":[ ]} , -1.5e3 ]  ,"z" : 0 }"#;
    let room = CHECKPOINT_BYTES - member.len() - 2;
    // The first call owns the filler. Each kind must be seen to finish
    // both inside one interval and after a second check.
    let mut first = [[false; 2]; 5];
    for fill in room..=CHECKPOINT_BYTES + 2 {
        let padded = text(&[b"{", &vec![b' '; fill], member]);
        let long_key = text(&[b"{\"", &vec![b'k'; fill], b"\":0,", member]);
        let escaped = text(&[b"{\"s\":\"", &b"\\\\".repeat(fill / 2), b"\",", member]);
        let nested = text(&[b"{\"n\":[", &b"[],".repeat(fill / 3), b"0] ,", member]);
        let after = text(&[b"{\"p\":0", &vec![b'\t'; fill], b",", member]);
        for (kind, raw) in [padded, long_key, escaped, nested, after]
            .iter()
            .enumerate()
        {
            let asks = verify(raw);
            first[kind][asks[0] - 1] = true;
        }
    }
    assert_eq!(first, [[true; 2]; 5]);
}

#[test]
fn paired_lookup_crosses_checkpoints_without_restarting_or_losing_a_child() {
    let keys = ["k", "k"];
    for n in [
        CHECKPOINT_BYTES - 1,
        CHECKPOINT_BYTES,
        CHECKPOINT_BYTES + 1,
        CHECKPOINT_BYTES * 4,
    ] {
        let prefix = r#" [ {"k":0,"\u006b":[{"x":"}]"}]}"#;
        let padding = " ".repeat(n - (prefix.len() - 2) - 1);
        let data = format!("{prefix}{padding}, null,{{}}]");
        let value = Value::parse(data.as_bytes()).expect("valid JSON");
        let mut walk = value.children();
        let mut calls = 0;
        let pair = walk
            .try_pair_with(keys, || {
                calls += 1;
                false
            })
            .expect("uninterrupted")
            .expect("object");
        assert_eq!(calls, n.div_ceil(CHECKPOINT_BYTES));
        assert_eq!(
            pair.object.span(),
            value.children().next().expect("first child").value.span()
        );
        for field in pair.fields {
            assert_eq!(field.expect("last k").raw(), br#"[{"x":"}]"}]"#);
        }
        assert!(
            walk.try_pair_with(keys, || false)
                .expect("uninterrupted")
                .is_none()
        );
        assert_eq!(walk.next().expect("scalar").value.raw(), b"null");
        assert!(
            walk.try_pair_with(keys, || false)
                .expect("uninterrupted")
                .expect("empty object")
                .fields
                .iter()
                .all(Option::is_none)
        );
        assert!(
            walk.try_pair_with(keys, || panic!("end"))
                .expect("end")
                .is_none()
        );
        for stop in 1..=calls {
            let mut walk = value.children();
            let mut seen = 0;
            assert!(matches!(
                walk.try_pair_with(keys, || {
                    seen += 1;
                    seen >= stop
                }),
                Err(Cancelled)
            ));
            assert_eq!(seen, stop);
            assert!(walk.next().is_none());
        }
    }
}

#[test]
fn comparison_spends_only_the_unused_part_of_the_interval() {
    let object = r#"{"k":"x"}"#;
    for left in [2, 3] {
        let padding = " ".repeat(CHECKPOINT_BYTES - object.len() - left);
        let data = format!("[{object}{padding}]");
        let pair = Value::parse(data.as_bytes())
            .expect("valid JSON")
            .children()
            .try_pair_with(["k", "v"], || false)
            .expect("uninterrupted")
            .expect("object");
        let got = pair.first_equals_with("x", || true);
        assert_eq!(got, if left == 3 { Ok(true) } else { Err(Cancelled) });
    }
}
