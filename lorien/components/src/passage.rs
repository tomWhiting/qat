//! Approach a place in its parent's coordinates. The caller owns the
//! destination, the travelling time and the detail within each place.
use lorien::{Area, Error, Frame, Point, Trace};

/// Hold the starting point under the pointer, then release towards centre.
/// The picked subject stays fixed for the journey, including on reversal.
///
/// # Errors
/// Rejects invalid frames, anchors outside the parent, zoom ratios
/// outside (0, 1] and progress outside the unit interval.
pub fn approach(
    size: Point,
    anchor: Point,
    pointer: Point,
    ratio: f64,
    progress: f64,
) -> Result<Frame, Error> {
    Approach {
        anchor,
        pointer,
        ratio,
        attraction: Attraction::Gentle,
    }
    .frame(size, progress)
}

/// Capture the chosen subject and pointer in parent fractions at pickup.
/// Only the allotted size and progress change during the approach.
#[derive(Clone, Copy, Debug)]
pub struct Approach {
    pub anchor: Point,
    pub pointer: Point,
    pub ratio: f64,
    pub attraction: Attraction,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Attraction {
    Straight,
    Gentle,
    Late,
}

impl Approach {
    /// Use unit size for a nested dock and map the result through `Area::at`.
    /// # Errors
    /// Same checked domain as [approach].
    pub fn frame(self, size: Point, progress: f64) -> Result<Frame, Error> {
        let Self {
            anchor,
            pointer,
            ratio,
            attraction,
        } = self;
        if !((0.0..=1.0).contains(&progress) && ratio > 0.0 && ratio <= 1.0) {
            return Err(Error::Fraction);
        }
        let view = Area::rect(Point::default(), size.x, size.y)?;
        let start = view.at(anchor.x, anchor.y)?;
        let scale = ratio.powf(-progress);
        let smooth = |t: f64| t * t * 2_f64.mul_add(-t, 3.);
        let pick = view.at(pointer.x, pointer.y)?;
        if progress >= 1. {
            // A decimal window can round just outside a strict child dock.
            // Keep exact fits. Otherwise reserve only floating-point roundoff
            // at the two edges, without widening the dock's input domain.
            let fit = |at: f64, extent: f64| {
                let half = ratio * 0.5;
                let (lo, hi) = (at - half, at + half);
                let span = extent * scale;
                let origin = at.mul_add(-span, extent * 0.5);
                if lo.mul_add(span, origin) >= 0. && hi.mul_add(span, origin) <= extent {
                    return (origin, span);
                }
                let pad = 4. * f64::EPSILON * span;
                let inner = 2_f64.mul_add(-pad, extent) / (hi - lo);
                (lo.mul_add(-inner, pad), inner)
            };
            let (x, w) = fit(anchor.x, size.x);
            let (y, h) = fit(anchor.y, size.y);
            if !(w > 0. && h > 0.) {
                return Err(Error::Precision);
            }
            return Frame::new(Point::new(x, y), Point::new(w, 0.), Point::new(0., h));
        }
        let position = if attraction == Attraction::Straight {
            start.toward(view.at(0.5, 0.5)?, progress)
        } else {
            let settle = smooth(if attraction == Attraction::Late {
                progress.powi(3)
            } else {
                progress
            });
            let near = pick.toward(start, scale);
            near.toward(view.at(0.5, 0.5)?, settle)
        };
        Frame::new(
            Point::new(
                start.x.mul_add(-scale, position.x),
                start.y.mul_add(-scale, position.y),
            ),
            Point::new(size.x * scale, 0.0),
            Point::new(0.0, size.y * scale),
        )
    }
}
/// Four arcs with up to 64 intervals each, four tangents and closure.
pub const CAPACITY: usize = 261;

/// Available row width as a fraction of the view.
///
/// At zero the place is an ellipse. The straight sides lengthen until
/// the ellipse's four quarter arcs have shrunk into the viewport corners.
///
/// # Errors
/// Both arguments must be fractions.
pub fn span(v: f64, progress: f64) -> Result<f64, Error> {
    if !(0.0..=1.0).contains(&progress) || !(0.0..=1.0).contains(&v) {
        return Err(Error::Fraction);
    }
    let r = 1. - progress;
    let dy = (v.mul_add(2., -1.).abs() - progress).max(0.);
    Ok(progress + ((r - dy).max(0.) * (r + dy)).sqrt())
}

/// Closed boundary of the opening. Sample only the curved portions.
/// Always include both ends of each straight side.
///
/// # Errors
/// Invalid frames, indistinguishable geometry, or a curve that needs more
/// than the vertex budget for a quarter logical pixel of chord error.
pub fn perimeter(centre: Point, size: Point, progress: f64) -> Result<Trace<CAPACITY>, Error> {
    span(0.5, progress)?;
    let origin = Point::new(
        size.x.mul_add(-0.5, centre.x),
        size.y.mul_add(-0.5, centre.y),
    );
    let area = Area::rect(origin, size.x, size.y)?;
    let r = (1. - progress) * 0.5;
    let radius = size.x.max(size.y) * r;
    let steps = (1_u8..=64)
        .find(|&steps| {
            let half = std::f64::consts::FRAC_PI_4 / f64::from(steps);
            radius * half * half * 0.5 <= 0.25
        })
        .ok_or(Error::Capacity)?;
    let mut vertices = [Point::default(); CAPACITY];
    let mut count = 0;
    for quadrant in 0..4 {
        for step in 0..=steps {
            let (sin, cos) = if step == 0 {
                (0., 1.)
            } else if step == steps {
                (1., 0.)
            } else {
                (std::f64::consts::FRAC_PI_2 * f64::from(step) / f64::from(steps)).sin_cos()
            };
            let (u, v) = match quadrant {
                0 => (r.mul_add(cos - 1., 1.), r.mul_add(sin - 1., 1.)),
                1 => (r * (1. - sin), r.mul_add(cos - 1., 1.)),
                2 => (r * (1. - cos), r * (1. - sin)),
                _ => (r.mul_add(sin - 1., 1.), r * (1. - cos)),
            };
            vertices[count] = area.at(u, v)?;
            count += 1;
        }
    }
    vertices[count] = vertices[0];
    let line = Trace::through(&vertices[..=count])?;
    line.line().enclose()?;
    Ok(line)
}
