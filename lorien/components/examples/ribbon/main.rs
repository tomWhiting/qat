//! One strand pattern sampled three ways. The two hosts consume the same
//! ordered stream of [x, y, end x, end y, radius, red, green, blue].
#![deny(unsafe_code)]
use lorien::{Error, Knot, Line, Point};
use lorien_components::Attachment;
use std::f64::consts::{PI, TAU};

mod bend;
#[expect(
    unsafe_code,
    reason = "Unique exports. Only scalars enter. Borrowed outputs have explicit copy deadlines."
)]
mod bridge;

type Stroke = [f32; 8];
const BUDGET: usize = 2560;
// Include the centre exactly. Strand directions come from the smooth source.
const KN: usize = 513;

#[derive(Clone, Copy)]
struct View {
    along: f64,
    across: f64,
    vertical: bool,
}

impl View {
    fn new(w: f64, h: f64) -> Result<Self, Error> {
        if ![w, h].into_iter().all(|x| (120.0..=16384.).contains(&x)) {
            return Err(Error::Coordinate);
        }
        Ok(Self {
            along: w.max(h),
            across: w.min(h),
            vertical: w < h,
        })
    }
    fn span(self) -> f64 {
        (self.along * 0.88).min(self.across * 3.4)
    }
    fn rise(self) -> f64 {
        (self.span() * 0.19).min(self.across * 0.32)
    }
    fn screen(self, p: Point) -> Point {
        if self.vertical {
            Point::new(self.across - p.y, p.x)
        } else {
            p
        }
    }
    fn move_by(self, start: f64, dx: f64, dy: f64) -> Result<f64, Error> {
        if !(-1.0..=1.).contains(&start) || !dx.is_finite() || !dy.is_finite() {
            return Err(Error::Fraction);
        }
        let change = if self.vertical { dx } else { -dy };
        Ok((start + change / self.rise()).clamp(-1., 1.))
    }
}

struct Painter<'a> {
    view: View,
    out: &'a mut [Stroke],
    used: usize,
}

impl Painter<'_> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Only the final screen coordinates and ink go to the GPU. The viewport is bounded to 16384."
    )]
    fn stroke(&mut self, a: Point, b: Point, r: f64, c: [f32; 3]) -> Result<(), Error> {
        let a = self.view.screen(a);
        let b = self.view.screen(b);
        *self.out.get_mut(self.used).ok_or(Error::Capacity)? = [
            a.x as f32, a.y as f32, b.x as f32, b.y as f32, r as f32, c[0], c[1], c[2],
        ];
        self.used += 1;
        Ok(())
    }

    fn strands(
        &mut self,
        line: Line<'_>,
        at: f64,
        how: Attachment,
        ink: [f32; 3],
        bend: f64,
    ) -> Result<(), Error> {
        let size = self.view.span() * 0.134;
        let width = (size / 185.).clamp(0.52, 1.6);
        // At a single x all ribs share a frame. Project both extremities
        // once, then interpolate across that straight local interval.
        let v = self.view;
        let cross_section = |i: u16| -> Result<_, Error> {
            let t = f64::from(i) / 48.;
            let x = 2.0_f64.mul_add(t, -1.) * size;
            let y = (PI * t).sin() * size * 0.32;
            let place = |dy| {
                how.place_with(line, at, Point::new(x, dy), |hit| {
                    // dy/dx of the same cosine used to measure this route.
                    let phase = TAU * (v.along.mul_add(-0.5, hit.point.x) / v.span() + 0.5);
                    Point::new(v.span(), -TAU * bend * v.rise() * phase.sin())
                })
            };
            Ok((place(-y)?, place(y)?))
        };
        let mut before = cross_section(0)?;
        for i in 1..=48 {
            let next = cross_section(i)?;
            for rib in -7_i16..=7 {
                let t = f64::from(rib + 7) / 14.;
                let pigment = ink.map(|c| c * 0.047_f32.mul_add(-f32::from(rib.abs()), 1.));
                self.stroke(
                    before.0.toward(before.1, t),
                    next.0.toward(next.1, t),
                    width,
                    pigment,
                )?;
            }
            before = next;
        }
        Ok(())
    }

    fn draw(&mut self, bend: f64) -> Result<(), Error> {
        if !(-1.0..=1.).contains(&bend) {
            return Err(Error::Fraction);
        }
        let v = self.view;
        let mut scratch = [Knot::default(); KN];
        let line = Line::sample(&mut scratch, |t| {
            Point::new(
                v.span().mul_add(t - 0.5, v.along * 0.5),
                (bend * v.rise()).mul_add((TAU * t).cos(), v.across * 0.5),
            )
        })?;
        let mut previous = line.at(0.)?.point;
        for i in 1..=256 {
            let p = line.at(f64::from(i) / 256.)?.point;
            self.stroke(previous, p, 0.85, [0.64, 0.73, 0.8])?;
            previous = p;
        }
        for at in [0., 1.] {
            let p = line.at(at)?.point;
            self.stroke(p, p, 3., [0.86, 0.9, 0.95])?;
        }
        for (at, how, c) in [
            (0.18, Attachment::Carry, [1., 0.72, 0.39]),
            (0.5, Attachment::Bend, [0.35, 0.95, 0.84]),
            (0.82, Attachment::Turn, [0.56, 0.72, 1.]),
        ] {
            self.strands(line, at, how, c, bend)?;
        }
        let p = line.at(0.5)?.point;
        for (radius, ink) in [
            (15., [0.04, 0.07, 0.12]),
            (12., [0.95, 1., 1.]),
            (10., [0.04, 0.07, 0.12]),
            (4., [0.35, 0.95, 0.84]),
        ] {
            self.stroke(p, p, radius, ink)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
