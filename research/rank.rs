//! R15. Bound LF rank and physical line lookup independently of file length.
//! Sixteen KiB is the largest unit of input work. A replay returns exactly
//! the same exclusive byte offset or LF count as walking the original source.
//! Compare in-memory cold construction and warm revisit traces. Reject stale,
//! overshooting or wrong-rank answers, over 4096 B retained state, gaps,
//! integer overflow or a warm grid lookup replaying more than one stride.
//! Replay bytes are logical distances from restart, not memory bandwidth.
//! Times include checking each answer, not fixture or oracle construction.
//! "scalar" uses source-level loops under normal compiler optimisation.
//! "replay" uses the same blocked kernels as all non-scalar grid candidates.
//! Each trace starts with a fresh full index and empty recent-start cache.
//! Report medians over three independent builds per repetition and one
//! repetition each of 37 byte, 37 line and 32 alternating line lookups.
//!
//! ```sh
//! d=$(mktemp -d)
//! rustc --edition 2024 -O -Ctarget-cpu=native research/rank.rs -o "$d/rank"
//! "$d/rank"
//! ```

#[path = "../crates/qat-index/src/lib.rs"]
mod shipped;
use shipped::{Index, MAX_FEED as BATCH};

use std::hint::black_box;
use std::time::Instant;

const WORDS: usize = 504;
type Point = (u64, u64);

fn count<const SCALAR: bool>(data: &[u8]) -> u64 {
    if !SCALAR {
        return shipped::count(data);
    }
    data.iter().fold(0, |n, &b| n + u64::from(b == b'\n'))
}

fn select<const SCALAR: bool>(data: &[u8], mut n: u64) -> Option<usize> {
    if !SCALAR {
        return shipped::select(data, n);
    }
    if n == 0 {
        return Some(0);
    }
    if n > data.len() as u64 {
        return None;
    }
    for (pos, &byte) in data.iter().enumerate() {
        if byte == b'\n' {
            n -= 1;
            if n == 0 {
                return Some(pos + 1);
            }
        }
    }
    None
}

trait Table: Sized {
    fn new() -> Self;
    fn capacity(shift: u32) -> usize;
    fn rank(&self, i: usize, shift: u32) -> u64;
    fn push(&mut self, i: usize, shift: u32, rank: u64);
    fn halve(&mut self, shift: u32);
}

struct Sparse([u64; WORDS]);
impl Table for Sparse {
    fn new() -> Self {
        Self([0; WORDS])
    }
    fn capacity(_: u32) -> usize {
        WORDS
    }
    fn rank(&self, i: usize, _: u32) -> u64 {
        self.0[i]
    }
    fn push(&mut self, i: usize, _: u32, rank: u64) {
        self.0[i] = rank;
    }
    fn halve(&mut self, _: u32) {
        for i in 0..WORDS / 2 {
            self.0[i] = self.0[2 * i + 1];
        }
    }
}

// One 64-bit absolute rank and 192 bits of local cumulative deltas per
// group. Even all LF fits because 12*4096<2^16 and 6*2^29<2^32.
#[derive(Clone, Copy, Default)]
struct Group {
    first: u64,
    packed: [u64; 3],
}
impl Group {
    fn width(shift: u32) -> usize {
        if shift <= 12 {
            16
        } else if shift <= 29 {
            32
        } else {
            64
        }
    }
    fn cells(shift: u32) -> usize {
        1 + 192 / Self::width(shift)
    }
    fn set(&mut self, i: usize, shift: u32, rank: u64) {
        if i == 0 {
            self.first = rank;
            self.packed = [0; 3];
        } else {
            let bits = Self::width(shift);
            let pos = (i - 1) * bits;
            self.packed[pos / 64] |= (rank - self.first) << (pos % 64);
        }
    }
    fn get(&self, i: usize, shift: u32) -> u64 {
        if i == 0 {
            return self.first;
        }
        let bits = Self::width(shift);
        let pos = (i - 1) * bits;
        self.first + ((self.packed[pos / 64] >> (pos % 64)) & (u64::MAX >> (64 - bits)))
    }
}
struct Groups([Group; WORDS / 4]);
impl Table for Groups {
    fn new() -> Self {
        Self([Group::default(); WORDS / 4])
    }
    fn capacity(shift: u32) -> usize {
        WORDS / 4 * Group::cells(shift)
    }
    fn rank(&self, i: usize, shift: u32) -> u64 {
        let k = Group::cells(shift);
        self.0[i / k].get(i % k, shift)
    }
    fn push(&mut self, i: usize, shift: u32, rank: u64) {
        let k = Group::cells(shift);
        self.0[i / k].set(i % k, shift, rank);
    }
    fn halve(&mut self, shift: u32) {
        let kept = Self::capacity(shift) / 2;
        let width = Group::cells(shift + 1);
        for lo in (0..kept).step_by(width) {
            let mut group = Group::default();
            for j in 0..width.min(kept - lo) {
                group.set(j, shift + 1, self.rank((lo + j) * 2 + 1, shift));
            }
            self.0[lo / width] = group;
        }
    }
}

