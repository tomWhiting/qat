#![expect(
    clippy::disallowed_types,
    reason = "Retain 1000 or 10000 pairs and at most 81920 output numbers to keep fixture setup outside the measured frame."
)]
use one_path::{Mode, Path, Result};
use std::{hint::black_box, time::Instant};
fn main() -> Result<()> {
    let count: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .filter(|n| matches!(n, 1000 | 10000))
        .ok_or("expected 1000 or 10000")?;
    let mut pairs = Vec::with_capacity(count);
    for i in 0..count {
        let x = (i % 100) as f64;
        let y = (i / 100) as f64;
        pairs.push((
            Path::circle([x, y], 30. + (i % 21) as f64, 90.)?,
            Path::line([x - 100., y], [x + 100., y])?,
        ));
    }
    let (batch, capacity) = match std::env::args().nth(2).as_deref() {
        Some("batch") => (1000, 81920),
        Some("small") => (125, 10240),
        Some("scalar") | None => (0, 0),
        _ => return Err("expected scalar, batch or small".into()),
    };
    let mut work = Vec::with_capacity(batch);
    let mut scratch = Vec::new();
    scratch.resize(capacity, 0.);
    let mut times = [0.; 30];
    let mut checksum = 0.;
    for frame in 0..35 {
        let start = Instant::now();
        let mut sum = 0.;
        if batch > 0 {
            for chunk in pairs.chunks(batch) {
                work.clear();
                work.extend(chunk.iter().map(|(a, b)| (a, b, 0.5, Mode::Bend)));
                let size = one_path::sample_between(black_box(&work), 1., &mut scratch)?;
                let data = black_box(&scratch[..size]);
                let mut k = 0;
                while k < data.len() {
                    sum += data[k + 2] + data[k + 1];
                    k += 2 + 2 * data[k + 1] as usize;
                }
            }
        } else {
            for pair in &pairs {
                let p = pair.0.between(&pair.1, black_box(0.5), Mode::Bend)?;
                let v = black_box(p.flatten(1.)?);
                sum += v[0][0][0] + v[0].len() as f64;
            }
        }
        if frame >= 5 {
            times[frame - 5] = start.elapsed().as_secs_f64() * 1e3
        }
        checksum = black_box(sum);
    }
    times.sort_by(f64::total_cmp);
    println!(
        "native {count} median {} ms p90 {} ms checksum {checksum}",
        times[14], times[26]
    );
    Ok(())
}
