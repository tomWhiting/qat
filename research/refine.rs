//! R16. Can earlier preview misses reduce work after a literal edit?
//! work=$(mktemp -d)
//! rustc --edition 2024 -O research/refine.rs -o "$work/refine"
//! "$work/refine"
//!
//! Resident byte slices isolate the scanner. Offered bytes count the full
//! window sent to feed, consumed bytes stop at the first hit. Neither counts
//! disk reads. Rebuild the same pattern tables on both paths. Reject a wrong
//! first hit, any false exhaustion or an increase in bytes consumed.

#[path = "../lodestone/crates/lodestone-search/src/lib.rs"]
mod lodestone_search;
use lodestone_search::Direction::{self, Backward, Forward};
use lodestone_search::{Evidence, Pattern, Scan};
use std::hint::black_box;
use std::time::Instant;

const N: usize = 512 * 1024;
const WINDOW: usize = 16 * 1024;
const QUERY: &[u8] = b"rare_001";

struct Trace {
    name: &'static str,
    data: Vec<u8>,
    edits: Vec<&'static [u8]>,
    direction: Direction,
    repeat: usize,
}

impl Trace {
    fn new(name: &'static str, direction: Direction) -> Self {
        let mut data = vec![b'.'; N];
        let mut edits: Vec<_> = (1..=QUERY.len()).map(|n| &QUERY[..n]).collect();
        let mut repeat = 1;
        let at = |distance| match direction {
            Forward => distance,
            Backward => N - QUERY.len() - distance,
        };
        match name {
            "miss" => {}
            "far" | "burst" => {
                let pos = at(N - 64);
                data[pos..pos + QUERY.len()].copy_from_slice(QUERY);
            }
            "branch" => {
                let pos = at(N / 4);
                data[pos..pos + QUERY.len()].copy_from_slice(b"rare_002");
                let far = at(3 * N / 4);
                data[far..far + QUERY.len()].copy_from_slice(QUERY);
                edits.extend([&QUERY[..7], b"rare_002", &QUERY[..7], QUERY]);
            }
            "dense" => {
                edits = (1..=8).map(|n| &b"........"[..n]).collect();
                repeat = 1024;
            }
            "oversize" => {
                edits = [31, 32, 33, 34, 33, 32].map(|n| &[b'r'; 34][..n]).to_vec();
            }
            _ => unreachable!(),
        }
        Self {
            name,
            data,
            edits,
            direction,
            repeat,
        }
    }
}

#[derive(Default)]
struct Work {
    offered: u64,
    consumed: u64,
    worst: u64,
    last: u64,
}

fn replay<const REUSE: bool, const CHECK: bool>(trace: &Trace) -> Work {
    let mut work = Work::default();
    let mut history = Evidence::new();
    let mut pattern = Pattern::new(trace.edits[0]).expect("query");
    let end = trace.data.len() as u64;
    let origin = if trace.direction == Forward { 0 } else { end };
    for (i, &needle) in trace.edits.iter().enumerate() {
        if i != 0 {
            pattern.replace(needle).expect("edit");
        }
        let len = needle.len() as u64;
        let mut scan = if REUSE {
            history.scan(1, trace.direction, origin, end, &pattern)
        } else {
            // The pager clips forward reads at EOF. Backward search starts
            // with the right context of the last possible candidate.
            let limit = if trace.direction == Forward {
                u64::MAX
            } else {
                end + 1 - len
            };
            Scan::new(trace.direction, 0..limit, needle.len())
        };
        let interrupted = trace.name == "burst" && i + 1 < trace.edits.len();
        let batches = if interrupted { 4 } else { usize::MAX };
        let mut hit = None;
        let before = work.consumed;
        for _ in 0..batches {
            let Some(window) = scan.next_window(WINDOW) else {
                break;
            };
            let lo = window.start;
            let hi = window.end.min(end);
            if lo == hi {
                break;
            }
            work.offered += hi - lo;
            hit = scan.feed(&pattern, &trace.data[lo as usize..hi as usize]);
            if REUSE {
                history.record(&scan, hit);
            }
            work.consumed += match (hit, trace.direction) {
                (Some(at), Forward) => at + len - lo,
                (Some(at), Backward) => hi - at,
                (None, _) => hi - lo,
            };
            if hit.is_some() {
                break;
            }
        }
        work.last = work.consumed - before;
        work.worst = work.worst.max(work.last);
        if CHECK {
            let mut candidates = trace.data.windows(needle.len());
            let want = match trace.direction {
                Forward => candidates.position(|bytes| bytes == needle),
                Backward => candidates.rposition(|bytes| bytes == needle),
            };
            if interrupted {
                // The first seven 64 KiB ticks cannot reach the far target.
                assert!(want.is_some() && hit.is_none());
                assert_eq!(work.last, (4 * WINDOW) as u64);
            } else {
                assert_eq!(hit, want.map(|at| at as u64));
            }
        }
        black_box(hit);
    }
    history.clear();
    work
}

fn sample<const REUSE: bool>(trace: &Trace) -> u128 {
    let start = Instant::now();
    for _ in 0..trace.repeat {
        black_box(replay::<REUSE, false>(black_box(trace)));
    }
    start.elapsed().as_nanos() / trace.repeat as u128
}

fn main() {
    println!(
        "scan_bytes={} additional_history_bytes={}",
        size_of::<Scan>(),
        size_of::<Evidence>()
    );
    println!("case direction reuse repeats offered consumed worst last ns_per_trace");
    for name in ["miss", "far", "burst", "branch", "dense", "oversize"] {
        for direction in [Forward, Backward] {
            let trace = Trace::new(name, direction);
            let baseline = replay::<false, true>(&trace);
            let reuse = replay::<true, true>(&trace);
            if name == "dense" {
                assert_eq!(reuse.consumed, baseline.consumed);
            } else {
                assert!(reuse.consumed < baseline.consumed);
            }
            let mut samples = [Vec::new(), Vec::new()];
            for round in 0..7 {
                for index in [round % 2, 1 - round % 2] {
                    samples[index].push(if index == 0 {
                        sample::<false>(&trace)
                    } else {
                        sample::<true>(&trace)
                    });
                }
            }
            for (index, work) in [baseline, reuse].iter().enumerate() {
                println!(
                    "{name} {direction:?} {index} {} {} {} {} {} {:?}",
                    trace.repeat,
                    work.offered,
                    work.consumed,
                    work.worst,
                    work.last,
                    samples[index]
                );
            }
        }
    }
}
