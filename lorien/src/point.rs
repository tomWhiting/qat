use crate::{Error, mix};

/// A position or displacement. Geometry constructors check the coordinate budget.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub(crate) fn check(self) -> Result<Self, Error> {
        if self.x.abs() <= 1e12 && self.y.abs() <= 1e12 {
            Ok(self)
        } else {
            Err(Error::Coordinate)
        }
    }

    #[must_use]
    pub fn distance(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    /// Interpolate, or extrapolate beyond either end.
    #[must_use]
    pub fn toward(self, other: Self, fraction: f64) -> Self {
        Self::new(
            mix(self.x, other.x, fraction),
            mix(self.y, other.y, fraction),
        )
    }

    pub(crate) const fn difference(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
    pub(crate) fn cross(self, other: Self) -> f64 {
        // Recover the rounding error of the unfused product. Without it
        // even a vector crossed with itself can have a nonzero determinant.
        let product = self.y * other.x;
        let residual = (-self.y).mul_add(other.x, product);
        self.x.mul_add(other.y, -product) + residual
    }
}

/// An origin and two independent displacement vectors. Reflection is allowed.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    origin: Point,
    across: Point,
    down: Point,
    inverse: f64,
}

// One part per million of the local square after composing frames and
// divisions, or of the selected edge when recovering a projection.
pub const MAX_ERROR: f64 = 1e-6;

impl Frame {
    pub(crate) fn spans(self) -> Point {
        let zero = Point::default();
        Point::new(self.across.distance(zero), self.down.distance(zero))
    }

    pub(crate) fn tolerance(self) -> Point {
        // Carry coordinate error through the absolute inverse basis. Offsets
        // matter. A tiny frame far from the origin can lose an entire column.
        let column = self.across;
        let row = self.down;
        let x = self.origin.x.abs() + column.x.abs() + row.x.abs();
        let y = self.origin.y.abs() + column.y.abs() + row.y.abs();
        let scale = 8.0 * f64::EPSILON * self.inverse.abs();
        Point::new(
            x.mul_add(row.y.abs(), y * row.x.abs()) * scale,
            x.mul_add(column.y.abs(), y * column.x.abs()) * scale,
        )
    }

    /// # Errors
    /// Refuses out-of-range corners, collapsed or numerically singular bases.
    pub fn new(origin: Point, across: Point, down: Point) -> Result<Self, Error> {
        origin.check()?;
        across.check()?;
        down.check()?;
        let det = across.cross(down);
        let scale = across
            .x
            .abs()
            .max(across.y.abs())
            .max(down.x.abs())
            .max(down.y.abs());
        if det.abs() <= 1e-10 * scale * scale
            || !det.recip().is_finite()
            || det.abs() <= 64.0 * f64::EPSILON * scale * origin.x.abs().max(origin.y.abs())
        {
            return Err(Error::Precision);
        }
        let frame = Self {
            origin,
            across,
            down,
            inverse: det.recip(),
        };
        let error = frame.tolerance();
        if error.x.max(error.y) > MAX_ERROR {
            return Err(Error::Precision);
        }
        for (x, y) in [(1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            frame.at(Point::new(x, y)).check()?;
        }
        Ok(frame)
    }

    /// Apply the frame to a position, including positions outside its unit square.
    #[must_use]
    pub const fn at(self, p: Point) -> Point {
        Point::new(
            self.down
                .x
                .mul_add(p.y, self.across.x.mul_add(p.x, self.origin.x)),
            self.down
                .y
                .mul_add(p.y, self.across.y.mul_add(p.x, self.origin.y)),
        )
    }

    /// Recover the original position, including positions outside the unit square.
    #[must_use]
    pub fn local(self, p: Point) -> Point {
        let d = p.difference(self.origin);
        Point::new(
            d.cross(self.down) * self.inverse,
            self.across.cross(d) * self.inverse,
        )
    }

    /// Place another frame inside this one.
    /// # Errors
    /// The same bounds and conditioning checks as [`Self::new`] apply after composition.
    pub fn place(self, child: Self) -> Result<Self, Error> {
        let vector = |v: Point| {
            Self {
                origin: Point::default(),
                ..self
            }
            .at(v)
        };
        Self::new(
            self.at(child.origin),
            vector(child.across),
            vector(child.down),
        )
    }
}

impl From<[f64; 2]> for Point {
    fn from([x, y]: [f64; 2]) -> Self {
        Self::new(x, y)
    }
}

impl From<Point> for [f64; 2] {
    fn from(p: Point) -> Self {
        [p.x, p.y]
    }
}
