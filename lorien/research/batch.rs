//! Same callers, spans, output addresses and scratch. Reverse run order every trial.
use lorien::{Error, Knot, Line, Point};
use std::hint::black_box;
use std::time::Instant;

fn trial<const N: usize>(
    line: Line<'_>,
    batch: bool,
    repeats: u32,
    out: &mut [Point; N],
) -> Result<f64, Error> {
    let count = u16::try_from(N).map_err(|_| Error::Capacity)?;
    let denominator = f64::from(count - 1);
    let start = Instant::now();
    for _ in 0..repeats {
        let l = black_box(line);
        if batch {
            l.distribute(out)?;
        } else {
            for (i, p) in (0..count).zip(out.iter_mut()) {
                *p = l.at(f64::from(i) / denominator)?.point;
            }
        }
        black_box(&mut *out);
    }
    Ok(start.elapsed().as_secs_f64() * 1e9 / (f64::from(repeats) * f64::from(count)))
}

fn compare<const N: usize>(line: Line<'_>, repeats: u32) -> Result<(), Error> {
    let mut direct = [Point::default(); N];
    let mut stepped = [Point::default(); N];
    let mut scalar = [0.; 9];
    let mut batch = [0.; 9];
    for i in 0..9 {
        let trace = if i % 4 < 2 { line } else { line.reverse() };
        if i % 2 == 0 {
            scalar[i] = trial(trace, false, repeats, &mut direct)?;
            batch[i] = trial(trace, true, repeats, &mut stepped)?;
        } else {
            batch[i] = trial(trace, true, repeats, &mut stepped)?;
            scalar[i] = trial(trace, false, repeats, &mut direct)?;
        }
        assert_eq!(direct, stepped);
    }
    scalar.sort_by(f64::total_cmp);
    batch.sort_by(f64::total_cmp);
    println!(
        " → {N} points · median ns per placement · scalar {:.2} · batch {:.2}",
        scalar[4], batch[4]
    );
    Ok(())
}

#[expect(
    clippy::large_stack_arrays,
    reason = "One fixed main-thread scratch of 98,328 bytes in the measurement executable."
)]
fn main() -> Result<(), Error> {
    let mut storage = [Knot::default(); 4097];
    for n in [17, 193, 257, 4097] {
        let line = Line::sample(&mut storage[..n], |t| Point::new(8. * t, (13. * t).cos()))?;
        println!("{n} vertices");
        compare::<193>(line, 512)?;
        compare::<3>(line, 2048)?;
    }
    Ok(())
}