struct Grid<T, const START: u32, const SCALAR: bool = false> {
    table: T,
    prefix: Point,
    shift: u32,
}

trait Candidate {
    const SCALAR: bool = false;
    fn new() -> Self;
    fn feed(&mut self, offset: u64, bytes: &[u8]) -> bool;
    fn for_byte(&self, offset: u64) -> Point;
    fn for_line(&self, line: u64) -> Point;
    fn remember(&mut self, _point: Point) {}
}

impl<T: Table, const START: u32, const SCALAR: bool> Candidate for Grid<T, START, SCALAR> {
    const SCALAR: bool = SCALAR;
    fn new() -> Self {
        Self {
            table: T::new(),
            prefix: (0, 0),
            shift: START,
        }
    }
    fn feed(&mut self, offset: u64, mut data: &[u8]) -> bool {
        if offset != self.prefix.0
            || data.len() > BATCH
            || offset.checked_add(data.len() as u64).is_none()
        {
            return false;
        }
        while !data.is_empty() {
            let (offset, rank) = self.prefix;
            while offset >> self.shift == T::capacity(self.shift) as u64 {
                self.table.halve(self.shift);
                self.shift += 1;
            }
            let step = 1_u64 << self.shift;
            let room = step - (offset & (step - 1));
            let take = room.min(data.len() as u64) as usize;
            let (part, rest) = data.split_at(take);
            self.prefix = (offset + take as u64, rank + count::<SCALAR>(part));
            if take as u64 == room {
                self.table
                    .push((offset >> self.shift) as usize, self.shift, self.prefix.1);
            }
            data = rest;
        }
        true
    }
    fn for_byte(&self, offset: u64) -> Point {
        if offset >= self.prefix.0 {
            return self.prefix;
        }
        let n = offset >> self.shift;
        if n == 0 {
            (0, 0)
        } else {
            (n << self.shift, self.table.rank(n as usize - 1, self.shift))
        }
    }
    fn for_line(&self, line: u64) -> Point {
        let goal = line.saturating_sub(1);
        if goal > self.prefix.1 {
            return self.prefix;
        }
        let mut lo = 0;
        let mut hi = (self.prefix.0 >> self.shift) as usize;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.table.rank(mid, self.shift) < goal {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo == 0 {
            (0, 0)
        } else {
            (
                (lo as u64) << self.shift,
                self.table.rank(lo - 1, self.shift),
            )
        }
    }
}

struct Replay<const SCALAR: bool>;
impl<const SCALAR: bool> Candidate for Replay<SCALAR> {
    const SCALAR: bool = SCALAR;
    fn new() -> Self {
        Self
    }
    fn feed(&mut self, _: u64, _: &[u8]) -> bool {
        true
    }
    fn for_byte(&self, _: u64) -> Point {
        (0, 0)
    }
    fn for_line(&self, _: u64) -> Point {
        (0, 0)
    }
}

// Use the shipping index and kernels directly, with and without remembering
// verified exact starts. Both rows pay the full memory cost of the index.
struct Paired<const CACHE: bool>(Index);
impl<const CACHE: bool> Candidate for Paired<CACHE> {
    fn new() -> Self {
        Self(Index::new())
    }
    fn feed(&mut self, offset: u64, bytes: &[u8]) -> bool {
        self.0.prefix().0 == offset && self.0.feed(offset, bytes)
    }
    fn for_byte(&self, offset: u64) -> Point {
        self.0.for_byte(offset)
    }
    fn for_line(&self, line: u64) -> Point {
        self.0.for_line(line)
    }
    fn remember(&mut self, point: Point) {
        if CACHE {
            self.0.remember_line(point.1 + 1, point.0);
        }
    }
}

#[derive(Clone, Copy)]
enum Query {
    Rank(usize, u64),
    Line(u64, usize),
}

// Only requested answers are retained. The independent walk visits every
// source byte, without using checkpoints or the measured count/select code.
fn traces(data: &[u8]) -> [Vec<Query>; 3] {
    let mut lines = 0u64;
    for i in 0..data.len() {
        if i == 0 || data[i - 1] == b'\n' {
            lines += 1;
        }
    }
    let targets = (1..=37)
        .map(|j| (j * 17 % 37) * (data.len() - 1) / 36)
        .collect::<Vec<_>>();
    let ranks = (1..=37)
        .map(|j| (j * 17 % 37) * (lines - 1) / 36)
        .collect::<Vec<_>>();
    let mut counts = targets.clone();
    let mut starts = ranks.clone();
    counts.sort_unstable();
    counts.dedup();
    starts.push(lines / 2);
    starts.push(lines - 1);
    starts.sort_unstable();
    starts.dedup();
    let mut by_byte = Vec::new();
    let mut by_line = Vec::new();
    let mut rank = 0;
    for (at, &byte) in data.iter().enumerate() {
        if counts.get(by_byte.len()) == Some(&at) {
            by_byte.push(rank);
        }
        if starts.get(by_line.len()) == Some(&rank) {
            by_line.push(at);
        }
        if byte == b'\n' {
            rank += 1;
        }
    }
    let line = |k| {
        Query::Line(
            k + 1,
            by_line[starts.binary_search(&k).expect("sampled line")],
        )
    };
    [
        targets
            .iter()
            .map(|at| {
                Query::Rank(
                    *at,
                    by_byte[counts.binary_search(at).expect("sampled byte")],
                )
            })
            .collect(),
        ranks.into_iter().map(line).collect(),
        [lines - 1, lines / 2]
            .into_iter()
            .cycle()
            .take(32)
            .map(line)
            .collect(),
    ]
}

fn replay<const SCALAR: bool>(index: &mut impl Candidate, data: &[u8], query: Query) -> usize {
    match query {
        Query::Rank(at, expected) => {
            let (start, rank) = index.for_byte(at as u64);
            let n = at - start as usize;
            let observed = rank
                + data[start as usize..at]
                    .chunks(BATCH)
                    .map(count::<SCALAR>)
                    .sum::<u64>();
            assert_eq!(observed, expected);
            n
        }
        Query::Line(line, expected) => {
            let (start, rank) = index.for_line(line);
            assert!(rank < line);
            let mut remaining = line - 1 - rank;
            let mut n = 0;
            for chunk in data[start as usize..].chunks(BATCH) {
                if let Some(take) = select::<SCALAR>(chunk, remaining) {
                    n += take;
                    break;
                }
                remaining -= count::<SCALAR>(chunk);
                n += chunk.len();
            }
            assert_eq!(start as usize + n, expected);
            index.remember((start + n as u64, line - 1));
            n
        }
    }
}

fn median(times: &mut [u128]) -> u128 {
    times.sort_unstable();
    times[times.len() / 2]
}

fn sample<T: Candidate>(name: &str, data: &[u8], traces: &[Vec<Query>; 3], reps: usize) {
    assert!(size_of::<T>() <= 4096);
    let mut total = [0usize; 3];
    let mut worst = [0usize; 3];
    let mut build = Vec::new();
    let mut elapsed = [Vec::new(), Vec::new(), Vec::new()];
    for _ in 0..reps {
        for (i, trace) in traces.iter().enumerate() {
            let begin = Instant::now();
            let mut index = T::new();
            for (i, bytes) in black_box(data).chunks(BATCH).enumerate() {
                assert!(index.feed((i * BATCH) as u64, bytes));
            }
            black_box(&index);
            build.push(begin.elapsed().as_nanos());
            let begin = Instant::now();
            let mut sum = 0;
            let mut max = 0;
            for &q in trace {
                let scanned = if T::SCALAR {
                    replay::<true>(&mut index, data, black_box(q))
                } else {
                    replay::<false>(&mut index, data, black_box(q))
                };
                sum += scanned;
                max = max.max(scanned);
            }
            elapsed[i].push(begin.elapsed().as_nanos());
            total[i] = sum;
            worst[i] = max;
        }
    }
    print!("{name:10} {:4} {:8}", size_of::<T>(), median(&mut build));
    for i in 0..3 {
        print!(
            " | {:9} {:10} {:8}",
            median(&mut elapsed[i]),
            total[i],
            worst[i]
        );
    }
    println!();
}

fn compare(name: &str, data: &[u8], reps: usize) {
    println!("\n{name} {} B x {reps}", data.len());
    let trace = traces(data);
    sample::<Replay<true>>("scalar", data, &trace, reps);
    sample::<Replay<false>>("replay", data, &trace, reps);
    sample::<Grid<Sparse, 8, true>>("scalargrid", data, &trace, reps);
    sample::<Grid<Sparse, 8>>("sparse", data, &trace, reps);
    sample::<Grid<Groups, 8>>("grouped", data, &trace, reps);
    sample::<Grid<Groups, 12>>("group4k", data, &trace, reps);
    sample::<Paired<false>>("pairs", data, &trace, reps);
    sample::<Paired<true>>("pairs+2", data, &trace, reps);
}

fn main() {
    println!(
        "candidate B build_ns | byte rank ns / total / worst bytes | line ns / total / worst bytes | hot ns / total / worst bytes"
    );
    compare("tiny", b"a\n\n\r\nlast", 101);
    const MIB: usize = 1 << 20;
    for (name, n, period) in [
        ("small", 4096, 64),
        ("uniform", MIB, 64),
        ("unaligned", 900_000, 117),
        ("dense", MIB, 1),
        ("large", 8 * MIB, 64),
    ] {
        let mut text = vec![b'x'; n];
        for i in (period - 1..n).step_by(period) {
            text[i] = b'\n';
        }
        compare(
            name,
            &text,
            if n <= 4096 {
                51
            } else if n <= MIB {
                5
            } else {
                3
            },
        );
    }
    let mut text = vec![b'x'; MIB];
    text[MIB - 2] = b'\n';
    compare("giant", &text, 5);
    text[..8192].fill(b'\n');
    text[MIB - 8192..].fill(b'\n');
    compare("gap", &text, 5);
}
