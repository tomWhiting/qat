//! R47. Warm, closed inputs and programs. Compare the same two host stages
//! called directly and via the executor. This is a successful-path probe.
#[cfg(heap_peak)]
#[path = "matcher/heap.rs"]
mod heap;
#[path = "../examples/pipeline/host.rs"]
mod host;

use host::{Fault, Hit, Matches, Select};
use lodestone_jq::Query;
use lodestone_pipeline::{Action, Limits, Stage, Step};
use lodestone_regex::Regex;
use std::{hint::black_box, num::NonZeroUsize};

type Row = (usize, usize, Hit);
type Record<'a> = Result<&'a [u8], Fault>;

fn direct(
    query: &Query<'_>,
    regex: &Regex,
    input: &[Record<'_>],
    demand: usize,
    mut emit: impl FnMut(Row),
) {
    let select = Select(query);
    let matches = Matches(regex);
    let mut count = 0;
    for (record, item) in input.iter().enumerate() {
        let mut jq = select.start(item.expect("valid"));
        let mut ordinal = 0;
        loop {
            let text = match select
                .step(&mut jq, &mut || black_box(false))
                .expect("select")
            {
                Action::Done => break,
                Action::Continue => continue,
                Action::Emit(text) => text,
            };
            let mut scan = matches.start(text);
            loop {
                match matches
                    .step(&mut scan, &mut || black_box(false))
                    .expect("scan")
                {
                    Action::Done => break,
                    Action::Continue => (),
                    Action::Emit(hit) => {
                        emit((record, ordinal, hit));
                        ordinal += 1;
                        count += 1;
                        if count == demand {
                            return;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(not(heap_peak))]
fn measure(round: usize, op: impl Fn(), repeats: usize) {
    let now = std::time::Instant::now();
    for _ in 0..repeats {
        op();
    }
    println!(" {round} {}", now.elapsed().as_nanos() / repeats as u128);
}

#[cfg(heap_peak)]
fn measure(_: usize, op: impl Fn(), _: usize) {
    let ((), calls, total, peak) = heap::peak(op);
    println!(" {calls} {total} {peak}");
}

fn main() {
    let query = Query::compile(".content").expect("query");
    let regex = Regex::new(br"(?<=id=)[0-9]{4}(?=;)").expect("pattern");
    for (label, body, copies, hits, repeat) in [
        ("tiny", r"id=9021;id=\u0039021;".to_owned(), 64, 128, 24),
        (
            "sparse",
            format!("id=9021;{}id=9021;", "x".repeat(65536)),
            1,
            2,
            2,
        ),
        ("dense", r"id=9021;id=\u0039021;".repeat(128), 1, 256, 3),
    ] {
        let json = format!(r#"{{"content":"{body}"}}"#);
        let input = vec![Ok(json.as_bytes()); copies];
        let plan = host::plan(&query, &regex, usize::MAX).expect("plan");
        let caps = Limits {
            work: 65536,
            outputs: 4096,
        };
        println!(
            "# {label} input={} run={}",
            json.len() * copies,
            size_of_val(&plan.run(&input, caps))
        );
        for (goal, demand) in [("one", 1), ("all", usize::MAX)] {
            let run = |grant: usize, emit: &mut dyn FnMut(Row)| {
                let Some(quantum) = NonZeroUsize::new(grant) else {
                    return direct(&query, &regex, &input, demand, emit);
                };
                let mut cursor = plan.run(&input, caps);
                let mut rows = 0;
                while rows < demand {
                    match cursor
                        .pull(quantum, || black_box(false))
                        .unwrap_or_else(|error| {
                            panic!(
                                "unexpected {error:?}, incomplete={}",
                                error.failure.is_incomplete(Fault::is_incomplete)
                            )
                        }) {
                        Step::Output {
                            record,
                            ordinal,
                            value,
                        } => {
                            emit((record, ordinal, value));
                            rows += 1;
                        }
                        Step::End => break,
                        Step::Yield => (),
                        other => panic!("unexpected {other:?}"),
                    }
                }
            };
            let mut want = Vec::new();
            run(0, &mut |row| want.push(row));
            assert_eq!(want.len(), hits.min(demand));
            // Independent fixture coordinates. Each repeated pair has
            // 16 decoded bytes, 21 source bytes, after a 12-byte prefix.
            for (i, (record, ordinal, hit)) in want.iter().enumerate() {
                let per_record = hits / copies;
                assert_eq!((*record, *ordinal), (i / per_record, i % per_record));
                let start = if label == "sparse" {
                    3 + ordinal * (65536 + 8)
                } else {
                    3 + ordinal * 8
                };
                let offset = 12 + start + 5 * (ordinal / 2);
                let width = if label != "sparse" && ordinal % 2 == 1 {
                    9
                } else {
                    4
                };
                assert_eq!(hit.decoded, start..start + 4);
                assert_eq!(hit.source, offset as u64..(offset + width) as u64);
            }
            for grant in [1, 64] {
                let mut got = Vec::new();
                run(grant, &mut |row| got.push(row));
                assert_eq!(got, want);
            }
            let rounds = if cfg!(heap_peak) { 1 } else { 9 };
            for round in 0..rounds {
                for step in 0..3 {
                    let grant = [0, 1, 64][(step + round) % 3];
                    print!("{label} {goal} {grant}");
                    measure(
                        round,
                        || {
                            run(grant, &mut |row| {
                                black_box(row);
                            })
                        },
                        repeat,
                    );
                }
            }
        }
    }
}
