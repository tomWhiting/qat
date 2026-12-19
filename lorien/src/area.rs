use crate::point::MAX_ERROR;
use crate::{Error, Frame, Knot, Line, Point, mix, unit};

/// Maximum number of divisions between a child and its root frame.
pub const MAX_DEPTH: u8 = 24;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Axis {
    /// The line runs from top to bottom. Children are left, right.
    Across,
    /// The line runs from left to right. Children are above, below.
    Down,
}

impl Axis {
    const fn orient(self, p: Point) -> Point {
        match self {
            Self::Across => p,
            Self::Down => Point::new(p.y, p.x),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Cut<'a> {
    axis: Axis,
    line: Line<'a>,
    inside: &'a [Knot],
    head: Point,
    tail: Point,
    reversed: bool,
    // Minimum share across the full curve, for each child.
    shares: [f64; 2],
    slope: f64,
}

impl<'a> Cut<'a> {
    #[expect(
        clippy::float_cmp,
        reason = "Both ends must meet the parent edge exactly, without gaps."
    )]
    fn new(line: Line<'a>) -> Result<Self, Error> {
        let (a, b) = (line.at(0.0)?.point, line.at(1.0)?.point);
        let axis = if a.y.min(b.y) == 0.0 && a.y.max(b.y) == 1.0 {
            Axis::Across
        } else if a.x.min(b.x) == 0.0 && a.x.max(b.x) == 1.0 {
            Axis::Down
        } else {
            return Err(Error::Crossing);
        };
        let line = if axis.orient(a).y < axis.orient(b).y {
            line
        } else {
            line.reverse()
        };
        let head = axis.orient(line.at(0.0)?.point);
        let tail = axis.orient(line.at(1.0)?.point);
        let mut prev = Point::new(head.x, -1.);
        let mut slope = 0.0_f64;
        let mut shares = [1.0_f64, 1.0];
        let mut valid = true;
        line.walk(|p, _| {
            let p = axis.orient(p);
            valid &= p.y > prev.y && p.x > 0.0 && p.x < 1.0;
            slope = slope.max(((p.x - prev.x) / (p.y - prev.y)).abs());
            shares[0] = shares[0].min(p.x);
            shares[1] = shares[1].min(1. - p.x);
            prev = p;
        });
        if !valid {
            return Err(Error::Crossing);
        }
        let lo = line
            .knots
            .partition_point(|k| k.distance <= line.start.min(line.end));
        let hi = line
            .knots
            .partition_point(|k| k.distance < line.start.max(line.end));
        Ok(Self {
            line,
            head,
            tail,
            axis,
            inside: &line.knots[lo..hi],
            reversed: line.start > line.end,
            shares,
            slope,
        })
    }

    fn width(self, y: f64) -> f64 {
        let (a, b) = if self.reversed {
            let i = self.inside.partition_point(|k| self.axis.orient(k.p).y > y);
            (
                self.inside
                    .get(i)
                    .map_or(self.head, |k| self.axis.orient(k.p)),
                self.inside[..i]
                    .last()
                    .map_or(self.tail, |k| self.axis.orient(k.p)),
            )
        } else {
            let i = self.inside.partition_point(|k| self.axis.orient(k.p).y < y);
            (
                self.inside[..i]
                    .last()
                    .map_or(self.head, |k| self.axis.orient(k.p)),
                self.inside
                    .get(i)
                    .map_or(self.tail, |k| self.axis.orient(k.p)),
            )
        };
        mix(a.x, b.x, (y - a.y) / (b.y - a.y))
    }
}

/// A shared division. Both children reproduce the same boundary from the same memory.
#[derive(Debug)]
pub struct Division<'a> {
    parent: &'a Area<'a>,
    cut: Cut<'a>,
    error: Point,
}

impl<'a> Division<'a> {
    /// Directed top to bottom or left to right in the parent's unit square.
    #[must_use]
    pub const fn line(&self) -> Line<'a> {
        self.cut.line
    }

    #[must_use]
    pub const fn axis(&self) -> Axis {
        self.cut.axis
    }

    /// Both children include their shared edge. Use [`Self::pick`] for unique ownership.
    #[must_use]
    pub const fn parts(&self) -> [Area<'_>; 2] {
        [
            Area::Part {
                division: self,
                second: false,
            },
            Area::Part {
                division: self,
                second: true,
            },
        ]
    }

    /// The intact parent is always available, including after deeper divisions.
    #[must_use]
    pub const fn parent(&self) -> &'a Area<'a> {
        self.parent
    }

    /// Project the seam at a fraction of the crossing axis, independent of arc length.
    /// # Errors
    /// Refuses a fraction outside 0..=1.
    pub fn edge(&self, t: f64) -> Result<Point, Error> {
        let y = unit(t)?;
        Ok(self
            .parent
            .map(self.cut.axis.orient(Point::new(self.cut.width(y), y))))
    }

    /// Which child contains a world position? A shared point goes to the first child.
    /// # Errors
    /// Refuses positions outside the parent.
    pub fn pick(&self, p: Point) -> Result<usize, Error> {
        let p = self.cut.axis.orient(self.parent.local(p)?);
        Ok(usize::from(!self.includes(p.x, self.cut.width(p.y), false)))
    }

    // Test both ownership and admission in the parent's coordinates.
    // Dividing by the child's width first can round a tie outside it.
    fn includes(&self, x: f64, width: f64, second: bool) -> bool {
        if second {
            x >= width - self.error.x
        } else {
            x <= width + self.error.x
        }
    }
}

