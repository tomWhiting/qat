use super::{COUNT, DEPTH, ErrorKind, Expr, class, parse};

fn literal(byte: u8) -> Expr {
    Expr::Byte(class::single(byte))
}

fn check_class(pattern: &[u8], contains: impl Fn(u8) -> bool) {
    let Expr::Byte(mask) = parse(pattern).expect("byte class") else {
        panic!("expected a single byte atom")
    };
    for byte in 0..=u8::MAX {
        let bit = mask[usize::from(byte / 64)] >> (byte % 64);
        assert_eq!(bit & 1 != 0, contains(byte), "{pattern:?} byte {byte}");
    }
}

#[test]
fn byte_masks_cover_the_entire_domain() {
    check_class(b".", |b| b != b'\n');
    check_class(br"\d", |b| b.is_ascii_digit());
    check_class(br"\D", |b| !b.is_ascii_digit());
    check_class(br"\s", |b| b == b' ' || (9..=13).contains(&b));
    check_class(br"\S", |b| b != b' ' && !(9..=13).contains(&b));
    check_class(br"\w", |b| b == b'_' || b.is_ascii_alphanumeric());
    check_class(br"\W", |b| b != b'_' && !b.is_ascii_alphanumeric());
    check_class(br"[^\x00-\xFe]", |b| b == 255);
    check_class(br"[]\d\b-]", |b| matches!(b, b']' | b'0'..=b'9' | 8 | b'-'));
    check_class(br"[\w\W]", |_| true);
    check_class(br"[\0\a\t\n\v\f\r\.]", |b| {
        matches!(b, 0 | 7 | 9..=13 | b'.')
    });
    for byte in 0..=u8::MAX {
        let token = format!(r"\x{byte:02x}");
        assert_eq!(parse(token.as_bytes()).expect("hex"), literal(byte));
    }
}

#[test]
fn concatenation_binds_more_tightly_than_ordered_branches() {
    let expected = Expr::Alt(vec![
        Expr::Seq(vec![Expr::Start, literal(255), Expr::End]),
        Expr::Seq(vec![]),
        Expr::Alt(vec![literal(b'a'), literal(b'b')]),
    ]);
    assert_eq!(parse(b"^\xff$||(?:a|b)"), Ok(expected));
    assert_eq!(parse(br"\A(x)\z"), parse(b"^x$"));
    assert_eq!(parse(b"(?:)"), Ok(Expr::Seq(vec![])));
    assert_eq!(parse(b""), Ok(Expr::Seq(vec![])));
}

#[test]
fn repetition_preserves_counts_and_priority_without_expansion() {
    for (pattern, lo, hi, reluctant) in [
        ("a*", 0, None, false),
        ("a+?", 1, None, true),
        ("a??", 0, Some(1), true),
        ("a{0}", 0, Some(0), false),
        ("a{3,}", 3, None, false),
        ("a{3,4096}?", 3, Some(COUNT), true),
    ] {
        let Expr::Repeat {
            expr,
            min,
            max,
            lazy,
        } = parse(pattern.as_bytes()).expect("valid repeat")
        else {
            panic!("expected a repeat")
        };
        assert_eq!(*expr, literal(b'a'));
        assert_eq!((min, max, lazy), (lo, hi, reluctant));
    }
    assert!(parse(b"((?:|a?)*)+").is_ok());
}

#[test]
fn assertions_keep_their_original_location_and_polarity() {
    for (pattern, left, negated) in [
        ("z(?=(a))", false, false),
        ("z(?!(a))", false, true),
        ("z(?<=(a))", true, false),
        ("z(?<!(a))", true, true),
    ] {
        let Expr::Seq(terms) = parse(pattern.as_bytes()).expect("assertion") else {
            panic!("expected a sequence")
        };
        let Expr::Look {
            expr,
            behind,
            negative,
            span,
        } = &terms[1]
        else {
            panic!("expected lookaround")
        };
        assert_eq!(**expr, literal(b'a'));
        assert_eq!((*behind, *negative), (left, negated));
        assert_eq!(*span, 1..pattern.len());
    }
}

#[test]
fn invalid_patterns_report_offending_bytes() {
    use ErrorKind::{Limit, Syntax, Unsupported};
    for (pattern, kind, span) in [
        ("x)", Syntax, 1..2),
        ("x(a", Syntax, 1..3),
        ("a[", Syntax, 1..2),
        ("[z-a]", Syntax, 1..4),
        (r"[\d-9]", Syntax, 1..5),
        (r"\x", Syntax, 0..2),
        (r"a\xg0", Syntax, 1..4),
        (r"x\", Syntax, 1..2),
        (r"\q", Unsupported, 0..2),
        (r"(a)\1", Unsupported, 3..5),
        (r"\b", Unsupported, 0..2),
        (r"(?i:a)", Unsupported, 0..3),
        (r"(?<name>a)", Unsupported, 0..4),
        (r"(?=((?<!a)))", Unsupported, 4..8),
        (r"[[:alpha:]]", Unsupported, 1..3),
        ("?", Syntax, 0..1),
        ("a**", Syntax, 2..3),
        ("a++", Unsupported, 1..3),
        ("a{3,2}", Syntax, 1..6),
        ("a{,2}", Syntax, 1..3),
        ("a{1", Syntax, 1..3),
        ("a{4097}", Limit, 1..6),
        ("a{3,999999999999999999999999}", Limit, 1..8),
    ] {
        let err = parse(pattern.as_bytes()).expect_err(pattern);
        assert_eq!((err.kind, err.span), (kind, span), "{pattern}");
    }
}

#[test]
fn grouping_limit_applies_before_entering_the_next_group() {
    let at_limit = format!("{}x{}", "(".repeat(DEPTH), ")*".repeat(DEPTH));
    assert!(parse(at_limit.as_bytes()).is_ok());
    let deeper = format!("({at_limit})");
    let err = parse(deeper.as_bytes()).expect_err("depth");
    assert_eq!((err.kind, err.span), (ErrorKind::Limit, DEPTH..DEPTH + 1));
}
