//! Apply a measured route to local drawing coordinates.
use lorien::{Error, Line, Location, Point};

/// Which movement a composition inherits from a line. Applying it to
/// independent samples also works for a marker or a control's hit area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attachment {
    /// Translate the local origin to the anchor, keeping both axes fixed.
    Carry,
    /// Align the local x axis with the anchor's direction.
    Turn,
    /// Walk x units along the route, then y units along the local normal.
    Bend,
}

impl Attachment {
    /// Place a local offset (in the line's units) at a fraction of measured length.
    /// A positive normal points down on a rightward line in screen coordinates.
    /// Corners use the direction chosen by [`Line::at`]. No smoothing or wrapping.
    ///
    /// # Errors
    /// Rejects invalid coordinates, invalid fractions, an undefined direction
    /// or a nonzero step too small to change the address.
    pub fn place(self, route: Line<'_>, at: f64, offset: Point) -> Result<Point, Error> {
        self.place_with(route, at, offset, |hit| hit.direction)
    }

    /// As [`Self::place`], using a caller-supplied tangent at the measured
    /// location. For a smooth source curve this avoids inheriting corners
    /// introduced by sampling. Carry ignores the tangent.
    ///
    /// # Errors
    /// Same as [`Self::place`]. The direction must be finite and nonzero.
    pub fn place_with(
        self,
        route: Line<'_>,
        at: f64,
        offset: Point,
        tangent: impl FnOnce(Location) -> Point,
    ) -> Result<Point, Error> {
        let valid = |p: Point| p.x.abs() <= 1e12 && p.y.abs() <= 1e12;
        if !valid(offset) {
            return Err(Error::Coordinate);
        }
        let mut anchor = route.at(at)?;
        let Point { mut x, y } = offset;
        if self != Self::Carry && route.length() == 0. {
            return Err(Error::Precision);
        }
        if self == Self::Bend && x != 0. {
            let next = at + x / route.length();
            if (next - at).abs() == 0. {
                return Err(Error::Precision);
            }
            anchor = route.at(next)?;
            x = 0.;
        }
        let d = if self == Self::Carry {
            Point::new(1., 0.)
        } else {
            let raw = tangent(anchor);
            let length = raw.x.hypot(raw.y);
            if !length.is_finite() || length == 0. {
                return Err(Error::Precision);
            }
            Point::new(raw.x / length, raw.y / length)
        };
        let p = Point::new(
            x.mul_add(d.x, (-y).mul_add(d.y, anchor.point.x)),
            x.mul_add(d.y, y.mul_add(d.x, anchor.point.y)),
        );
        valid(p).then_some(p).ok_or(Error::Coordinate)
    }
}
