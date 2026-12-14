//! Public JSON calls at the edges of the accepted ranges.
use lodestone_json::{
    CHECKPOINT_BYTES, Cancelled, Error, Key, KeyOrder, KeyScan, SelectError, Selector, Step,
    TextError, Value, decode_prefix,
};

#[test]
fn padding_quoted_delimiters_and_a_number_fit_one_checked_step() {
    // A single short child needs only the entry check. Cancel a second
    // interval so a stalled cursor fails here instead of spinning.
    let array = Value::parse(br#"[ ["a\"],",7] ]"#).expect("nested array");
    let mut walk = array.children();
    let mut checks = 0;
    let first = walk
        .next_with(|| {
            checks += 1;
            checks > 1
        })
        .expect("one interval")
        .expect("nested child");
    assert_eq!(checks, 1);
    assert_eq!(first.value.raw(), br#"["a\"],",7]"#);
    assert!(matches!(walk.next_with(|| panic!("at end")), Ok(None)));
}

#[test]
fn a_paired_walk_has_no_plain_child_at_the_closing_bracket() {
    let mut walk = Value::parse(b"[{},7]").expect("array").children();
    let pair = walk
        .try_pair_with(["x", "y"], || false)
        .expect("uninterrupted")
        .expect("object");
    assert_eq!(pair.object.span(), 1..3);
    // Ask directly. Collecting a mistaken empty child at the comma
    // or closing bracket can loop forever.
    let second = walk.next().expect("after comma").value;
    assert_eq!(second.span(), 4..5);
    assert_eq!(second.raw(), b"7");
    assert!(walk.next().is_none());
    assert!(matches!(walk.next_with(|| panic!("at end")), Ok(None)));
}

#[test]
fn string_equality_checks_before_each_block_it_reaches() {
    // A second check before block one can mask a missing later check on
    // a two-block match. Fail on the third check, then stop at byte one.
    let mut raw = [b'a'; 2 * CHECKPOINT_BYTES + 3];
    let end = raw.len() - 1;
    raw[0] = b'"';
    raw[end] = b'"';
    let value = Value::parse(&raw).expect("quoted text");
    let all = str::from_utf8(&raw[1..end]).expect("ASCII");
    let mut checks = 0;
    let result = value.equals_str_with(all, || {
        checks += 1;
        checks == 3
    });
    assert_eq!(result, Err(Cancelled));
    assert_eq!(checks, 3);

    checks = 0;
    let mismatch = value.equals_str_with("x", || {
        checks += 1;
        checks == 2
    });
    assert_eq!(mismatch, Ok(false));
    assert_eq!(checks, 1);
}

#[test]
fn a_delimiter_cannot_finish_an_incomplete_token() {
    // The first result uses the budget. A malformed second token still
    // has to fail at the closing bracket, before any spans are released.
    for prefix in [
        "[1,-",
        "[1,2.",
        "[1,2e",
        "[1,2e+",
        "[1,tru",
        r#"[1,"\"#,
        r#"[1,"\u0"#,
    ] {
        let mut scan = Selector::new(&[Step::Each], 1).expect("one step");
        scan.feed(prefix.as_bytes()).expect("incomplete");
        let error = SelectError::Invalid(Error::Syntax(prefix.len() as u64));
        assert_eq!(scan.feed(b"]"), Err(error), "{prefix}");
        assert_eq!(scan.finish(), Err(error));
    }
}

#[test]
fn raw_key_scalars_survive_a_cut_after_each_byte() {
    // Adjacent UTF-8 lead bytes can require different second-byte ranges.
    // Exercise the first and last scalar of each three- and four-byte class.
    let mut key = Key::default();
    for name in [
        "\u{800}",
        "\u{fff}",
        "\u{1000}",
        "\u{cfff}",
        "\u{d000}",
        "\u{d7ff}",
        "\u{e000}",
        "\u{ffff}",
        "\u{10000}",
        "\u{3ffff}",
        "\u{40000}",
        "\u{fffff}",
        "\u{100000}",
        "\u{10ffff}",
    ] {
        key.replace(name).expect("one scalar");
        let mut scan = KeyScan::new(2..3, KeyOrder::First);
        scan.feed(&key, br#"{""#).expect("open");
        for byte in name.as_bytes().chunks(1) {
            scan.feed(&key, byte).expect("valid scalar");
        }
        scan.feed(&key, br#"":0}"#).expect("close");
        assert_eq!(scan.finish(), Ok(Some(2..2 + name.len() as u64)));
    }

    for [lead, bad] in [[0xe0, 0x9f], [0xed, 0xa0], [0xf0, 0x8f], [0xf4, 0x90]] {
        let mut scan = KeyScan::new(2..3, KeyOrder::First);
        scan.feed(&key, &[b'{', b'"', lead]).expect("valid prefix");
        assert_eq!(scan.feed(&key, &[bad]), Err(Error::Syntax(3)));
        assert_eq!(scan.finish(), Err(Error::Syntax(3)));
    }
}

#[test]
fn only_the_high_surrogate_can_still_pair() {
    // The last high surrogate must wait for the rest of the input. The
    // first low one is already settled and retains its source spelling.
    let mut out = [0xff; 12];
    assert_eq!(decode_prefix(br"\uDBFF", true, &mut out), (0, true));
    assert_eq!(decode_prefix(br"\uDc00", true, &mut out[..5]), (0, true));
    assert_eq!(out, [0xff; 12]);
    assert_eq!(decode_prefix(br"\uDc00", true, &mut out[..6]), (6, true));
    assert_eq!(&out[..6], br"\uDc00");

    let pair = br"\uDBFF\uDFFF";
    assert_eq!(decode_prefix(pair, false, &mut out), (4, false));
    assert_eq!(&out[..4], "\u{10ffff}".as_bytes());
    let lows = br"\uDc00\uDFFF";
    assert_eq!(decode_prefix(lows, false, &mut out), (12, false));
    assert_eq!(&out, lows);
}

#[test]
fn an_escape_that_exactly_fits_finishes_or_fails_in_this_interval() {
    let end = CHECKPOINT_BYTES + 1;
    let start = end - 6;
    let mut input = [b'x'; CHECKPOINT_BYTES + 2];
    input[0] = b'"';
    input[end] = b'"';
    let unpaired = Err(TextError::UnpairedSurrogate(start as u64));
    for (escape, expected) in [(br"\u20ac", Ok(true)), (br"\udc00", unpaired)] {
        input[start..end].copy_from_slice(escape);
        let mut decoder = Value::parse(&input).expect("JSON").decoder().expect("text");
        let mut at = 1;
        let result = decoder.advance(|source, bytes| {
            assert_eq!(source.start, at);
            at = source.end;
            if at == end as u64 {
                assert_eq!(source.start, start as u64);
                assert_eq!(bytes, "€".as_bytes());
            }
        });
        assert_eq!(result, expected);
        assert_eq!(at, if result.is_ok() { end } else { start } as u64);
        assert_eq!(decoder.advance(|_, _| panic!("already settled")), expected);
    }
}

#[test]
fn selection_growth_respects_the_remaining_budget() {
    // Test the first allocation separately. Vec::push alone could return
    // the right span while retaining four slots for a one-slot request.
    let mut one = Selector::new(&[], 1).expect("root");
    one.feed(b"true").expect("value");
    let root = one.finish().expect("one span fits");
    assert_eq!(root.len(), 1);
    assert_eq!(root[0], 0..4);
    assert_eq!(root.capacity(), 1);

    // Cross the initial four-span reservation. Capacity is observable
    // on this toolchain, independently of allocator overhead.
    for limit in [usize::MAX, 5, 4] {
        let mut scan = Selector::new(&[Step::Each], limit).expect("one step");
        scan.feed(b"[0,1,2,3,").expect("prefix");
        scan.feed(b"4]").expect("suffix");
        if limit < 5 {
            assert_eq!(scan.finish(), Err(SelectError::OutputLimit));
        } else {
            let hits = scan.finish().expect("five spans fit");
            assert_eq!(hits, [1..2, 3..4, 5..6, 7..8, 9..10]);
            assert!(hits.capacity() <= limit, "{} slots", hits.capacity());
        }
    }
}
