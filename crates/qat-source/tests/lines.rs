use qat_source::lines::{End, Fragment, Lines};

/// Compare byte coverage, line starts and exclusive ends independently.
fn check(chunks: &[&[u8]], expected: &[(usize, End)]) {
    let mut lines = Lines::default();
    let mut starts = Vec::new();
    let mut ends = Vec::new();
    let mut offset = 0;
    for &chunk in chunks {
        let mut rest = chunk;
        for part in lines.feed(chunk) {
            assert_ne!(part.bytes, b"");
            let (prefix, tail) = rest.split_at(part.bytes.len());
            assert!(std::ptr::eq(part.bytes, prefix));
            rest = tail;
            if part.starts_line {
                starts.push(offset);
            }
            offset += part.bytes.len();
            if part.end != End::Open {
                ends.push((offset, part.end));
            }
        }
        assert_eq!(rest, b"");
    }
    if let Some(part) = lines.finish() {
        assert_eq!(
            part,
            Fragment {
                bytes: b"",
                starts_line: false,
                end: End::Eof
            }
        );
        ends.push((offset, End::Eof));
    }
    assert_eq!(ends, expected);
    assert_eq!(starts.len(), expected.len());
    let mut start = 0;
    for (actual, &(next, _)) in starts.into_iter().zip(expected) {
        assert_eq!(actual, start);
        start = next;
    }
}

#[test]
fn every_pair_of_cuts_including_empty_reads() {
    let data = b"\n\r\na\rb\n\xff\0\r";
    let expected = [(1, End::Lf), (3, End::CrLf), (7, End::Lf), (10, End::Eof)];
    for i in 0..=data.len() {
        for j in i..=data.len() {
            check(&[&data[..i], &data[i..j], &data[j..]], &expected);
        }
    }
}

#[test]
fn no_phantom_line_at_eof() {
    check(&[], &[]);
    check(&[b"", b""], &[]);
    check(&[b"\r", b"", b"\n\n", b""], &[(2, End::CrLf), (3, End::Lf)]);
}

#[test]
fn stopping_early_leaves_unread_bytes_out_of_the_state() {
    let mut lines = Lines::default();
    let first = lines.feed(b"a\nb\r").next().expect("first line");
    assert_eq!(first.bytes, b"a\n");
    let next = lines.feed(b"\n").next().expect("replacement input");
    assert!(next.starts_line);
    assert_eq!(next.end, End::Lf);
    assert_eq!(lines.finish(), None);
}

#[test]
fn a_full_read_does_not_start_a_new_line() {
    let full = [b'x'; 16_384];
    check(&[&full, b"# Title\n"], &[(16_392, End::Lf)]);
    check(&[&full, &full, b""], &[(32_768, End::Eof)]);
    check(&[b"//", &full[2..], b"fn f() {}\n"], &[(16_394, End::Lf)]);
}
