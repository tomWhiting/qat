//! Do R18 masks accelerate strict CSV and TSV framing? Compare the current
//! scanner and three search substitutions with one cached word per read.
//! Also try delayed classification without retaining a word across fields.
//! Reject changed fields, offsets, residual input or errors, tail overreads,
//! unbounded work, or regressions on dense fields and repeated reads.
//!
//! Run on little-endian `AArch64` with NEON. Generate a private scanner copy
//! that retains the original entry point alongside the search substitution.
//!
//! ```sh
//! d=$(mktemp -d)
//! rustc --edition 2024 research/punctuation/generate.rs -o "$d/generate"
//! "$d/generate" > "$d/lib.rs"
//! cp crates/qat-table/src/decode.rs "$d/"
//! rustc --edition 2024 -O -Ctarget-cpu=native -Ccodegen-units=1 -Cembed-bitcode=yes --crate-name qat_table --crate-type rlib --out-dir "$d" "$d/lib.rs"
//! rustc --edition 2024 -O -Ctarget-cpu=native -Ccodegen-units=1 -Clto=fat -Cpanic=abort --extern qat_table="$d/libqat_table.rlib" -o "$d/punctuation" research/punctuation.rs
//! "$d/punctuation" check
//! "$d/punctuation" bench 18
//! ```
//!
//! Bench rotates the starting method after each round. Supply a method
//! name after the round count for one warm scanner and one measured method.
//! The harness includes resident reads, scanner state, field construction
//! and an opaque consumer. It excludes I/O, rendering and terminal latency.

#[cfg(not(all(
    target_arch = "aarch64",
    target_endian = "little",
    target_feature = "neon"
)))]
compile_error!("requires little-endian AArch64 with NEON");

use std::hint::black_box;
use std::time::Instant;

use qat_table::{Dialect, Error, Field, Scanner};

#[path = "punctuation/masks.rs"]
mod masks;
use masks::{BLOCKED, Cache, NEON, SCALAR, mask};

const CURRENT: u8 = 0;

#[derive(Clone, Copy)]
struct Input<'a> {
    bytes: &'a [u8],
    dialect: Dialect,
    offset: u64,
    width: usize,
    budget: usize,
}

#[derive(Default, Debug, Eq, PartialEq)]
struct Outcome {
    fields: usize,
    records: usize,
    error: Option<Error>,
}

impl Outcome {
    fn emit(&mut self, field: &Field) {
        // Force creation of observable spans even in count-only benchmarks.
        black_box(field);
        self.fields += 1;
        self.records += usize::from(field.last());
    }
}

#[inline(never)]
fn run<const K: u8, const DELAYED: bool, const CHECK: bool>(input: Input<'_>) -> Outcome {
    let mut out = Outcome::default();
    let mut scanner = Scanner::at(input.dialect, input.offset);
    let mut reference = scanner.clone();
    let mut unread = input.bytes;
    while !unread.is_empty() {
        let mut bytes = &unread[..unread.len().min(input.width)];
        let mut oracle = bytes;
        let offered = bytes.len();
        let mut cache = Cache::new();
        for _ in 0..input.budget {
            let got = if K == CURRENT {
                scanner.next(&mut bytes)
            } else if DELAYED {
                scanner.next_with(&mut bytes, &mut masks::delayed::<K>)
            } else {
                scanner.next_with(&mut bytes, &mut |b, sep, q| cache.find::<K>(b, sep, q))
            };
            if CHECK {
                let expected = reference.next(&mut oracle);
                assert_eq!(got, expected, "mask={K} at={}", scanner.offset());
                assert_eq!(bytes.len(), oracle.len());
                assert_eq!(scanner.offset(), reference.offset());
            }
            match got {
                Ok(Some(f)) => out.emit(&f),
                Ok(None) => assert_eq!(bytes, []),
                Err(e) => {
                    if CHECK {
                        assert_eq!(scanner.next(&mut bytes), Err(e));
                        assert_eq!(scanner.finish(), Err(e));
                    }
                    out.error = Some(e);
                    return out;
                }
            }
            if bytes.is_empty() {
                break;
            }
        }
        // At a field budget boundary the next read may overlap the unused
        // suffix. Its end can change. Do not reuse that suffix's mask.
        let used = offered - bytes.len();
        assert!(used > 0);
        unread = &unread[used..];
    }
    let tail = scanner.finish();
    if CHECK {
        assert_eq!(tail, reference.finish());
    }
    match tail {
        Ok(Some(f)) => out.emit(&f),
        Ok(None) => {}
        Err(e) => out.error = Some(e),
    }
    out
}

type Method = (&'static str, fn(Input<'_>) -> Outcome);
const fn methods<const CHECK: bool>() -> [Method; 6] {
    [
        ("current", run::<CURRENT, false, CHECK>),
        ("scalar", run::<SCALAR, false, CHECK>),
        ("blocked", run::<BLOCKED, false, CHECK>),
        ("neon", run::<NEON, false, CHECK>),
        ("delay-blocked", run::<BLOCKED, true, CHECK>),
        ("delay-neon", run::<NEON, true, CHECK>),
    ]
}

