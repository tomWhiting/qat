//! Lay out one page in the local coordinates of an existing region.
use lorien::{Area, Axis, Error, Point};

/// Equal rows in a caller's region, including a bent or rotated one.
///
/// Holds a reference and a count. No row objects are allocated. Resolve a
/// picked ordinal to a subject on the same page before the order can change.
///
/// ```
/// use lorien::{Area, Error, Point};
/// use lorien_components::Rows;
///
/// let page = Area::rect(Point::default(), 300., 180.)?;
/// let files = ["A", "B"];
/// let rows = Rows::new(&page, files.len())?;
/// let chosen = files[rows.pick(Point::new(90., 104.))?];
/// let updated = ["C", "A", "B"];
/// let index = updated.iter().position(|&id| id == chosen).expect("still here");
/// let point = Rows::new(&page, updated.len())?.at(index, 0.5)?;
/// assert_eq!(point, Point::new(150., 150.));
/// # Ok::<(), Error>(())
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Rows<'a> {
    area: &'a Area<'a>,
    count: u16,
}

impl<'a> Rows<'a> {
    /// # Errors
    /// A visible page may contain zero to 65,535 rows. A larger count
    /// returns [`Error::Capacity`] instead of quietly shortening the page.
    pub fn new(area: &'a Area<'a>, count: usize) -> Result<Self, Error> {
        Ok(Self {
            area,
            count: u16::try_from(count).map_err(|_| Error::Capacity)?,
        })
    }

    /// Place an attachment on the centre line of a zero-based row.
    /// # Errors
    /// Rejects a missing row, invalid fraction or a position that would
    /// identify a different row when picked at the available precision.
    pub fn at(self, row: usize, along: f64) -> Result<Point, Error> {
        let index = u16::try_from(row).map_err(|_| Error::Outside)?;
        if index >= self.count {
            return Err(Error::Outside);
        }
        let p = self
            .area
            .at(along, (f64::from(index) + 0.5) / f64::from(self.count))?;
        if self.pick(p) != Ok(row) {
            return Err(Error::Precision);
        }
        Ok(p)
    }

    /// Pick in this frame. As with a horizontal division, a row owns
    /// its lower boundary, including the local rounding allowance.
    /// # Errors
    /// Empty pages and outside positions have no row. Invalid coordinates
    /// and inverse failures propagate from [`Area::local`].
    pub fn pick(self, point: Point) -> Result<usize, Error> {
        if self.count == 0 {
            return Err(Error::Outside);
        }
        let y = self.area.local(point)?.y;
        // Multiplying by count can round a point into a neighbour.
        // Compare the actual boundaries in at most 16 steps.
        let tolerance = self.area.boundary_tolerance(Axis::Down);
        let (mut lo, mut hi) = (0, self.count);
        while hi - lo > 1 {
            let mid = u16::midpoint(lo, hi);
            if y <= f64::from(mid) / f64::from(self.count) + tolerance {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        Ok(usize::from(lo))
    }
}
