//! Identical fractional addresses and the same trace, measured before either reader runs.
use lorien::{Area, Error, Knot, Line, Point};
use std::hint::black_box;
use std::time::Instant;

const COUNT: usize = 8192;
const RUNS: usize = 7;

fn measure(mut query: impl FnMut(f64) -> Point, addresses: &[f64], repeat: u32) -> (f64, f64) {
    let start = Instant::now();
    let mut check = 0.;
    for _ in 0..repeat {
        for &t in black_box(addresses) {
            let point = black_box(query(t));
            check += point.x + point.y;
        }
    }
    let duration = start.elapsed().as_nanos();
    let ns = f64::from(u32::try_from(duration).expect("one sample under 4.29s"));
    (ns / (f64::from(repeat) * 8192.), check)
}
fn quantiles(mut times: [f64; RUNS]) -> (f64, f64, f64) {
    times.sort_by(f64::total_cmp);
    (times[0], times[RUNS / 2], times[RUNS - 1])
}

#[expect(
    clippy::large_stack_arrays,
    reason = "Standalone benchmark uses three bounded arrays under 400 KiB total on the main thread."
)]
fn run<const N: usize>() -> Result<(), Error> {
    let mut data = [Point::default(); N];
    let mut lengths = [0.; N];
    for i in 0..N {
        let t = f64::from(u16::try_from(i).expect("at most 4097 points"))
            / f64::from(u16::try_from(N - 1).expect("at most 4096 intervals"));
        data[i] = Point::new(0.17f64.mul_add((7. * t).sin(), 0.5), t);
        if i > 0 {
            lengths[i] = lengths[i - 1] + data[i - 1].distance(data[i]);
        }
    }
    let mut knots = [Knot::default(); N];
    let line = Line::through(&mut knots, &data)?;
    let root = Area::rect(Point::default(), 2048., 1440.)?;
    let cut = root.divide(line)?;
    let [left, _] = cut.parts();
    let mut addresses = [0.; COUNT];
    let mut seed = 11_u32;
    for address in &mut addresses {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *address = f64::from(seed) / f64::from(u32::MAX);
    }
    let direct = |f: f64| {
        let target = lengths[N - 1] * f;
        for i in 1..N {
            if lengths[i] >= target {
                return data[i - 1].toward(
                    data[i],
                    (target - lengths[i - 1]) / (lengths[i] - lengths[i - 1]),
                );
            }
        }
        data[N - 1]
    };
    let indexed = |f: f64| line.at(f).expect("validated address").point;
    let area = |f: f64| left.at(0.38, f).expect("validated position");
    for &f in &addresses {
        assert!(indexed(f).distance(direct(f)) < 1e-12);
        let q = left.local(area(f))?;
        assert!(q.distance(Point::new(0.38, f)) < 1e-12);
    }
    let mut slow = [0.; RUNS];
    let mut fast = [0.; RUNS];
    let mut inside = [0.; RUNS];
    let repeat = if N < 100 {
        48
    } else if N < 1000 {
        12
    } else {
        2
    };
    for i in 0..RUNS {
        let (a, b) = if i % 2 == 0 {
            (
                measure(direct, &addresses, repeat),
                measure(indexed, &addresses, repeat),
            )
        } else {
            let quick = measure(indexed, &addresses, repeat);
            (measure(direct, &addresses, repeat), quick)
        };
        assert!((a.1 - b.1).abs() < 1e-6);
        slow[i] = a.0;
        fast[i] = b.0;
        inside[i] = black_box(measure(area, &addresses, repeat)).0;
    }
    println!(
        "{N} vertices, ns/query min median max: direct {:?}, indexed {:?}, child {:?}",
        quantiles(slow),
        quantiles(fast),
        quantiles(inside)
    );
    Ok(())
}

fn main() -> Result<(), Error> {
    println!(
        "storage (bytes) knot {} line {} area {} division {}",
        size_of::<Knot>(),
        size_of::<Line<'_>>(),
        size_of::<Area<'_>>(),
        size_of::<lorien::Division<'_>>()
    );
    run::<17>()?;
    run::<257>()?;
    run::<4097>()
}
