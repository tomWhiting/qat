use super::*;

fn field(start: u64, stop: u64, quoted: bool, end: End) -> Field {
    Field {
        span: start..stop,
        quoted,
        end,
    }
}

fn collect(dialect: Dialect, chunks: &[&[u8]]) -> Result<Vec<Field>, Error> {
    let mut scanner = Scanner::new(dialect);
    let mut fields = Vec::new();
    let mut received = 0;
    for mut chunk in chunks.iter().copied() {
        received += chunk.len() as u64;
        while let Some(f) = scanner.next(&mut chunk)? {
            assert_eq!(f.next_offset(), scanner.offset());
            assert_eq!(received - scanner.offset(), chunk.len() as u64);
            fields.push(f);
        }
        assert_eq!(scanner.offset(), received);
    }
    if let Some(f) = scanner.finish()? {
        assert!(f.last());
        assert_eq!(f.next_offset(), received);
        fields.push(f);
    }
    Ok(fields)
}

#[test]
fn source_ranges_survive_every_pair_of_cuts() {
    let expected = [
        field(0, 1, false, End::Delimiter),
        field(2, 11, true, End::Delimiter),
        field(12, 13, false, End::CrLf),
        field(15, 16, false, End::Delimiter),
        field(17, 18, false, End::Delimiter),
        field(19, 20, false, End::Eof),
    ];
    for (dialect, bytes) in [
        (Dialect::Csv, b"a,\"b\r\nc\"\"d\",e\r\nx,y,z"),
        (Dialect::Tsv, b"a\t\"b\r\nc\"\"d\"\te\r\nx\ty\tz"),
    ] {
        for i in 0..=bytes.len() {
            for j in i..=bytes.len() {
                let got = collect(dialect, &[&bytes[..i], &bytes[i..j], &bytes[j..]]);
                assert_eq!(got.expect("valid records"), expected);
            }
        }
    }
}

#[test]
fn decode_preserves_doubled_quote_origin_at_every_cut() {
    let cell = field(2, 11, true, End::Delimiter);
    let bytes = b"b\r\nc\"\"d";
    for cut in 0..=bytes.len() {
        let mut text = Vec::new();
        let mut decoder = cell.decoder();
        let mut quote = None;
        for &chunk in &[&bytes[..cut], &bytes[cut..]] {
            let mut slice = chunk;
            while let Some(part) = decoder.next(&mut slice).expect("unchanged payload") {
                if part.bytes == b"\"" {
                    assert!(quote.replace(part.span.clone()).is_none());
                } else {
                    assert_eq!(part.span.end - part.span.start, part.bytes.len() as u64);
                }
                text.extend_from_slice(part.bytes);
            }
            assert_eq!(slice, b"");
        }
        assert_eq!(decoder.offset(), 10);
        assert!(decoder.done());
        assert_eq!(text, b"b\r\nc\"d");
        assert_eq!(quote, Some(7..9));
    }
}

#[test]
fn scanner_and_decoder_round_trip_opaque_fields_with_adjacent_escapes() {
    let mut data: Vec<u8> = (0..=255).collect();
    data.extend_from_slice(b"\"\"\"");
    let mut input = vec![b'"'];
    for &byte in &data {
        input.push(byte);
        if byte == b'"' {
            input.push(b'"');
        }
    }
    input.extend_from_slice(b"\"\r\n");
    for width in 1..=input.len() {
        let fields =
            collect(Dialect::Csv, &input.chunks(width).collect::<Vec<_>>()).expect("quoted field");
        assert_eq!(fields.len(), 1);
        let mut decoder = fields[0].decoder();
        let mut result = Vec::new();
        let mut start = 1;
        for mut chunk in input[1..].chunks(width) {
            while let Some(part) = decoder.next(&mut chunk).expect("unchanged source") {
                assert_eq!(part.span.start, start);
                let raw_len = if part.bytes == b"\"" {
                    2
                } else {
                    part.bytes.len() as u64
                };
                start += raw_len;
                assert_eq!(part.span.end, start);
                result.extend_from_slice(part.bytes);
            }
        }
        assert!(decoder.done());
        assert_eq!(decoder.offset(), input.len() as u64 - 3);
        assert_eq!(result, data);
    }
}

