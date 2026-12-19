//! Compare the same 1,024 hits in a bent region with an ordered scan.
//! Neither path stores the rows. The caller holds one page of inputs.
use lorien::{Area, Axis, Error, Point, Trace};
use lorien_components::Rows;
use std::hint::black_box;
use std::time::Instant;

const N: u16 = 1024;

fn trial(
    probes: &[Point],
    mut pick: impl FnMut(Point) -> Result<usize, Error>,
    repeats: u16,
    out: &mut [usize],
) -> Result<f64, Error> {
    let start = Instant::now();
    for _ in 0..repeats {
        for (&p, hit) in black_box(probes).iter().zip(&mut *out) {
            *hit = pick(p)?;
        }
        black_box(&mut *out);
    }
    Ok(start.elapsed().as_secs_f64() * 1e9 / (f64::from(N) * f64::from(repeats)))
}

fn main() -> Result<(), Error> {
    let page = Area::rect(Point::default(), 1440., 900.)?;
    let seam = Trace::<3>::through(&[[0., 0.25], [0.6, 0.81], [1., 0.1]])?;
    let cut = page.divide(seam.line())?;
    let [region, _] = cut.parts();
    let mut probes = [Point::default(); N as usize];
    for (i, p) in (0..N).zip(&mut probes) {
        let v = (f64::from(i.wrapping_mul(40503)) + 0.5) / 65536.;
        *p = region.at(f64::from(i) / f64::from(N), v)?;
    }
    println!("Rows handle {} bytes", size_of::<Rows<'_>>());
    for (count, repeats) in [(3_u16, 64), (256, 16), (4096, 2), (u16::MAX, 1)] {
        let rows = Rows::new(&region, usize::from(count))?;
        let pick = |p| rows.pick(p);
        let scan = |p| {
            let y = region.local(p)?.y;
            let tolerance = region.boundary_tolerance(Axis::Down);
            Ok((1..count)
                .position(|i| y <= f64::from(i) / f64::from(count) + tolerance)
                .unwrap_or_else(|| usize::from(count - 1)))
        };
        let mut expected = [0; N as usize];
        let mut actual = [0; N as usize];
        let mut direct = [0.; 7];
        let mut indexed = [0.; 7];
        for i in 0..7 {
            if i % 2 == 0 {
                direct[i] = trial(&probes, scan, repeats, &mut expected)?;
                indexed[i] = trial(&probes, pick, repeats, &mut actual)?;
            } else {
                indexed[i] = trial(&probes, pick, repeats, &mut actual)?;
                direct[i] = trial(&probes, scan, repeats, &mut expected)?;
            }
            assert_eq!(expected, actual);
        }
        direct.sort_by(f64::total_cmp);
        indexed.sort_by(f64::total_cmp);
        println!(
            "{count} rows · median ns per hit · scan {:.2} · pick {:.2}",
            direct[3], indexed[3]
        );
    }
    Ok(())
}
