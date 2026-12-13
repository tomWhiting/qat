use lodestone_json::{
    DEPTH, Error, Key,
    KeyOrder::{self, First, Last},
    KeyScan,
};
use std::ops::Range;

fn cuts(data: &[u8], name: &str, starts: Range<u64>, order: KeyOrder, hit: Option<(u64, u64)>) {
    let mut key = Key::default();
    key.replace(name).expect("short query");
    let hit = hit.map(|(a, b)| a..b);
    for cut in 0..=data.len() {
        let mut scan = KeyScan::new(starts.clone(), order);
        for part in [&data[..cut], &[], &data[cut..]] {
            scan.feed(&key, part).expect("valid");
        }
        assert_eq!(scan.finish().expect("complete"), hit, "cut {cut}");
    }
}

#[test]
fn only_complete_decoded_names_in_source_order() {
    let data = br#"{"id":"id","\u0069d":2}"#;
    cuts(data, "id", 0..23, First, Some((2, 4)));
    cuts(data, "id", 3..23, First, Some((12, 19)));
    cuts(data, "id", 0..23, Last, Some((12, 19)));
    cuts(data, "id", 0..12, Last, Some((2, 4)));
    cuts(data, "id", 3..12, First, None);
    cuts(data, "i", 0..23, First, None);
    let nested = r#"[{"\ud800":0,"":1},{"x":{"\ud83e\udd80":2,"🦀":3}}]"#.as_bytes();
    cuts(nested, "�", 0..60, First, None);
    cuts(nested, "", 0..60, First, Some((14, 14)));
    cuts(nested, "🦀", 0..60, First, Some((26, 38)));
    cuts(nested, "🦀", 0..60, Last, Some((43, 47)));
}

#[test]
fn candidate_never_survives_invalid_or_over_depth_suffix() {
    let mut key = Key::default();
    key.replace("id").expect("short query");
    for (tail, error) in [
        (b"!".as_slice(), Error::Syntax(8)),
        (b",", Error::Syntax(8)),
    ] {
        let mut scan = KeyScan::new(0..20, First);
        scan.feed(&key, br#"{"id":1}"#).expect("initial hit");
        assert_eq!(scan.feed(&key, tail), Err(error));
        assert_eq!(scan.feed(&key, b" "), Err(error));
        assert_eq!(scan.finish(), Err(error));
    }
    let mut scan = KeyScan::new(0..20, Last);
    scan.feed(&key, br#"{"id":1"#).expect("unterminated");
    assert_eq!(scan.finish(), Err(Error::Syntax(7)));
    let mut scan = KeyScan::new(0..20, First);
    scan.feed(&key, br#"{"id":"#).expect("pending value");
    scan.feed(&key, &[b'['; DEPTH - 1]).expect("depth limit");
    let overflow = Error::Depth(DEPTH as u64 + 5);
    assert_eq!(scan.feed(&key, b"["), Err(overflow));
    assert_eq!(scan.finish(), Err(overflow));
}

#[test]
fn retention_releases_a_mismatch_and_pins_a_candidate() {
    let mut key = Key::default();
    key.replace("id").expect("short query");
    let mut scan = KeyScan::new(0..30, First);
    scan.feed(&key, br#"{"\u00"#).expect("partial escape");
    assert_eq!(scan.retain_from(), Some(2));
    scan.feed(&key, br#"61":1,"#).expect("different name");
    assert_eq!(scan.retain_from(), None);
    scan.feed(&key, br#""id":"#).expect("matched key");
    assert_eq!(scan.retain_from(), Some(13));
    scan.feed(&key, br#"1,"id":2}"#)
        .expect("another occurrence");
    assert_eq!(scan.finish(), Ok(Some(13..15)));
}
