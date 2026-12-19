use crate::point::MAX_ERROR;
use crate::{Error, Point, mix, unit};

/// Caller-owned scratch. One knot per measured vertex.
#[derive(Clone, Copy, Debug, Default)]
pub struct Knot {
    pub(crate) p: Point,
    pub(crate) distance: f64,
}

/// A directed span over a single measured trace. Copying or cutting it shares all vertices.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    pub(crate) knots: &'a [Knot],
    pub(crate) start: f64,
    pub(crate) end: f64,
}

/// The direction follows traversal. At a corner use the departing segment, at the
/// end the arriving one. A stationary point has zero direction.
#[derive(Clone, Copy, Debug)]
pub struct Location {
    pub point: Point,
    pub direction: Point,
    pub fraction: f64,
}

impl<'a> Line<'a> {
    /// Measure a sequence of points. Coincident neighbours are stored once.
    /// # Errors
    /// Needs 1..=65,535 input points and enough scratch for all of them.
    /// Refuses out-of-budget points or segments lost in accumulated length.
    pub fn through(
        scratch: &'a mut [Knot],
        points: &[impl Copy + Into<Point>],
    ) -> Result<Self, Error> {
        let n = u16::try_from(points.len()).map_err(|_| Error::Capacity)?;
        Self::measure(scratch, n, |i| points[usize::from(i)].into())
    }

    /// Measure a parametric curve using the entire supplied slice as samples.
    /// The first input is zero, the last one (only zero for a single knot).
    /// # Errors
    /// Same input budget and precision limits as [`Self::through`].
    pub fn sample(scratch: &'a mut [Knot], mut f: impl FnMut(f64) -> Point) -> Result<Self, Error> {
        let n = u16::try_from(scratch.len()).map_err(|_| Error::Capacity)?;
        let denominator = f64::from(n.saturating_sub(1).max(1));
        Self::measure(scratch, n, |i| f(f64::from(i) / denominator))
    }

    fn measure(
        scratch: &'a mut [Knot],
        n: u16,
        mut point: impl FnMut(u16) -> Point,
    ) -> Result<Self, Error> {
        if n == 0 || scratch.len() < usize::from(n) {
            return Err(Error::Capacity);
        }
        let mut last = point(0).check()?;
        let mut distance = 0.0;
        scratch[0] = Knot { p: last, distance };
        let mut count = 1;
        for i in 1..n {
            let p = point(i).check()?;
            if p == last {
                continue;
            }
            let segment = last.distance(p);
            let next = distance + segment;
            if next <= distance || segment < 1e-140 {
                return Err(Error::Precision);
            }
            scratch[count] = Knot { p, distance: next };
            count += 1;
            last = p;
            distance = next;
        }
        Ok(Self {
            knots: &scratch[..count],
            start: 0.0,
            end: distance,
        })
    }

    #[must_use]
    pub const fn length(self) -> f64 {
        (self.end - self.start).abs()
    }

    #[must_use]
    pub const fn reverse(self) -> Self {
        Self {
            start: self.end,
            end: self.start,
            ..self
        }
    }

    /// Both spans include the same cut point. An endpoint cut can leave a point.
    /// # Errors
    /// Refuses invalid fractions and interior cuts that round to an endpoint
    /// of a nonzero span.
    pub fn split(self, t: f64) -> Result<[Self; 2], Error> {
        let cut = self.segment(unit(t)?).0;
        if t > 0.
            && t < 1.
            && self.length() > 0.
            && (cut <= self.start.min(self.end) || cut >= self.start.max(self.end))
        {
            return Err(Error::Precision);
        }
        Ok([Self { end: cut, ..self }, Self { start: cut, ..self }])
    }

