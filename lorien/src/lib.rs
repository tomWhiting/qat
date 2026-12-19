#![doc = include_str!("../API.md")]
//! Geometry to draw on and to live in. A host supplies identity, colour and time.
//! All lines and subdivisions borrow their storage. Nothing schedules a frame.
#![forbid(unsafe_code)]

mod area;
mod line;
mod motion;
mod point;

pub use area::{Area, Axis, Division, MAX_DEPTH};
pub use line::{Knot, Line, Location, Outline, Trace};
pub use motion::{Journey, Motion, Placement, Slot, Target};
pub use point::{Frame, Point};

/// Refusals leave the caller free to keep its last good geometry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// Non-finite or beyond the coordinate budget.
    Coordinate,
    /// Outside the closed unit interval, including NaN.
    Fraction,
    /// No vertices, too many, or too little scratch.
    Capacity,
    /// A segment or coordinate system cannot be distinguished at this precision.
    Precision,
    /// A line used for containment does not close.
    Open,
    /// The spans are not adjacent parts of the same measured line.
    Unrelated,
    /// A dividing line must span opposite edges, with no folds or zero-width parts.
    Crossing,
    /// The nesting budget is exhausted.
    Depth,
    /// Outside the domain of a mapping.
    Outside,
}

pub(crate) fn unit(t: f64) -> Result<f64, Error> {
    if (0.0..=1.0).contains(&t) {
        Ok(t)
    } else {
        Err(Error::Fraction)
    }
}

pub(crate) fn mix(a: f64, b: f64, t: f64) -> f64 {
    if t <= 0.5 {
        (b - a).mul_add(t, a)
    } else {
        (a - b).mul_add(1.0 - t, b)
    }
}
