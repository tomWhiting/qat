use super::*;
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(heap_peak))]
use std::time::Instant;

#[cfg(not(heap_peak))]
fn measure<T>(label: &str, iterations: usize, mut op: impl FnMut() -> T) {
    let start = Instant::now();
    for _ in 0..iterations {
        black_box(op());
    }
    println!(
        "{label} {:.2}",
        start.elapsed().as_nanos() as f64 / iterations as f64
    );
}
#[cfg(heap_peak)]
fn measure<T>(label: &str, _: usize, op: impl FnOnce() -> T) {
    let (_, calls, bytes, peak) = heap::peak(op);
    println!("{label} {calls} {bytes} {peak}");
}

pub fn run() {
    let q = Query::compile(black_box(FILTER)).unwrap();
    let compact = small::Query::compile(black_box(FILTER)).unwrap();
    let plan = q.lower().unwrap();
    let words = constants(&plan).unwrap();
    #[cfg(native)]
    let native = Native::new(words).unwrap();
    #[cfg(native)]
    let element = native::Element::new(&plan).unwrap();
    #[cfg(native)]
    let direct = native::Direct::new(&plan).unwrap();
    let engines = [
        #[cfg(native)]
        "direct",
        "flat",
        #[cfg(native)]
        "element",
        "vm",
        "small",
        "fused",
        "packed",
        #[cfg(native)]
        "stencil",
    ];
    let stop = AtomicBool::new(false);
    let cancelled = || black_box(&stop).load(Ordering::Relaxed);
    let limits = Limits::default();
    let rounds = if cfg!(heap_peak) { 1 } else { 9 };
    for _ in 0..rounds {
        measure("compile", 10000, || {
            Query::compile(black_box(FILTER)).unwrap()
        });
        measure("lower", 50000, || black_box(&q).lower().unwrap());
        measure("pack", 50000, || constants(black_box(&plan)).unwrap());
        #[cfg(native)]
        measure("install+release", 100, || {
            drop(black_box(Native::new(black_box(words)).unwrap()))
        });
    }
    // Include lowering, patch, first execution and release for one batch.
    // Query compilation and JSON validation are common and already paid.
    #[cfg(native)]
    {
        let doc = &corpus()[0].1;
        let v = Value::parse(doc.as_bytes()).unwrap();
        for count in [1, 16, 64, 256, 512, 1024, 4096] {
            let mut order = [
                "vm", "packed", "stencil", "flat", "direct", "element", "tier",
            ];
            for _ in 0..rounds {
                order.rotate_left(1);
                for engine in order {
                    let label = format!("batch {count} {engine}");
                    measure(&label, (3000 / count).clamp(12, 200), || {
                        macro_rules! batch {
                            ($cursor:expr) => {
                                for _ in 0..count {
                                    let mut run = $cursor;
                                    while let Some(o) = run.pull(cancelled).unwrap() {
                                        black_box(o);
                                    }
                                    black_box(run.remaining_work());
                                }
                            };
                        }
                        let q = black_box(&q);
                        if engine == "vm" {
                            batch!(q.run(black_box(v), limits));
                            return;
                        }
                        let plan = q.lower().unwrap();
                        if engine == "direct" {
                            let code = native::Direct::new(&plan).unwrap();
                            batch!(Fused::new(&plan, &code, black_box(v), limits));
                            return;
                        }
                        if engine == "flat" {
                            batch!(Fused::new(&plan, &flat::Flat, black_box(v), limits));
                            return;
                        }
                        if engine == "tier" {
                            let tier = tier::Tier::new(&plan, tier::TRIAL_BYTES);
                            batch!(Fused::new(&plan, &tier, black_box(v), limits));
                            return;
                        }
                        if engine == "element" {
                            let code = native::Element::new(&plan).unwrap();
                            batch!(Fused::new(&plan, &code, black_box(v), limits));
                            return;
                        }
                        let words = constants(&plan).unwrap();
                        if engine == "packed" {
                            batch!(Fused::new(&plan, &words, black_box(v), limits));
                        } else {
                            let code = Native::new(words).unwrap();
                            batch!(Fused::new(&plan, &code, black_box(v), limits));
                        }
                    });
                }
            }
        }
    }
    use reuse::{Lifetime::*, Update::*, trial};
    for (name, life) in [("unique", Unique), ("suspended", Suspended), ("dead", Dead)] {
        for i in 0..rounds {
            let mut strategies = [("copy", Copy), ("reuse", Reuse)];
            strategies.rotate_left(i % 2);
            for (strategy, update) in strategies {
                measure(&format!("array {name} {strategy}"), 250, || {
                    trial(black_box(life), update)
                });
            }
        }
    }
    for (case, doc) in corpus() {
        let parsed = Value::parse(doc.as_bytes()).unwrap();
        let reps = (300000 / doc.len()).max(8);
        println!(
            "size {case} {} {} {} {} {} {}",
            doc.len(),
            size_of_val(&q),
            size_of_val(&plan),
            size_of_val(&q.run(parsed, limits)),
            size_of_val(&compact.run(parsed, small::Limits::default())),
            size_of_val(&Fused::new(&plan, &Decoded, parsed, limits))
        );
        for (mode, first, parse) in [
            ("first", true, false),
            ("all", false, false),
            ("member", true, true),
            ("validated", false, true),
        ] {
            for round in 0..rounds {
                for i in 0..engines.len() {
                    let engine = engines[(i + round) % engines.len()];
                    let label = format!("{case} {mode} {engine}");
                    macro_rules! time {
                        ($v:ident,$cursor:expr) => {
                            measure(&label, reps, || {
                                let $v = if parse {
                                    Value::parse_with(black_box(doc.as_bytes()), cancelled).unwrap()
                                } else {
                                    black_box(parsed)
                                };
                                let mut run = $cursor;
                                while let Some(o) = run.pull(cancelled).unwrap() {
                                    black_box(o);
                                    if first && (!parse || !matches!(o.raw(), b"null" | b"false")) {
                                        break;
                                    }
                                }
                                run.remaining_work()
                            })
                        };
                    }
                    match engine {
                        #[cfg(native)]
                        "direct" => time!(v, Fused::new(&plan, &direct, v, limits)),
                        "flat" => time!(v, Fused::new(&plan, &flat::Flat, v, limits)),
                        #[cfg(native)]
                        "element" => time!(v, Fused::new(&plan, &element, v, limits)),
                        "vm" => time!(v, q.run(v, limits)),
                        "small" => time!(v, compact.run(v, small::Limits::default())),
                        "fused" => time!(v, Fused::new(&plan, &Decoded, v, limits)),
                        "packed" => time!(v, Fused::new(&plan, &words, v, limits)),
                        #[cfg(native)]
                        "stencil" => time!(v, Fused::new(&plan, &native, v, limits)),
                        _ => unreachable!(),
                    }
                }
            }
        }
    }
}