    /// # Errors
    /// Refuses different storage, a gap, overlap or reversal.
    #[expect(
        clippy::float_cmp,
        reason = "Contiguity must be exact. A tolerance would lose ink."
    )]
    pub fn join(self, next: Self) -> Result<Self, Error> {
        if !core::ptr::eq(self.knots, next.knots)
            || self.end != next.start
            || (self.start < self.end && next.start > next.end)
            || (self.start > self.end && next.start < next.end)
        {
            return Err(Error::Unrelated);
        }
        Ok(Self {
            end: next.end,
            ..self
        })
    }

    /// # Errors
    /// A fraction must be finite and in 0..=1.
    pub fn at(self, fraction: f64) -> Result<Location, Error> {
        Ok(self.locate(unit(fraction)?))
    }

    fn segment(self, fraction: f64) -> (f64, usize) {
        let distance = mix(self.start, self.end, fraction);
        let index = self.knots.partition_point(|k| k.distance < distance);
        self.resolve(fraction, distance, index)
    }

    // 10 * (1 - 0.7) rounds just above 3. A caller who asked for the
    // exact fractional address of a vertex must also get its outgoing direction.
    #[expect(
        clippy::float_cmp,
        reason = "Only the exact public fraction names the corner."
    )]
    fn resolve(self, fraction: f64, d: f64, i: usize) -> (f64, usize) {
        let span = self.end - self.start;
        let forward = (span < 0.0) == (fraction == 1.0);
        for index in i.saturating_sub(1)..(i + 1).min(self.knots.len()) {
            let distance = self.knots[index].distance;
            if distance == d
                || (fraction > 0.0
                    && fraction < 1.0
                    && span != 0.0
                    && (distance - self.start) / span == fraction)
            {
                return (distance, index + usize::from(forward));
            }
        }
        (d, i)
    }

    fn locate(self, fraction: f64) -> Location {
        if self.knots.len() == 1 {
            return Location {
                point: self.knots[0].p,
                direction: Point::default(),
                fraction,
            };
        }
        let reverse = self.end < self.start;
        let (d, index) = self.segment(fraction);
        let i = index.clamp(1, self.knots.len() - 1);
        let (a, b) = (self.knots[i - 1], self.knots[i]);
        let delta = b.distance - a.distance;
        let vector = b.p.difference(a.p);
        let direction = if self.length() == 0.0 {
            Point::default()
        } else {
            let len = a.p.distance(b.p) * if reverse { -1.0 } else { 1.0 };
            Point::new(vector.x / len, vector.y / len)
        };
        Location {
            point: a.p.toward(b.p, (d - a.distance) / delta),
            direction,
            fraction,
        }
    }

    /// Place evenly spaced points on a directed span. Sparse requests use indexed lookup.
    /// With a single destination, writes the start. Empty output does nothing.
    /// # Errors
    /// Refuses more than 65,535 destinations before writing any.
    pub fn distribute(self, out: &mut [Point]) -> Result<(), Error> {
        let n = u16::try_from(out.len()).map_err(|_| Error::Capacity)?;
        if self.knots.len() == 1 || self.length() == 0.0 {
            out.fill(self.locate(0.).point);
            return Ok(());
        }
        let denominator = f64::from(n.saturating_sub(1).max(1));
        // A sparse set of labels on a long trace should not have to visit
        // every vertex. See the paired workloads in research/batch.rs.
        if self.knots.len() > out.len() * 32 {
            for (index, point) in (0..n).zip(out) {
                *point = self.locate(f64::from(index) / denominator).point;
            }
            return Ok(());
        }
        let mut cursor = self.knots.partition_point(|k| k.distance < self.start);
        for (index, point) in (0..n).zip(out) {
            let fraction = f64::from(index) / denominator;
            let d = mix(self.start, self.end, fraction);
            while cursor < self.knots.len() && self.knots[cursor].distance < d {
                cursor += 1;
            }
            while cursor > 0 && self.knots[cursor - 1].distance >= d {
                cursor -= 1;
            }
            let (distance, slot) = self.resolve(fraction, d, cursor);
            let right = slot.clamp(1, self.knots.len() - 1);
            let (a, b) = (self.knots[right - 1], self.knots[right]);
            *point =
                a.p.toward(b.p, (distance - a.distance) / (b.distance - a.distance));
        }
        Ok(())
    }

    /// Visit both endpoints and just the interior vertices, in traversal order.
    /// The callback also receives the distance travelled *within this span*.
    pub fn walk(self, mut visit: impl FnMut(Point, f64)) {
        visit(self.locate(0.0).point, 0.0);
        if self.length() == 0.0 {
            return;
        }
        let lo = self
            .knots
            .partition_point(|k| k.distance <= self.start.min(self.end));
        let hi = self
            .knots
            .partition_point(|k| k.distance < self.start.max(self.end));
        let inside = &self.knots[lo..hi];
        if self.start < self.end {
            for k in inside {
                visit(k.p, k.distance - self.start);
            }
        } else {
            for k in inside.iter().rev() {
                visit(k.p, self.start - k.distance);
            }
        }
        visit(self.locate(1.0).point, self.length());
    }

    /// Project onto this span, choosing the first location on exact ties.
    /// # Errors
    /// Refuses out-of-budget queries, a fraction that loses the selected
    /// vertex, or an interior projection lost at the edge's local precision.
    pub fn nearest(self, query: Point) -> Result<Location, Error> {
        query.check()?;
        let mut best = f64::INFINITY;
        let mut selected = None;
        self.edges(|a, b, start, end| {
            // Outside the edge's box by more than the best distance so far
            // on either axis, even the closest point cannot win.
            if query.x < a.x.min(b.x) - best
                || query.x > a.x.max(b.x) + best
                || query.y < a.y.min(b.y) - best
                || query.y > a.y.max(b.y) + best
            {
                return;
            }
            // Measure an edge and its retrace in the same direction. Otherwise
            // rounding 1 - t can make the return pass look closer than the first.
            let (a, b, start, end) = if (a.x, a.y) > (b.x, b.y) {
                (b, a, end, start)
            } else {
                (a, b, start, end)
            };
            let (t, score, reversed) = projection(a, b, query);
            if score < best {
                best = score;
                selected = Some(if reversed {
                    (b, a, end, start, t)
                } else {
                    (a, b, start, end, t)
                });
            }
        });
        let Some((a, b, start, end, t)) = selected else {
            return Ok(self.locate(0.));
        };
        let t = t.ok_or(Error::Precision)?;
        let fraction = (mix(start, end, t) / self.length()).clamp(0., 1.);
        let hit = self.locate(fraction);
        // A cut or reversal can leave less address space than the original
        // measurement. Check only the winning edge, in its current span.
        let projected = a.toward(b, t);
        if projected != hit.point {
            let endpoint = t <= 0. || t >= 1. || hit.point == a || hit.point == b;
            if endpoint || projected.distance(hit.point) > MAX_ERROR * a.distance(b) {
                return Err(Error::Precision);
            }
        }
        Ok(hit)
    }

    fn edges(self, mut f: impl FnMut(Point, Point, f64, f64)) {
        let mut previous = None;
        self.walk(|b, end| {
            if let Some((a, start)) = previous {
                f(a, b, start, end);
            }
            previous = Some((b, end));
        });
    }

    /// Use a closed line for even-odd containment. The line is still usable independently.
    /// # Errors
    /// Refuses an open path, even if its endpoints are close.
    pub fn enclose(self) -> Result<Outline<'a>, Error> {
        if self.locate(0.0).point != self.locate(1.0).point {
            return Err(Error::Open);
        }
        Ok(Outline(self))
    }
}

