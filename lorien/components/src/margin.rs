//! A writing margin that shares an edge with the work it annotates.
use lorien::{Area, Error, Knot, Line, Point};

/// Viewport size in logical pixels and five independent fractions in `0..=1`.
///
/// Open the tools, reveal the note, expand it to full size, push the work
/// aside or tuck the margin away. Any of these motions can reverse in place.
/// Width accepts 280..=16,384 and height accepts 320..=16,384.
#[derive(Clone, Copy, Debug)]
pub struct Margin {
    pub width: f64,
    pub height: f64,
    pub tools: f64,
    pub note: f64,
    pub full: f64,
    pub push: f64,
    pub tuck: f64,
}

/// Landmarks in viewport pixels. Rectangles are origin followed by size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub work: [f64; 4],
    pub sheet: [f64; 4],
    pub launcher: Point,
    pub expand: Point,
    pub mark: Point,
    pub write: Point,
    pub bottom: bool,
    pub can_push: bool,
}

fn rectangle(region: &Area<'_>) -> Result<[f64; 4], Error> {
    let origin = region.at(0., 0.)?;
    let corner = region.at(1., 1.)?;
    Ok([origin.x, origin.y, corner.x - origin.x, corner.y - origin.y])
}

impl Margin {
    /// The region reserved for writing and the remaining work share one edge.
    /// Tucking moves the sheet and its controls as a unit.
    /// # Errors
    /// Rejects out-of-budget dimensions, non-finite or unbounded motion.
    pub fn layout(self) -> Result<Layout, Error> {
        let (w, h) = (self.width, self.height);
        if !(280.0..=16384.).contains(&w) || !(320.0..=16384.).contains(&h) {
            return Err(Error::Coordinate);
        }
        if ![self.tools, self.note, self.full, self.push, self.tuck]
            .into_iter()
            .all(|v| (0.0..=1.0).contains(&v))
        {
            return Err(Error::Fraction);
        }
        let bottom = w < 740.;
        let can_push = !bottom || h >= 580.;
        let wide = (w * 0.31).clamp(308., 416.);
        let depth = (h * 0.42).clamp(240., 420.);
        let reserve = if can_push {
            self.note * self.full * self.push * (1. - self.tuck)
        } else {
            0.
        };
        let root = Area::rect(Point::default(), w, h)?;
        // Divide at the usable dock size. During travel we only need the
        // position of its edge. The last sliver cannot supply a reliable
        // inverse coordinate system of its own.
        let (work, docked) = if reserve > 0. {
            let mut scratch = [Knot::default(); 2];
            let boundary = Line::sample(&mut scratch, |t| {
                if bottom {
                    Point::new(t, 1. - depth / h)
                } else {
                    Point::new(1. - wide / w, t)
                }
            })?;
            let cut = root.divide(boundary)?;
            let [work, sheet] = cut.parts();
            let end = Point::new(w, h).toward(work.at(1., 1.)?, reserve);
            ([0., 0., end.x, end.y], rectangle(&sheet)?)
        } else {
            (rectangle(&root)?, [0.; 4])
        };
        let compact = Point::new((w - 20.).min(320.), 110.);
        let expanded = if bottom {
            Point::new(w, depth)
        } else {
            Point::new(wide, h)
        };
        let Point {
            x: width,
            y: height,
        } = compact.toward(expanded, self.full);
        // The compact note has a gap to clear. The expanded sheet already
        // touches the edge and must travel exactly as far as the work.
        let inset = 1. - self.full;
        let shift = if bottom {
            Point::new(0., 105.0_f64.mul_add(inset, height) * self.tuck)
        } else {
            Point::new(12.0_f64.mul_add(inset, width) * self.tuck, 0.)
        };
        let anchor = Point::new(w - 34. + shift.x, h - 34. + shift.y);
        let angle = std::f64::consts::FRAC_PI_2 * self.full;
        let (dx, dy) = angle.sin_cos();
        let elbow = Point::new(
            44.0f64.mul_add(-dx, anchor.x),
            44.0f64.mul_add(-dy, anchor.y),
        );
        let tip = Point::new(elbow.x - 88., elbow.y);
        let mut up = [Knot::default(); 2];
        let mut across = [Knot::default(); 2];
        let expand = Line::through(&mut up, &[anchor, elbow])?
            .at(self.tools)?
            .point;
        let row = Line::through(&mut across, &[elbow, tip])?;
        let mark = expand.toward(row.at(0.5)?.point, self.tools);
        let write = expand.toward(row.at(1.0)?.point, self.tools);
        let sheet = if reserve.to_bits() == 1.0f64.to_bits() {
            docked
        } else {
            let base = Point::new(
                10.0_f64.mul_add(self.full - 1., w - width) + shift.x,
                105.0_f64.mul_add(self.full - 1., h - height) + shift.y,
            );
            let panel = Area::rect(base, width, height)?;
            let origin = write.toward(panel.at(0., 0.)?, self.note);
            let corner = write.toward(panel.at(1., 1.)?, self.note);
            [origin.x, origin.y, corner.x - origin.x, corner.y - origin.y]
        };
        Ok(Layout {
            work,
            sheet,
            launcher: anchor,
            expand,
            mark,
            write,
            bottom,
            can_push,
        })
    }
}

/// A writing margin can retain one host bookmark across an interrupted trip.
/// The host owns the live editor. This value owns the right to restore its place.
#[derive(Debug, Default)]
pub struct Tuck<T> {
    parked: bool,
    place: Option<T>,
}

impl<T> Tuck<T> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            parked: false,
            place: None,
        }
    }

    #[must_use]
    pub const fn parked(&self) -> bool {
        self.parked
    }

    /// Reversing a pending return retains the original place.
    pub fn park(&mut self, place: T) {
        self.place.get_or_insert(place);
        self.parked = true;
    }

    /// Request return once, even when the tuck is still moving.
    pub const fn reveal(&mut self) -> bool {
        std::mem::replace(&mut self.parked, false)
    }

    /// Consume a pending restoration once. Discard it on a newer focus choice.
    pub const fn take_return(&mut self) -> Option<T> {
        if self.parked { None } else { self.place.take() }
    }
}
