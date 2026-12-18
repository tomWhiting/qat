//! A point on one boundary sets the end of the next, twice.
//! Everything, including the inverse for a drag, uses the public geometry.
#![deny(unsafe_code)]

use lorien::{Area, Division, Error, Knot, Line, Point, Trace};
use std::f64::consts::TAU;

#[expect(
    unsafe_code,
    reason = "Scalar exports for native and Wasm. No unsafe blocks or incoming pointers."
)]
mod bridge;
#[cfg(test)]
mod tests;

const STEPS: u16 = 64;
const N: usize = STEPS as usize + 1;
type Stroke = [[f64; 2]; N];

// Keep the borrows inside one evaluation. The caller chooses which positions to read.
fn weave<T>(
    page: &Area<'_>,
    [bend, branch, fork]: [f64; 3],
    read: impl FnOnce([&Division<'_>; 3], [&Area<'_>; 4]) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut knots = [Knot::default(); N];
    let spine = Line::sample(&mut knots, |t| {
        let base = (0.55 - bend).mul_add(t, bend);
        Point::new(0.12_f64.mul_add((TAU * t).sin(), base), t)
    })?;
    let first = page.divide(spine)?;
    let [west, east] = first.parts();

    let across = Trace::<2>::through(&[[0., 0.31], [1., branch]])?;
    let second = west.divide(across.line())?;
    let [north, south] = second.parts();

    let down = Trace::<2>::through(&[[fork, 0.], [0.38, 1.]])?;
    let third = south.divide(down.line())?;
    let [left, right] = third.parts();
    read([&first, &second, &third], [&east, &north, &left, &right])
}

fn sample(out: &mut Stroke, f: impl Fn(f64) -> Result<Point, Error>) -> Result<(), Error> {
    for (i, point) in (0..=STEPS).zip(out) {
        *point = f(f64::from(i) / f64::from(STEPS))?.into();
    }
    Ok(())
}

fn draw(page: &Area<'_>, positions: [f64; 3], out: &mut [Stroke]) -> Result<(), Error> {
    let [first, second, third, fields @ ..] = out else {
        return Err(Error::Capacity);
    };
    let count = u16::try_from(fields.len() / 4).map_err(|_| Error::Capacity)?;
    if count == 0 || fields.len() % 4 != 0 {
        return Err(Error::Capacity);
    }
    weave(page, positions, |[a, b, c], areas| {
        sample(first, |t| a.edge(t))?;
        sample(second, |t| b.edge(t))?;
        sample(third, |t| c.edge(t))?;
        // Equal intervals in each region show how much local space stretches.
        for (i, (area, lines)) in areas
            .into_iter()
            .zip(fields.chunks_mut(usize::from(count)))
            .enumerate()
        {
            for (j, line) in (1..=count).zip(lines) {
                let f = f64::from(j) / (f64::from(count) + 1.);
                sample(line, |t| if i == 1 { area.at(t, f) } else { area.at(f, t) })?;
            }
        }
        Ok(())
    })
}

fn drag(page: &Area<'_>, positions: [f64; 3], index: u32, p: Point) -> Result<f64, Error> {
    if index == 0 {
        let top = Trace::<2>::through(&[page.at(0., 0.)?, page.at(1., 0.)?])?;
        return Ok(top.line().nearest(p)?.fraction);
    }
    weave(page, positions, |[a, b, _], _| {
        let (route, address) = match index {
            1 => (a, positions[1]),
            2 => (b, positions[2]),
            _ => return Err(Error::Fraction),
        };
        let mut path = [[0.; 2]; N];
        sample(&mut path, |t| route.edge(t))?;
        let trace = Trace::<N>::through(&path)?;
        let project = |point: Point| {
            let nearest = trace.line().nearest(point);
            // A pointer one rounding step from a drawn knot can have no
            // distinct fraction. Only accept a coincident knot in that case.
            if matches!(nearest, Err(Error::Precision)) {
                let i = (0..=STEPS)
                    .find(|&i| point.distance(path[usize::from(i)].into()) <= 1e-9)
                    .ok_or(Error::Precision)?;
                return Ok(f64::from(i) / f64::from(STEPS));
            }
            let hit = nearest?;
            let q = route.parent().local(hit.point)?;
            Ok::<_, Error>(if index == 1 { q.y } else { q.x })
        };
        // A true junction can lie between the sampled chords. Measure the
        // change from pickup on that same fixed drawing, without resampling it.
        let delta = project(p)? - project(route.edge(address)?)?;
        Ok((address + delta).clamp(0., 1.))
    })
}