#[test]
fn preserve_duplicate_headers_empty_fields_and_ragged_rows() {
    let bytes = b"id,id\r\n001,\"a\r\nb\"\n\n,,\"\"\nx,";
    let result = collect(Dialect::Csv, &[bytes]).expect("valid");
    let raw = |f: &Field| {
        &bytes[usize::try_from(f.span.start).expect("start")
            ..usize::try_from(f.span.end).expect("end")]
    };
    let expected: &[&[u8]] = &[
        b"id",
        b"id",
        b"001",
        b"\"a\r\nb\"",
        b"",
        b"",
        b"",
        b"\"\"",
        b"x",
        b"",
    ];
    assert_eq!(result.iter().map(raw).collect::<Vec<_>>(), expected);
    let ends: Vec<_> = result
        .iter()
        .enumerate()
        .filter_map(|(i, f)| f.last().then_some(i))
        .collect();
    assert_eq!(ends, [1, 3, 4, 7, 9]);
    assert_eq!(collect(Dialect::Csv, &[b""]).expect("empty"), []);
    assert_eq!(
        collect(Dialect::Tsv, &[b"\n"]).expect("blank"),
        [field(0, 0, false, End::Lf)]
    );
}

#[test]
fn delimiters_inside_quotes_and_opaque_data() {
    for dialect in [Dialect::Csv, Dialect::Tsv] {
        let bytes = [
            b'"',
            b',',
            b'\t',
            b'\r',
            b'"',
            dialect.separator(),
            0,
            0xff,
            0xf0,
            0x9f,
            0x8c,
            0x8f,
        ];
        let chunks = bytes.chunks(1).collect::<Vec<_>>();
        assert_eq!(
            collect(dialect, &chunks).expect("opaque"),
            [
                field(0, 5, true, End::Delimiter),
                field(6, 12, false, End::Eof)
            ]
        );
    }
}

#[test]
fn error_position_is_independent_of_cuts() {
    use ErrorKind::{AfterQuote, BareCr, QuoteInBareField, Unterminated};
    let cases: &[(&[u8], u64, ErrorKind)] = &[
        (b"a\"b", 1, QuoteInBareField),
        (b"\"a\" x", 3, AfterQuote),
        (b"a,\rb", 2, BareCr),
        (b"\"x\"\r", 3, BareCr),
        (b"\"abc", 4, Unterminated),
        (b"\"\"\"", 3, Unterminated),
        (b"ok\n,\"\r\n", 7, Unterminated),
    ];
    for &(input, offset, kind) in cases {
        for i in 0..=input.len() {
            assert_eq!(
                collect(Dialect::Csv, &[&input[..i], &input[i..]]),
                Err(Error { offset, kind })
            );
        }
    }
}

#[test]
fn failure_does_not_resynchronise_on_a_later_lf() {
    let mut bytes = &b"ok\r\na,\"x\"z\nnext\n"[..];
    let mut scanner = Scanner::new(Dialect::Csv);
    assert_eq!(
        scanner.next(&mut bytes),
        Ok(Some(field(0, 2, false, End::CrLf)))
    );
    assert_eq!(
        scanner.next(&mut bytes),
        Ok(Some(field(4, 5, false, End::Delimiter)))
    );
    let err = scanner
        .next(&mut bytes)
        .expect_err("malformed second field");
    assert_eq!(err.offset, 9);
    assert_eq!(bytes, b"z\nnext\n");
    assert_eq!(scanner.next(&mut bytes), Err(err));
    assert_eq!(bytes, b"z\nnext\n");
    assert_eq!(scanner.finish(), Err(err));
}

#[test]
fn pending_cr_reports_its_own_offset_without_consuming_the_next_byte() {
    let mut scanner = Scanner::at(Dialect::Csv, 40);
    assert_eq!(scanner.next(&mut &b"x\r"[..]), Ok(None));
    let error = Error {
        offset: 41,
        kind: ErrorKind::BareCr,
    };
    assert_eq!(scanner.clone().finish(), Err(error));
    let mut suffix = &b"y\n"[..];
    assert_eq!(scanner.next(&mut suffix), Err(error));
    assert_eq!(scanner.offset(), 42);
    assert_eq!(suffix, b"y\n");
    assert_eq!(scanner.next(&mut &[][..]), Err(error));
    assert_eq!(scanner.finish(), Err(error));
}

