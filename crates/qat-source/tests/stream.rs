//! Independent byte and boundary checks, including lookahead replay.

use std::io::{self, Read};

use qat_source::lines::End;
use qat_source::stream::{Windows, read};

struct Chunks<'a> {
    bytes: &'a [u8],
    limit: usize,
    interrupt: bool,
}

impl Read for Chunks<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.interrupt = !self.interrupt;
        if self.interrupt {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = self.limit.min(buf.len());
        self.bytes.read(&mut buf[..n])
    }
}

#[test]
fn read_and_replay_boundaries_do_not_change_lines() {
    let bytes = b"a\n1234567\r\n\n0123456789abcdef\nlast";
    for width in 1..=bytes.len() {
        for limit in 1..=width {
            for deferred in [0, width - 1] {
                let mut input = Chunks {
                    bytes,
                    limit,
                    interrupt: false,
                };
                let mut buf = vec![0; width];
                let len = read(&mut input, &mut buf).expect("read head");
                let mut windows = Windows::new(&mut buf, len).expect("window");
                let mut got = Vec::new();
                let mut starts = Vec::new();
                let mut ends = Vec::new();
                while windows
                    .visit(&mut input, |part| {
                        if part.starts_line {
                            starts.push(got.len());
                        }
                        let used = if part.end == End::Open {
                            assert_eq!(part.bytes.len(), width);
                            width - deferred
                        } else {
                            part.bytes.len()
                        };
                        got.extend_from_slice(&part.bytes[..used]);
                        if part.end != End::Open {
                            ends.push((got.len(), part.end));
                        }
                        Ok(used)
                    })
                    .expect("consume lines")
                {}
                assert_eq!(got, bytes);
                assert_eq!(starts, [0, 2, 11, 12, 29]);
                assert_eq!(
                    ends,
                    [
                        (2, End::Lf),
                        (11, End::CrLf),
                        (12, End::Lf),
                        (29, End::Lf),
                        (33, End::Eof)
                    ]
                );
            }
        }
    }
}

#[test]
fn a_failed_consumer_stops_before_the_next_line_or_read() {
    let mut buf = *b"a\nb\n";
    let mut input = b"unread".as_slice();
    let mut calls = 0;
    let error = Windows::new(&mut buf, 4)
        .expect("window")
        .visit(&mut input, |_| {
            calls += 1;
            Err(io::ErrorKind::BrokenPipe.into())
        })
        .expect_err("consumer error");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(calls, 1);
    assert_eq!(input, b"unread");
}

#[test]
fn an_error_is_never_eof() {
    struct Failed {
        reads: usize,
    }
    impl Read for Failed {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            self.reads += 1;
            assert_eq!(self.reads, 1, "retried a permanent read failure");
            Err(io::ErrorKind::PermissionDenied.into())
        }
    }
    let mut input = Failed { reads: 0 };
    let mut buf = *b"end ";
    let mut windows = Windows::new(&mut buf, 3).expect("window");
    assert!(
        windows
            .visit(&mut input, |_| panic!("incomplete line"))
            .expect("initial bytes")
    );
    let error = windows
        .visit(&mut input, |_| panic!("false EOF"))
        .expect_err("read failure");
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(input.reads, 1);
}

#[test]
fn invalid_counts_cannot_loop_or_drop_bytes() {
    assert!(Windows::new(&mut [], 0).is_err());
    assert!(Windows::new(&mut [0], 2).is_err());
    for (mut buf, used) in [(*b"xx", 0), (*b"xx", 3), (*b"x\n", 1)] {
        let error = Windows::new(&mut buf, 2)
            .expect("window")
            .visit(&mut io::empty(), |_| Ok(used))
            .expect_err("invalid consumption");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }
}
