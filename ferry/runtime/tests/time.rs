//! `Timestamp` against values `new Date(ms).toISOString()` gives in Node.

use ferry_rt::{MAX_MILLIS, Timestamp};

const KNOWN: &[(i64, &str)] = &[
    (0, "1970-01-01T00:00:00.000Z"),
    (-1, "1969-12-31T23:59:59.999Z"),
    (978_307_200_000, "2001-01-01T00:00:00.000Z"),
    (951_782_400_000, "2000-02-29T00:00:00.000Z"),
    (4_107_542_399_999, "2100-02-28T23:59:59.999Z"),
    (4_107_542_400_000, "2100-03-01T00:00:00.000Z"),
    (1_797_757_200_000, "2026-12-20T09:00:00.000Z"),
    (253_402_300_799_999, "9999-12-31T23:59:59.999Z"),
    (253_402_300_800_000, "+010000-01-01T00:00:00.000Z"),
    (-62_167_219_200_000, "0000-01-01T00:00:00.000Z"),
    (-62_167_219_200_001, "-000001-12-31T23:59:59.999Z"),
    (MAX_MILLIS, "+275760-09-13T00:00:00.000Z"),
    (-MAX_MILLIS, "-271821-04-20T00:00:00.000Z"),
];

#[test]
fn text_matches_to_iso_string_and_reads_back() {
    for (millis, text) in KNOWN {
        let stamp = Timestamp::from_millis(*millis).expect("in range");
        assert_eq!(stamp.to_text(), *text);
        assert_eq!(Timestamp::parse(text), Some(stamp), "{text}");
    }
}

#[test]
fn every_day_boundary_across_four_centuries_round_trips() {
    let day = 86_400_000;
    for n in -80_000..80_000_i64 {
        let stamp = Timestamp::from_millis(n * day - 1).expect("in range");
        assert_eq!(Timestamp::parse(&stamp.to_text()), Some(stamp));
    }
}

#[test]
fn instants_a_date_cannot_hold_are_refused() {
    assert_eq!(Timestamp::from_millis(MAX_MILLIS + 1), None);
    assert_eq!(Timestamp::from_millis(-MAX_MILLIS - 1), None);
    assert_eq!(Timestamp::parse("+275760-09-13T00:00:00.001Z"), None);
}

#[test]
fn other_spellings_are_refused() {
    for text in [
        "",
        "2001-01-01",
        "2001-01-01T00:00:00Z",
        "2001-01-01T00:00:00.000",
        "2001-01-01T00:00:00.000+00:00",
        "2001-01-01 00:00:00.000Z",
        "2001-02-30T00:00:00.000Z",
        "2001-13-01T00:00:00.000Z",
        "2001-01-01T24:00:00.000Z",
        "2001-01-01T00:60:00.000Z",
        "2001-01-01T00:00:60.000Z",
        "+002001-01-01T00:00:00.000Z",
        "-000000-01-01T00:00:00.000Z",
        "2001-01-01T00:00:00.00+Z",
        "2001-01-01T00:00:00.000Zé",
    ] {
        assert_eq!(Timestamp::parse(text), None, "{text:?}");
    }
}
