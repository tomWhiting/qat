//! The inspected waveform and its contributors share one time coordinate.
use super::{ease, lerp};
use lorien::{Area, Error, Point};
use lorien_components::Rows;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sources {
    pub left: f64,
    pub width: f64,
    pub fan: f64,
    pub expand: f64,
    pub rows: [f64; 3],
}

// The 160 ms inspection window on a four-second phrase. Keep room for decay.
pub fn inspection(w: f64, at: f64) -> (f64, f64) {
    (w * 25.0_f64.mul_add(-at, 0.32), 25. * w)
}

impl Sources {
    /// Open the same time span for each contributor. The caller owns
    /// progress and can run it in either direction without retaining frames.
    ///
    /// # Errors
    /// Uses the viewport and fraction bounds of [`super::Pose`].
    pub fn layout(w: f64, h: f64, at: f64, progress: f64) -> Result<Self, Error> {
        if !(1.0..=16384.).contains(&w) || !(1.0..=16384.).contains(&h) {
            return Err(Error::Coordinate);
        }
        if !(0.0..=1.).contains(&at) || !(0.0..=1.).contains(&progress) {
            return Err(Error::Fraction);
        }
        let fan = ease(progress / 0.65);
        let expand = ease((progress - 0.21) / 0.79);
        // Lay out at full separation. Coinciding rows at the start don't
        // need a degenerate region or an inverse.
        let top = (h * 0.12).min(40.);
        let pad = (w * 0.1).min(46.);
        let span = 2.0_f64.mul_add(-pad, w);
        let page = Area::rect(Point::new(pad, top), span, h - top)?;
        let mut rows = [0.; 3];
        let layout = Rows::new(&page, rows.len())?;
        for (i, y) in rows.iter_mut().enumerate() {
            *y = lerp(h / 2., layout.at(i, at)?.y, fan);
        }
        // Widen by equal ratios. At either end use the exact frame so
        // editing a source can never move a fully opened score.
        let (origin, initial) = inspection(w, at);
        let (left, width) = if expand == 0. {
            (origin, initial)
        } else if expand >= 1. {
            (pad, span)
        } else {
            let width = initial * (span / initial).powf(expand);
            let aim = lerp(at.mul_add(initial, origin), at.mul_add(span, pad), expand);
            (at.mul_add(-width, aim), width)
        };
        Ok(Self {
            left,
            width,
            fan,
            expand,
            rows,
        })
    }
}