#[test]
fn unquoted_payload_uses_absolute_offsets_and_preserves_the_separator() {
    let mut scanner = Scanner::at(Dialect::Tsv, 100);
    let raw = b" 001,\xff\tmore";
    let field = scanner
        .next(&mut &raw[..])
        .expect("valid")
        .expect("first field");
    assert_eq!(field.payload(), 100..106);
    let mut decoder = field.decoder();
    let mut input = &raw[..];
    assert_eq!(
        decoder.next(&mut input),
        Ok(Some(Part {
            bytes: b" 001,\xff",
            span: 100..106
        }))
    );
    assert_eq!(input, b"\tmore");
    assert!(decoder.done());
}

#[test]
fn restart_inside_a_field_keeps_absolute_offsets_and_pending_quotes() {
    let mut scanner = Scanner::at(Dialect::Csv, 42);
    assert_eq!(scanner.next(&mut &b"\"a\""[..]), Ok(None));
    let mut checkpoint = scanner.clone();
    assert_eq!(scanner.next(&mut &b"\"b\"\r"[..]), Ok(None));
    assert_eq!(
        scanner.next(&mut &b"\n"[..]),
        Ok(Some(field(42, 48, true, End::CrLf)))
    );
    assert_eq!(
        checkpoint.next(&mut &b"\n"[..]),
        Ok(Some(field(42, 45, true, End::Lf)))
    );
    assert_eq!(checkpoint.finish(), Ok(None));
}

#[test]
fn overflow_is_reported_before_consuming_the_unaddressable_byte() {
    let mut scanner = Scanner::at(Dialect::Csv, u64::MAX - 2);
    let mut input = &b"a,b"[..];
    let f = scanner.next(&mut input).expect("fits").expect("first");
    assert_eq!(f.next_offset(), u64::MAX);
    assert_eq!(
        scanner.next(&mut input),
        Err(Error {
            offset: u64::MAX,
            kind: ErrorKind::OffsetOverflow
        })
    );
    assert_eq!(input, b"b");
}

#[test]
fn decoder_does_not_consume_following_input() {
    let f = field(0, 4, true, End::Eof);
    let mut cursor = f.decoder();
    assert!(!cursor.done());
    let mut bytes = &b"\"\"\",more"[..];
    let part = cursor.next(&mut bytes).expect("payload").expect("quote");
    assert_eq!(
        part,
        Part {
            bytes: b"\"",
            span: 1..3
        }
    );
    assert_eq!(cursor.next(&mut bytes), Ok(None));
    assert_eq!(bytes, b"\",more");
    for raw in [b"\"x", b"x\""] {
        let mut changed = f.decoder();
        let mut input = &raw[..];
        if raw[0] == b'x' {
            let part = changed
                .next(&mut input)
                .expect("literal")
                .expect("first byte");
            assert_eq!(part.bytes, b"x");
        }
        let e = changed.next(&mut input).expect_err("unmatched quote");
        assert_eq!(e.kind, ErrorKind::UnpairedQuote);
    }
}

#[test]
fn oversized_quoted_field_never_becomes_a_record_boundary() {
    let mut scanner = Scanner::new(Dialect::Tsv);
    let block = [b'\n'; 1 << 14];
    assert_eq!(scanner.next(&mut &b"\""[..]), Ok(None));
    for _ in 0..128 {
        assert_eq!(scanner.next(&mut &block[..]), Ok(None));
    }
    assert_eq!(
        scanner.next(&mut &b"\"\n"[..]),
        Ok(Some(field(0, (1 << 21) + 2, true, End::Lf)))
    );
    assert_eq!(scanner.finish(), Ok(None));
}

#[test]
fn diagnostics_locate_the_offending_byte_even_past_a_cut() {
    let err = collect(Dialect::Csv, &[b"abc\n", b"xyz\r", b"rest"]).expect_err("bare CR");
    assert_eq!(err.to_string(), "CR outside quotes requires LF at byte 7");
}