#[path = "punctuation/check.rs"]
mod check;

#[expect(
    clippy::disallowed_types,
    reason = "preallocate one sample vector per method outside timed scans"
)]
#[expect(
    clippy::cast_precision_loss,
    reason = "normalised timings are approximate, exact nanoseconds are emitted alongside"
)]
fn bench(rounds: usize, filter: Option<&str>) {
    let methods = methods::<false>();
    assert!((1..=600).contains(&rounds) && rounds.is_multiple_of(methods.len()));
    assert!(filter.is_none_or(|key| methods.iter().any(|m| m.0 == key)));
    println!(
        "bytes scanner={} cache={}",
        size_of::<Scanner>(),
        size_of::<Cache>()
    );
    for (name, row, dialect, width, budget) in fixtures() {
        let bytes = row.repeat((1 << 19) / row.len());
        let input = Input {
            bytes: &bytes,
            dialect,
            offset: 0,
            width,
            budget,
        };
        let expected = methods[0].1(input);
        let mut times = methods.map(|_| Vec::with_capacity(rounds));
        for (key, scan) in methods {
            if filter.is_none_or(|f| f == key) {
                assert_eq!(scan(input), expected);
            }
        }
        println!(
            "input {name} bytes={} width={width} budget={budget} {expected:?}",
            bytes.len()
        );
        for r in 0..rounds {
            for i in 0..methods.len() {
                let k = (r + i) % methods.len();
                let (key, scan) = methods[k];
                if filter.is_some_and(|f| f != key) {
                    continue;
                }
                let start = Instant::now();
                let got = scan(black_box(input));
                let ns = start.elapsed().as_nanos();
                assert_eq!(got, expected);
                times[k].push(ns);
            }
        }
        for ((key, _), mut samples) in methods.into_iter().zip(times) {
            if samples.is_empty() {
                continue;
            }
            println!("ns {name} {key} {samples:?}");
            samples.sort_unstable();
            let median = (samples[rounds / 2 - 1] + samples[rounds / 2]) as f64 / 2.0;
            let n = bytes.len() as f64;
            println!(
                "ns/B {name} {key} {:.3} {:.3} {:.3}",
                median / n,
                samples[0] as f64 / n,
                samples[rounds - 1] as f64 / n
            );
        }
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "owned seed rows of at most 1089 bytes"
)]
type Fixture = (&'static str, Vec<u8>, Dialect, usize, usize);

#[expect(
    clippy::disallowed_methods,
    reason = "convert fixture literals to owned rows before timing"
)]
fn fixtures() -> [Fixture; 13] {
    use Dialect::{Csv, Tsv};
    const WINDOW: usize = 1 << 14;
    const FIELDS: usize = 4096;
    let csv = b"12,\"alpha,beta\",\"ab\"\"cd\",xyz,1\r\n7,\"x\ny\",b,left,5\n";
    let repeated = |start: &[u8], body: &[u8], end: &[u8]| {
        [start, &body.repeat(1024 / body.len()), end].concat()
    };
    [
        ("narrow", b"a,b,c,d,e\n".to_vec(), Csv, WINDOW, FIELDS),
        ("dense", b",,,\n".to_vec(), Csv, WINDOW, FIELDS),
        ("csv", csv.to_vec(), Csv, WINDOW, FIELDS),
        (
            "tsv",
            "12\t\"München\t🌏\"\t123456789\tdata\n".as_bytes().to_vec(),
            Tsv,
            WINDOW,
            FIELDS,
        ),
        ("wide", repeated(b"", b"x", b",yz\n"), Csv, WINDOW, FIELDS),
        (
            "quoted",
            repeated(b"\"", b"x", b"\"\r\n"),
            Csv,
            WINDOW,
            FIELDS,
        ),
        (
            "quoted-dense",
            repeated(b"\"", b",\r\n", b"\"\n"),
            Csv,
            WINDOW,
            FIELDS,
        ),
        (
            "escaped",
            repeated(b"\"", b"\"\"", b"\"\n"),
            Csv,
            WINDOW,
            FIELDS,
        ),
        (
            "variable",
            repeated(&[b'x'; 64], b",a", b"\n"),
            Csv,
            WINDOW,
            FIELDS,
        ),
        ("tiny", csv.to_vec(), Csv, 1, FIELDS),
        ("short", csv.to_vec(), Csv, 31, FIELDS),
        ("seam", csv.to_vec(), Csv, 65, FIELDS),
        ("restart", b"a,b,c,d,e\n".to_vec(), Csv, WINDOW, 1),
    ]
}

fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("check") => check::all(),
        Some("bench") => bench(
            args.next().map_or(12, |n| n.parse().expect("rounds")),
            args.next().as_deref(),
        ),
        _ => panic!("usage: punctuation check | bench [rounds [method]]"),
    }
}
