use lodestone_json::{Field, FieldScanner};

#[test]
#[expect(
    clippy::disallowed_types,
    reason = "collect a small fixed fixture for comparison at each read size"
)]
fn every_cut_matches_the_complete_fields() {
    let input = r#"{"t\u0065xt":"λ🪶\uD83C\uDF89\uD800","nested":{"text":"skip"},"end":"","n":3}"#
        .as_bytes();
    let expected = [
        (Field::Name, "text"),
        (Field::Text, "λ🪶🎉\\uD800"),
        (Field::Name, "nested"),
        (Field::Name, "end"),
        (Field::Text, ""),
        (Field::Name, "n"),
    ];
    for size in 1..=input.len() {
        let mut scanner = FieldScanner::default();
        let mut result = String::new();
        let mut index = 0;
        for chunk in input.chunks(size) {
            scanner
                .feed(chunk, |field, bytes, last| {
                    assert_eq!(field, expected[index].0);
                    result.push_str(std::str::from_utf8(bytes).expect("whole scalar"));
                    if last {
                        assert_eq!(result, expected[index].1);
                        index += 1;
                        result.clear();
                    }
                })
                .expect("feed");
        }
        scanner.finish().expect("complete");
        assert_eq!(index, expected.len());
    }
}

#[test]
fn invalid_suffix_rejects_provisional_text() {
    let mut s = FieldScanner::default();
    s.feed(br#"{"text":"early""#, |_, _, _| {}).expect("prefix");
    assert!(s.finish().is_err());
    let mut s = FieldScanner::default();
    assert!(s.feed(br#"{"text":"early",!}"#, |_, _, _| {}).is_err());
}
