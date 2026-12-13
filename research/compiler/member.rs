//! Warm membership on R51 inputs and, optionally, the complete records
//! in a bounded JSONL prefix from stdin. Emit only aggregate counts.
use super::*;
use keys::{Hybrid, Keys};
use lodestone_jq::{Error, Output, Plan};
use std::cell::Cell;
use std::hint::black_box;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

struct Witness<'a>(&'a native::Direct<'a>, Cell<usize>, Cell<usize>);
impl Keys for Witness<'_> {
    fn element(&self, bytes: &[u8], plan: &Plan<'_>) -> u64 {
        let w = self.0.element(bytes, plan);
        if bytes.first() == Some(&b']') {
            return w;
        }
        let count = if w == 0 { &self.2 } else { &self.1 };
        count.set(count.get() + 1);
        w
    }
}

fn decide<'a>(mut pull: impl FnMut() -> Result<Option<Output<'a>>, Error>) -> Result<bool, Error> {
    while let Some(o) = pull()? {
        if !matches!(o.raw(), b"null" | b"false") {
            return Ok(true);
        }
    }
    Ok(false)
}

fn compare(case: &str, filter: &str, records: &[&[u8]]) {
    let q = Query::compile(filter).unwrap();
    let plan = q.lower().unwrap();
    let direct = native::Direct::new(&plan).unwrap();
    let witness = Witness(&direct, Cell::new(0), Cell::new(0));
    let narrow = Witness(&direct, Cell::new(0), Cell::new(0));
    let installed = native::Element::new(&plan).unwrap();
    let limits = Limits::default();
    let stop = AtomicBool::new(false);
    let cancelled = || black_box(&stop).load(Ordering::Relaxed);
    let run = |engine: &str, v: Value<'_>| {
        macro_rules! fused {
            ($k:expr) => {{
                let kernel = $k;
                let mut run = Fused::new(&plan, kernel, v, limits);
                decide(|| run.pull(cancelled))
            }};
        }
        match engine {
            "reader" => q.any_truthy(v, limits, cancelled),
            "vm" => {
                let mut run = q.run(v, limits);
                decide(|| run.pull(cancelled))
            }
            "witness" => fused!(&witness),
            "narrow" => fused!(&Hybrid::<_, 128, true>(&narrow)),
            "walk" => fused!(&Hybrid::<_, 0, true>(&Decoded)),
            "hybrid" => fused!(&Hybrid::<_, 128, true>(&direct)),
            "wide" => fused!(&Hybrid::<_, 4096>(&direct)),
            "portable" => fused!(&Hybrid::<_, 128, true>(&flat::Flat)),
            "direct" => fused!(&direct),
            "installed" => fused!(&installed),
            "flat" => fused!(&flat::Flat),
            _ => unreachable!(),
        }
    };
    let mut order = [
        "vm",
        "reader",
        "flat",
        "direct",
        "installed",
        "walk",
        "portable",
        "hybrid",
        "wide",
    ];
    let mut hits = 0;
    let mut errors = 0;
    for record in records {
        let v = Value::parse(record).unwrap();
        let expected = run("vm", v);
        hits += usize::from(expected == Ok(true));
        errors += usize::from(expected.is_err());
        for engine in order.into_iter().skip(1).chain(["witness", "narrow"]) {
            assert!(run(engine, v) == expected, "{case} {engine} diverged");
        }
    }
    let bytes = records.iter().map(|v| v.len()).sum::<usize>();
    assert!(bytes > 0);
    println!(
        "coverage {case} {} {bytes} {hits} {errors} {} {} {} {}",
        records.len(),
        witness.1.get(),
        witness.2.get(),
        narrow.1.get(),
        narrow.2.get()
    );
    let reps = (1_000_000 / bytes).max(1);
    for _ in 0..order.len() {
        order.rotate_left(1);
        for engine in order {
            let start = Instant::now();
            for _ in 0..reps {
                for record in records {
                    let v = Value::parse_with(black_box(record), cancelled).unwrap();
                    let _ = black_box(run(engine, v));
                }
            }
            println!(
                "membership {case} {engine} {:.2}",
                start.elapsed().as_nanos() as f64 / reps as f64
            );
        }
    }
}

pub fn run() {
    for (case, data) in corpus() {
        compare(case, FILTER, &[data.as_bytes()]);
    }
    let mut data = Vec::new();
    std::io::stdin()
        .take(32 << 20)
        .read_to_end(&mut data)
        .unwrap();
    if data.is_empty() {
        return;
    }
    // Prepare outside timing. The lowered shape takes a single root
    // field before iteration, so supply nested message objects as roots.
    let mut rows = data.split(|&b| b == b'\n');
    rows.next_back();
    let messages: Vec<_> = rows
        .filter_map(|row| {
            let v = Value::parse(row).ok()?;
            let message = v
                .children()
                .filter(|c| c.key.is_some_and(|k| k.equals_str("message")))
                .last()?
                .value;
            let content = message
                .children()
                .filter(|c| c.key.is_some_and(|k| k.equals_str("content")))
                .last()?
                .value;
            (content.raw()[0] == b'[').then_some(message.raw())
        })
        .collect();
    compare(
        "sample",
        r#".content[]|select(.type=="text")|.text"#,
        &messages,
    );
}