// Keep the fraction relative to the nearer end. Subtracting a tiny
// remainder from the whole edge can turn an interior pick into a corner.
fn projection(a: Point, b: Point, query: Point) -> (Option<f64>, f64, bool) {
    // The coordinate budget prevents overflow. Keep scaled hypot for
    // distances whose squares lose precision near zero.
    let distance = |v: Point| {
        let square = v.x.mul_add(v.x, v.y * v.y);
        if square < f64::MIN_POSITIVE {
            v.x.hypot(v.y)
        } else {
            square.sqrt()
        }
    };
    let edge = b.difference(a);
    let offset = query.difference(a);
    // A small edge and a still smaller offset can have a representable
    // ratio even when their product underflows. Scale one factor exactly.
    let scale = if edge.x.abs().max(edge.y.abs()) < 1. {
        2_f64.powi(480)
    } else {
        1.
    };
    let axis = Point::new(edge.x * scale, edge.y * scale);
    let along = |p: Point| p.cross(Point::new(-axis.y, axis.x));
    let norm = along(edge);
    let dot = along(offset);
    let reversed = dot > norm * 0.5;
    let (offset, dot) = if reversed {
        let back = b.difference(query);
        (back, along(back))
    } else {
        (offset, dot)
    };
    if dot <= 0. {
        return (Some(0.), distance(offset), reversed);
    }
    // Measure perpendicular distance directly. Rounding a reconstructed
    // point along the edge can otherwise make a parallel return win.
    let t = dot / norm;
    let score = offset.cross(axis).abs() / (norm * scale).sqrt();
    ((t > 0.).then_some(t), score, reversed)
}

