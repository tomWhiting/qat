use super::{BLOCKED, Dialect, Input, NEON, SCALAR, fixtures, mask, methods};

fn verify(input: Input<'_>) {
    for (_, scan) in methods::<true>().into_iter().skip(1) {
        scan(input);
    }
}

fn check_mask(dialect: Dialect) {
    let separator = dialect.separator();
    let mut block = [0; 64];
    for lane in 0..64 {
        for b in 0..=255 {
            block[lane] = b;
            let expected = u64::from(matches!(b, b'"' | b'\r' | b'\n') || b == separator) << lane;
            assert_eq!(mask::<SCALAR>(&block, separator), expected);
            assert_eq!(mask::<BLOCKED>(&block, separator), expected);
            assert_eq!(mask::<NEON>(&block, separator), expected);
        }
        block[lane] = 0;
    }
}

fn check_edges(dialect: Dialect) {
    let sep = dialect.separator();
    let alphabet = [b'a', sep, b'"', b'\r', b'\n'];
    // Move every short structural sequence onto a vector seam, both in
    // and out of a quoted field. Include invalid quotes and lone CR.
    let mut bytes = [b'x'; 135];
    for len in 0..=5 {
        for mut n in 0..5usize.pow(len) {
            let len = len as usize;
            for b in &mut bytes[62..62 + len] {
                *b = alphabet[n % 5];
                n /= 5;
            }
            bytes[62 + len..].fill(b'x');
            for first in *b"\"x" {
                bytes[0] = first;
                for width in [63, 64, 65, 128] {
                    verify(Input {
                        bytes: &bytes,
                        dialect,
                        offset: 0,
                        width,
                        budget: 4096,
                    });
                }
            }
        }
    }
    // Every starting alignment and tail size. Cuts may divide an escape,
    // a CRLF or an incomplete final record. Some also overflow u64.
    let plain = [b'x'; 384];
    let mut source = plain;
    for chunk in source.as_chunks_mut::<10>().0 {
        chunk.copy_from_slice(&[b'"', sep, b'\r', b'"', b'"', b'"', sep, 255, b'\r', b'\n']);
    }
    for start in 0..64 {
        for end in 0..=257 {
            verify(Input {
                bytes: &plain[start..start + end],
                dialect,
                offset: 0,
                width: 16384,
                budget: 4096,
            });
            let bytes = &source[start..start + end];
            verify(Input {
                bytes,
                dialect,
                offset: 0,
                width: 16384,
                budget: 4096,
            });
            verify(Input {
                bytes,
                dialect,
                offset: u64::MAX - 129,
                width: 16384,
                budget: 3,
            });
        }
    }
}

pub fn all() {
    for dialect in [Dialect::Csv, Dialect::Tsv] {
        check_mask(dialect);
        check_edges(dialect);
        println!(
            "{dialect:?} passed byte lanes, 3906 strings at seam, both contexts, tails and overflow"
        );
    }
    for (name, row, dialect, width, budget) in fixtures() {
        let mut bytes = row.repeat((1 << 15) / row.len() + 1);
        bytes.extend_from_slice(b"\"bad\"x\r\n");
        for (width, budget) in [
            (width, budget),
            (16384, 4096),
            (4095, 1),
            (31, 1),
            (1, 1),
            (127, 7),
        ] {
            verify(Input {
                bytes: &bytes,
                dialect,
                offset: 0,
                width,
                budget,
            });
        }
        println!("{name} passed");
    }
}
