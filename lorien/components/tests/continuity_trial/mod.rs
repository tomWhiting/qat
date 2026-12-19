//! A caller of measured lines. Neither the clock nor the choice of route
//! enters the measurement. The same borrowed span serves paint and input.
use lorien::{Error, Frame, Knot, Line, Point};
use lorien_components::Attachment;

pub const KNOTS: usize = 65;
const MAX_BEND: f64 = 96.;
const MAX_STRETCH: f64 = 2.;

/// A station fixture. The facing rim points bound a strip outside both
/// disks. A quadratic with control point on its bisector stays in the strip.
#[derive(Clone, Copy)]
pub struct Link {
    start: Point,
    end: Point,
    offset: Point,
}

impl Link {
    pub fn between((a, r): (Point, f64), (b, s): (Point, f64), bend: f64) -> Result<Self, Error> {
        let separation = a.distance(b);
        if !(separation.is_finite() && r >= 0. && s >= 0. && bend.abs() <= MAX_BEND) {
            return Err(Error::Coordinate);
        }
        if separation <= r + s {
            return Err(Error::Crossing);
        }
        Ok(Self {
            start: a.toward(b, r / separation),
            end: b.toward(a, s / separation),
            offset: Point::new(
                (a.y - b.y) * bend / separation,
                (b.x - a.x) * bend / separation,
            ),
        })
    }

    pub fn at(self, t: f64) -> Point {
        let p = self.start.toward(self.end, t);
        let lift = 4. * t * (1. - t);
        Point::new(
            self.offset.x.mul_add(lift, p.x),
            self.offset.y.mul_add(lift, p.y),
        )
    }

    /// On each of n equal parameter intervals, the maximum difference
    /// from the chord is |bend| / n². Budget for the whole movement so a
    /// one-pixel resize cannot switch the sampling density mid-bend.
    pub fn measure(self, scratch: &mut [Knot], scale: f64) -> Result<Line<'_>, Error> {
        if !scale.is_finite() || scale <= 0. {
            return Err(Error::Coordinate);
        }
        let n = [1u16, 2, 4, 8, 16, 32, 64]
            .into_iter()
            .find(|&n| MAX_BEND * MAX_STRETCH * scale <= 0.25 * f64::from(n).powi(2))
            .ok_or(Error::Capacity)?;
        let slots = scratch.get_mut(..=usize::from(n)).ok_or(Error::Capacity)?;
        Line::sample(slots, |t| self.at(t))
    }
}

/// The caller supplies the source key. Fractions describe the full
/// measured route before any piece moves, even after nested cuts.
#[derive(Clone, Copy, Debug)]
pub struct Piece<'a> {
    key: u64,
    span: [f64; 2],
    line: Line<'a>,
    pose: Option<Frame>,
}

impl<'a> Piece<'a> {
    pub const fn new(key: u64, line: Line<'a>) -> Self {
        Self {
            key,
            span: [0., 1.],
            line,
            pose: None,
        }
    }

    fn address(self, fraction: f64) -> f64 {
        let [lo, hi] = self.span;
        if fraction > 0.5 {
            (lo - hi).mul_add(1. - fraction, hi)
        } else {
            (hi - lo).mul_add(fraction, lo)
        }
    }

    pub fn split(self, fraction: f64) -> Result<[Self; 2], Error> {
        let [left, right] = self.line.split(fraction)?;
        let cut = self.address(fraction);
        let [lo, hi] = self.span;
        if fraction > 0. && fraction < 1. && (cut <= lo || cut >= hi) {
            return Err(Error::Precision);
        }
        Ok([
            Self {
                line: left,
                span: [lo, cut],
                ..self
            },
            Self {
                line: right,
                span: [cut, hi],
                ..self
            },
        ])
    }

    #[expect(
        clippy::float_cmp,
        reason = "an approximate source address could bridge a gap"
    )]
    pub fn join(self, next: Self) -> Result<Self, Error> {
        if self.key != next.key
            || self.pose.is_some()
            || next.pose.is_some()
            || self.span[1] != next.span[0]
        {
            return Err(Error::Unrelated);
        }
        Ok(Self {
            line: self.line.join(next.line)?,
            span: [self.span[0], next.span[1]],
            ..self
        })
    }

    /// Move one span by mapping its two ends. Rotation and uniform scale
    /// preserve nearest points, so no second input geometry is necessary.
    pub fn place(self, start: Point, end: Point) -> Result<Self, Error> {
        let a = self.line.at(0.)?.point;
        let b = self.line.at(1.)?.point;
        if (start, end) == (a, b) {
            return Ok(Self { pose: None, ..self });
        }
        let d = a.distance(b);
        let length = start.distance(end);
        if d == 0. || length == 0. {
            return Err(Error::Precision);
        }
        if length > MAX_STRETCH * d {
            return Err(Error::Capacity);
        }
        let axis = Point::new((b.x - a.x) / d, (b.y - a.y) / d);
        let target = Point::new((end.x - start.x) / d, (end.y - start.y) / d);
        let axis = Point::new(
            axis.x.mul_add(target.x, axis.y * target.y),
            axis.x.mul_add(target.y, -axis.y * target.x),
        );
        let normal = Point::new(-axis.y, axis.x);
        let offset = Frame::new(Point::default(), axis, normal)?.at(a);
        let origin = Point::new(start.x - offset.x, start.y - offset.y);
        Ok(Self {
            pose: Some(Frame::new(origin, axis, normal)?),
            ..self
        })
    }

    fn project(self, p: Point) -> Point {
        self.pose.map_or(p, |frame| frame.at(p))
    }

    pub fn anchor(self, fraction: f64) -> Result<Point, Error> {
        Ok(self.project(Attachment::Carry.place(self.line, fraction, Point::default())?))
    }

    /// Start a separate stroke for each invocation. Never connect the
    /// last vertex of one interval to the first of the next.
    pub fn stroke(self, mut emit: impl FnMut(Point)) {
        self.line.walk(|p, _| emit(self.project(p)));
    }

    pub fn pick(self, query: Point) -> Result<(u64, f64, Point), Error> {
        let local = self.pose.map_or(query, |frame| frame.local(query));
        // Inverting a rendered endpoint can round it just inside a tiny
        // final segment. Recover only an exact match in display space.
        let hit = match self.line.nearest(local) {
            Err(Error::Precision) if self.pose.is_some() => {
                for end in [0., 1.] {
                    if self.anchor(end)? == query {
                        return Ok((self.key, self.address(end), query));
                    }
                }
                return Err(Error::Precision);
            }
            result => result?,
        };
        Ok((
            self.key,
            self.address(hit.fraction),
            self.project(hit.point),
        ))
    }
}