// Test the segment directly. The uncertainty box around the query must
// reach the segment on both coordinate axes and on its normal. This keeps
// a large horizontal translation from inflating the vertical hit area.
fn touches(a: Point, b: Point, p: Point, tolerance: f64) -> bool {
    // Arithmetic takes place on local differences. Only rounding the sample
    // back to a world coordinate needs a term that grows with translation.
    let error = |extent: f64, q: f64| {
        let magnitude = q.abs();
        0.5_f64.mul_add(
            magnitude.next_up() - magnitude,
            8. * f64::EPSILON * extent.abs(),
        )
    };
    let span = b.difference(a);
    let ex = error(span.x, p.x);
    let ey = error(span.y, p.y);
    let gap = |u: f64, v: f64, q: f64| (q - q.clamp(u.min(v), u.max(v))).abs();
    if gap(a.x, b.x, p.x) > ex + tolerance || gap(a.y, b.y, p.y) > ey + tolerance {
        return false;
    }
    let offset = p.difference(a);
    let limit = span.y.abs().mul_add(ex, span.x.abs() * ey);
    let normal = offset.cross(span).abs();
    if tolerance == 0. {
        return normal <= limit;
    }
    // The closest point on the uncertainty box may be beyond an end
    // of the segment. Measure from that end to keep the radius round.
    for (end, other) in [(a, b), (b, a)] {
        let delta = p.difference(end);
        let dx = delta.x - delta.x.clamp(-ex, ex);
        let dy = delta.y - delta.y.clamp(-ey, ey);
        let edge = other.difference(end);
        if dx.mul_add(edge.x, dy * edge.y) <= 0. {
            return dx.hypot(dy) <= tolerance;
        }
    }
    normal <= tolerance.mul_add(a.distance(b), limit)
}

/// An arbitrary closed trace. An interior needs no rectangular coordinate system.
#[derive(Clone, Copy, Debug)]
pub struct Outline<'a>(Line<'a>);

impl<'a> Outline<'a> {
    #[must_use]
    pub const fn boundary(self) -> Line<'a> {
        self.0
    }

    /// Oriented area. Opposite windings cancel in self-intersecting traces.
    #[must_use]
    pub fn signed_area(self) -> f64 {
        let base = self.0.locate(0.0).point;
        let mut twice = 0.0;
        self.0
            .edges(|a, b, _, _| twice += a.difference(base).cross(b.difference(base)));
        twice * 0.5
    }

    /// Even-odd containment, including the boundary and a caller-specified tolerance.
    /// Floating point round-off is assessed per edge, even with zero extra tolerance.
    /// # Errors
    /// Refuses invalid coordinates or negative or non-finite tolerance.
    pub fn contains(self, p: Point, tolerance: f64) -> Result<bool, Error> {
        p.check()?;
        if !tolerance.is_finite() || tolerance < 0.0 {
            return Err(Error::Coordinate);
        }
        if self.0.length() == 0.0 {
            return Ok(self.0.locate(0.).point.distance(p) <= tolerance);
        }
        let mut inside = false;
        let mut on_edge = false;
        self.0.edges(|a, b, _, _| {
            if on_edge {
                return;
            }
            on_edge = touches(a, b, p, tolerance);
            if (a.y > p.y) != (b.y > p.y) && p.x < mix(a.x, b.x, (p.y - a.y) / (b.y - a.y)) {
                inside = !inside;
            }
        });
        Ok(on_edge || inside)
    }
}

/// An optional fixed-size owner for a measured line that must outlive a frame.
/// The storage budget is part of the type. For borrowed storage use [`Line`].
#[derive(Debug)]
pub struct Trace<const N: usize> {
    knots: [Knot; N],
    used: usize,
    length: f64,
}

impl<const N: usize> Trace<N> {
    /// # Errors
    /// Same precision checks as [`Line::through`]. The points must fit in N knots.
    pub fn through(points: &[impl Copy + Into<Point>]) -> Result<Self, Error> {
        let mut knots = [Knot::default(); N];
        let line = Line::through(&mut knots, points)?;
        let (used, length) = (line.knots.len(), line.length());
        Ok(Self {
            knots,
            used,
            length,
        })
    }

    /// Borrow the measured trace, without measuring or copying it again.
    #[must_use]
    pub fn line(&self) -> Line<'_> {
        Line {
            knots: &self.knots[..self.used],
            start: 0.,
            end: self.length,
        }
    }
}