// Absorb only unit-space rounding at the edge. No pixel-sized hit slop in geometry.
fn inside(n: f64, error: f64) -> Result<f64, Error> {
    if (-error..=1.0 + error).contains(&n) {
        Ok(n.clamp(0.0, 1.0))
    } else {
        Err(Error::Outside)
    }
}

/// A local unit square embedded in the world. Its edges can be curved by ancestors.
#[derive(Debug)]
pub enum Area<'a> {
    Root(Frame),
    Part {
        division: &'a Division<'a>,
        second: bool,
    },
}

impl Area<'_> {
    /// # Errors
    /// Rejects non-positive sizes and invalid or singular frames.
    pub fn rect(origin: Point, width: f64, height: f64) -> Result<Self, Error> {
        if width <= 0.0 || height <= 0.0 {
            return Err(Error::Precision);
        }
        Frame::new(origin, Point::new(width, 0.0), Point::new(0.0, height)).map(Self::Root)
    }

    #[must_use]
    pub const fn depth(&self) -> u8 {
        match self {
            Self::Root(_) => 0,
            Self::Part { division, .. } => 1 + division.parent.depth(),
        }
    }

    fn tolerance(&self) -> Point {
        match self {
            Self::Root(frame) => frame.tolerance(),
            Self::Part { division, second } => {
                let share = division.cut.shares[usize::from(*second)];
                division
                    .cut
                    .axis
                    .orient(Point::new(division.error.x / share, division.error.y))
            }
        }
    }

    /// Local rounding allowance at a boundary of constant x ([`Axis::Across`])
    /// or y ([`Axis::Down`]). Use an inclusive comparison against the boundary
    /// plus this value to match the first child's ownership in [`Division::pick`].
    /// This is numerical uncertainty, independent of a control's hit radius.
    #[must_use]
    pub fn boundary_tolerance(&self, axis: Axis) -> f64 {
        self.crossing_error(axis, 0.).x
    }

    fn crossing_error(&self, axis: Axis, slope: f64) -> Point {
        let local = axis.orient(self.tolerance());
        // In the worst direction a small error along the line also moves
        // the crossing by slope × error. Normalising a child amplifies both.
        Point::new(
            4.0_f64.mul_add(f64::EPSILON, slope.mul_add(local.y, local.x)),
            local.y,
        )
    }

    /// Divide across either pair of opposite edges in *local* coordinates.
    /// # Errors
    /// Rejects a fold, a collapsed child, wrong endpoints or exhausted depth.
    pub fn divide<'a>(&'a self, line: Line<'a>) -> Result<Division<'a>, Error> {
        if self.depth() >= MAX_DEPTH {
            return Err(Error::Depth);
        }
        let cut = Cut::new(line)?;
        let error = self.crossing_error(cut.axis, cut.slope);
        if error.x > MAX_ERROR * cut.shares[0].min(cut.shares[1]) {
            return Err(Error::Precision);
        }
        Ok(Division {
            parent: self,
            cut,
            error,
        })
    }

    /// # Errors
    /// Both local coordinates must be in 0..=1.
    pub fn at(&self, u: f64, v: f64) -> Result<Point, Error> {
        Ok(self.map(Point::new(unit(u)?, unit(v)?)))
    }

    fn map(&self, p: Point) -> Point {
        match self {
            Self::Root(frame) => frame.at(p),
            Self::Part { division, second } => {
                let axis = division.cut.axis;
                let q = axis.orient(p);
                let width = division.cut.width(q.y);
                let x = if *second {
                    mix(width, 1.0, q.x)
                } else {
                    mix(0.0, width, q.x)
                };
                division.parent.map(axis.orient(Point::new(x, q.y)))
            }
        }
    }

    /// Recover local coordinates for input or hit testing.
    /// # Errors
    /// Outside positions and out-of-range numbers have no local address.
    pub fn local(&self, p: Point) -> Result<Point, Error> {
        match self {
            Self::Root(frame) => {
                let q = frame.local(p.check()?);
                let e = frame.tolerance();
                Ok(Point::new(inside(q.x, e.x)?, inside(q.y, e.y)?))
            }
            Self::Part { division, second } => {
                let axis = division.cut.axis;
                let q = axis.orient(division.parent.local(p)?);
                let width = division.cut.width(q.y);
                if !division.includes(q.x, width, *second) {
                    return Err(Error::Outside);
                }
                let x = if *second {
                    (q.x - width) / (1.0 - width)
                } else {
                    q.x / width
                };
                Ok(axis.orient(Point::new(x.clamp(0., 1.), q.y)))
            }
        }
    }
}
